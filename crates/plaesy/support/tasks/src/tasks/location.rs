//! Where the tasks live. By default the folder is the repository's own `.plaesy/`. A vault can
//! hold it instead, one folder per project.
//!
//! Two keys select a vault:
//!
//! - `PLAESY_VAULT_ROOT`, machine-wide: the environment variable, or a top-level key in
//!   `~/.plaesy/config.toml`. The environment variable wins.
//! - `PLAESY_PROJECT_KEY`, per repository: a top-level key in `<repo>/.plaesy/config.toml`.
//!
//! When both are set, the `.plaesy` folder is `<PLAESY_VAULT_ROOT>/projects/<PLAESY_PROJECT_KEY>`.
//! Its `tasks/`, `spec/`, `plan/`, `context.md` and `analysis/` are read from there. The repository
//! still provides the contract commands and the delegate config. If either key is missing, the
//! repository's `.plaesy/` is used, as before. If both are set but the folder does not exist, the
//! command stops with an error that names the path.
//!
//! Only [`locate`] reads the environment and the files. [`resolve`] takes the choices as
//! arguments, so the tests never depend on process-wide state or on the real home folder.

use std::env::VarError;
use std::fmt;
use std::path::{Path, PathBuf};

use plaesy_common::config::project::{read_project_value, read_user_value};

use super::{find_project_root, tasks_in, TasksError};

/// Environment variable and `~/.plaesy/config.toml` key that name the vault folder.
pub const VAULT_KEY: &str = "PLAESY_VAULT_ROOT";
/// Key in `<repo>/.plaesy/config.toml` that names the project folder inside the vault.
pub const PROJECT_KEY: &str = "PLAESY_PROJECT_KEY";

/// Where the vault folder came from. Named in error messages so the user knows what to fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultSource {
    /// The `PLAESY_VAULT_ROOT` environment variable.
    Env,
    /// `PLAESY_VAULT_ROOT` in `~/.plaesy/config.toml`.
    UserConfig,
}

impl fmt::Display for VaultSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Env => write!(f, "environment variable {VAULT_KEY}"),
            Self::UserConfig => write!(f, "{VAULT_KEY} in ~/.plaesy/config.toml"),
        }
    }
}

/// The folders the tasks commands use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    /// Project root of the repository: contract commands run here, and the delegate config is
    /// read from here.
    pub repo_root: PathBuf,
    /// The `.plaesy` folder: the repository's own, or `<vault>/projects/<key>`. Spec, plan,
    /// context, and analysis data live beneath it.
    pub plaesy_dir: PathBuf,
    /// `<plaesy_dir>/tasks`.
    pub tasks_dir: PathBuf,
}

/// The vault folder, if one is configured. The environment value wins over the user file. Empty
/// values are treated as unset.
#[must_use]
pub fn choose_vault(env: Option<&str>, config: Option<&str>) -> Option<(String, VaultSource)> {
    let pick = |value: Option<&str>, origin| {
        value
            .filter(|v| !v.is_empty())
            .map(|v| (v.to_owned(), origin))
    };
    pick(env, VaultSource::Env).or_else(|| pick(config, VaultSource::UserConfig))
}

/// Chooses the `.plaesy` folder for the repository at `repo_root`.
///
/// The vault is used only when both `vault` and `project_key` are given. Otherwise the result is
/// the repository's own `.plaesy` folder, exactly as before.
///
/// # Errors
///
/// - [`TasksError::VaultNotAbsolute`] when the vault value is a relative path.
/// - [`TasksError::InvalidProjectKey`] when the key is not a single folder name.
/// - [`TasksError::VaultFolderMissing`] when `<vault>/projects/<key>` is not a folder.
pub fn resolve(
    repo_root: &Path,
    vault: Option<(&str, VaultSource)>,
    project_key: Option<&str>,
) -> Result<Location, TasksError> {
    let (Some((vault_value, origin)), Some(key)) = (vault, project_key) else {
        let plaesy_dir = repo_root.join(".plaesy");
        return Ok(Location {
            tasks_dir: tasks_in(&plaesy_dir),
            plaesy_dir,
            repo_root: repo_root.to_path_buf(),
        });
    };
    let vault_path = PathBuf::from(vault_value);
    if !vault_path.is_absolute() {
        return Err(TasksError::VaultNotAbsolute {
            value: vault_value.to_owned(),
            origin,
        });
    }
    validate_project_key(key)?;
    let plaesy_dir = vault_path.join("projects").join(key);
    if !plaesy_dir.is_dir() {
        return Err(TasksError::VaultFolderMissing {
            path: plaesy_dir,
            origin,
            key: key.to_owned(),
        });
    }
    Ok(Location {
        tasks_dir: tasks_in(&plaesy_dir),
        plaesy_dir,
        repo_root: repo_root.to_path_buf(),
    })
}

/// The folders for `start`, reading the vault and project keys from the environment, the user
/// file, and the repository's `.plaesy/config.toml`.
///
/// The repository's config is read only when a vault is configured, so a machine without the
/// vault key behaves exactly as before.
///
/// # Errors
///
/// Everything [`resolve`] reports, plus no repository above `start`, an unreadable or malformed
/// config file, a key with a non-string value, or a non-UTF-8 environment value.
pub fn locate(start: &Path) -> Result<Location, TasksError> {
    let env = match std::env::var(VAULT_KEY) {
        Ok(value) => Some(value),
        Err(VarError::NotPresent) => None,
        Err(VarError::NotUnicode(_)) => return Err(TasksError::VaultEnvNotUnicode),
    };
    let user_value = read_user_value().map_err(TasksError::ConfigRead)?;
    let config = vault_from_user_value(&user_value)?;
    let vault = choose_vault(env.as_deref(), config.as_deref());
    let repo_root = find_project_root(start)?;
    let project_key = match vault {
        Some(_) => {
            let repo_value = read_project_value(&repo_root).map_err(TasksError::ConfigRead)?;
            project_key_from_value(&repo_value)?
        }
        None => None,
    };
    resolve(
        &repo_root,
        vault.as_ref().map(|(v, o)| (v.as_str(), *o)),
        project_key.as_deref(),
    )
}

/// `PLAESY_VAULT_ROOT` from a parsed user config. `None` when the key is absent, null, or empty.
fn vault_from_user_value(value: &serde_json::Value) -> Result<Option<String>, TasksError> {
    match value.get(VAULT_KEY) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(TasksError::VaultKeyNotString),
    }
}

/// `PLAESY_PROJECT_KEY` from a parsed repository config. `None` when absent, null, or empty.
fn project_key_from_value(value: &serde_json::Value) -> Result<Option<String>, TasksError> {
    match value.get(PROJECT_KEY) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) if s.is_empty() => Ok(None),
        Some(serde_json::Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(TasksError::ProjectKeyNotString),
    }
}

/// A project key names one folder under `projects/`, so it may not contain separators, control
/// characters, or `.`/`..` components.
fn validate_project_key(key: &str) -> Result<(), TasksError> {
    let invalid = key.is_empty()
        || key == "."
        || key == ".."
        || key
            .chars()
            .any(|c| matches!(c, '/' | '\\' | ':') || c.is_control());
    if invalid {
        return Err(TasksError::InvalidProjectKey {
            value: key.to_owned(),
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "location_test.rs"]
mod location_test;

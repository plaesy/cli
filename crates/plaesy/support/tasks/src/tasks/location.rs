//! Where the tasks live: the folder that holds `.plaesy/tasks`, from the repository by default or
//! from a configured vault.
//!
//! Precedence: the `PLAESY_PLAESY_ROOT` environment variable, then `[tasks] plaesy_root` in
//! `~/.plaesy/config.toml`, then the repository found above the start folder. An empty value is
//! the same as no value. A configured value is the folder that *contains* `.plaesy`, the same
//! shape [`find_project_root`] returns, so [`project_root_of`](super::project_root_of) and the
//! spec, plan and context paths follow the configured folder.
//!
//! Only [`locate`] reads the environment and the user file. [`resolve`] takes the choice as an
//! argument, so the library functions and the tests never depend on process-wide state.

use std::env::VarError;
use std::fmt;
use std::path::{Path, PathBuf};

use plaesy_common::config::project::read_user_value;

use super::{find_project_root, tasks_dir, TasksError};

/// Environment variable that names the folder containing `.plaesy`.
pub const ENV_VAR: &str = "PLAESY_PLAESY_ROOT";
/// Table in `~/.plaesy/config.toml` that holds [`CONFIG_KEY`].
pub const CONFIG_SECTION: &str = "tasks";
/// Key in the [`CONFIG_SECTION`] table: the folder containing `.plaesy`.
pub const CONFIG_KEY: &str = "plaesy_root";

/// Where a configured root came from. Named in error messages so the user knows what to fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootSource {
    /// The `PLAESY_PLAESY_ROOT` environment variable.
    Env,
    /// `[tasks] plaesy_root` in `~/.plaesy/config.toml`.
    UserConfig,
}

impl fmt::Display for RootSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Env => write!(f, "{ENV_VAR}"),
            Self::UserConfig => write!(
                f,
                "[{CONFIG_SECTION}] {CONFIG_KEY} in ~/.plaesy/config.toml"
            ),
        }
    }
}

/// The folders the tasks commands use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    /// Project root of the repository: contract commands run here, and the delegate config is
    /// read from here.
    pub repo_root: PathBuf,
    /// Folder that contains `.plaesy`. Spec, plan, context and analysis data live beneath it.
    pub data_root: PathBuf,
    /// `<data_root>/.plaesy/tasks`.
    pub tasks_dir: PathBuf,
}

/// The configured root, if any. The environment value wins over the user file. Empty values are
/// treated as unset.
#[must_use]
pub fn choose(env: Option<&str>, config: Option<&str>) -> Option<(String, RootSource)> {
    let pick = |value: Option<&str>, origin| {
        value
            .filter(|v| !v.is_empty())
            .map(|v| (v.to_owned(), origin))
    };
    pick(env, RootSource::Env).or_else(|| pick(config, RootSource::UserConfig))
}

/// Chooses the folders for `start` given an already-chosen configured root.
///
/// With no configured root this is the repository above `start`, exactly as before. With one, the
/// configured folder must be an absolute path that contains `.plaesy`; the repository is still
/// found above `start` for contract commands, and it does not need its own `.plaesy`.
///
/// # Errors
///
/// - [`TasksError::PlaesyRootNotAbsolute`] when the configured value is a relative path.
/// - [`TasksError::PlaesyRootMissing`] when the folder has no `.plaesy` folder.
/// - [`TasksError::ProjectRootNotFound`] when no repository is configured and none is found.
pub fn resolve(
    start: &Path,
    configured: Option<(&str, RootSource)>,
) -> Result<Location, TasksError> {
    let Some((value, origin)) = configured else {
        let root = find_project_root(start)?;
        return Ok(Location {
            tasks_dir: tasks_dir(&root),
            repo_root: root.clone(),
            data_root: root,
        });
    };
    let data_root = PathBuf::from(value);
    if !data_root.is_absolute() {
        return Err(TasksError::PlaesyRootNotAbsolute {
            value: value.to_owned(),
            origin,
        });
    }
    if !data_root.join(".plaesy").is_dir() {
        return Err(TasksError::PlaesyRootMissing {
            path: data_root,
            origin,
        });
    }
    let repo_root = find_project_root(start).unwrap_or_else(|_| repo_boundary(start));
    Ok(Location {
        tasks_dir: tasks_dir(&data_root),
        repo_root,
        data_root,
    })
}

/// The folders for `start`, reading `PLAESY_PLAESY_ROOT` and `~/.plaesy/config.toml`.
///
/// # Errors
///
/// Everything [`resolve`] reports, plus an unreadable or malformed user config, a non-string
/// `plaesy_root`, or a non-UTF-8 environment value.
pub fn locate(start: &Path) -> Result<Location, TasksError> {
    let env = match std::env::var(ENV_VAR) {
        Ok(value) => Some(value),
        Err(VarError::NotPresent) => None,
        Err(VarError::NotUnicode(_)) => return Err(TasksError::EnvNotUnicode),
    };
    let config = user_config_root()?;
    let chosen = choose(env.as_deref(), config.as_deref());
    resolve(start, chosen.as_ref().map(|(v, o)| (v.as_str(), *o)))
}

/// `[tasks] plaesy_root` from `~/.plaesy/config.toml`. `None` when the key is absent.
fn user_config_root() -> Result<Option<String>, TasksError> {
    let value = read_user_value().map_err(TasksError::UserConfig)?;
    root_from_user_value(&value)
}

/// `[tasks] plaesy_root` in an already-parsed user config. `None` when the key is absent or null.
fn root_from_user_value(value: &serde_json::Value) -> Result<Option<String>, TasksError> {
    match value.get(CONFIG_SECTION).and_then(|t| t.get(CONFIG_KEY)) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(TasksError::UserConfigNotString),
    }
}

/// The nearest folder above `start` that holds `.git`, or `start` itself when there is none.
fn repo_boundary(start: &Path) -> PathBuf {
    start
        .ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(start)
        .to_path_buf()
}

#[cfg(test)]
#[path = "location_test.rs"]
mod location_test;

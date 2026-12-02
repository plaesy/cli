//! Sandboxed filesystem actions for the OS automation workflow (spec R9, R10).
//!
//! The caller decides first whether an action may run (`decide` in
//! `plaesy-domain-workflow`). This module only confines the path and performs the action.
//!
//! Confinement: the path must be relative and free of `..`. The sandbox root and the target
//! are canonicalized (symlinks and junctions are resolved), and the result must stay under the
//! canonical root. A dangling symlink is refused. Cancel is checked before the side effect.
//!
//! Limits: the actions are synchronous and short, so there is no separate timeout. A
//! concurrent process that swaps a path between the check and the write is not covered.

use crate::adapter::CancelFlag;
use plaesy_domain_workflow::os_automation::{relative_path_ok, Action};
use std::fs;
use std::path::Path;

/// What a finished action produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    /// The file's bytes.
    Read(Vec<u8>),
    /// Number of bytes written.
    Wrote(usize),
    /// Entry names of the directory, sorted.
    Listed(Vec<String>),
}

/// Why an action did not finish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stopped {
    /// Cancel was requested before the side effect.
    Cancelled,
    /// The path leaves the sandbox, or is not a plain relative path.
    Confined(String),
    /// The filesystem call failed.
    Failed(String),
}

/// Performs `action` on `relative` under `sandbox_root`. `content` is used by `write_file` only.
///
/// # Errors
///
/// Returns [`Stopped`] for cancel, a path outside the sandbox, or a filesystem failure.
pub fn perform(
    sandbox_root: &Path,
    action: Action,
    relative: &str,
    content: &[u8],
    cancel: &CancelFlag,
) -> Result<Done, Stopped> {
    if cancel.is_cancelled() {
        return Err(Stopped::Cancelled);
    }
    if !relative_path_ok(relative) {
        return Err(Stopped::Confined(format!(
            "path must be relative and free of '..': {relative}"
        )));
    }
    let root = fs::canonicalize(sandbox_root)
        .map_err(|error| Stopped::Failed(format!("sandbox root: {error}")))?;
    let target = root.join(relative);

    match action {
        Action::ReadFile | Action::ListDir => {
            let found = resolve_inside(&root, &target)?;
            if action == Action::ReadFile {
                let bytes = fs::read(&found).map_err(|error| Stopped::Failed(error.to_string()))?;
                Ok(Done::Read(bytes))
            } else {
                let mut names = Vec::new();
                let entries =
                    fs::read_dir(&found).map_err(|error| Stopped::Failed(error.to_string()))?;
                for entry in entries {
                    let entry = entry.map_err(|error| Stopped::Failed(error.to_string()))?;
                    names.push(entry.file_name().to_string_lossy().into_owned());
                }
                names.sort();
                Ok(Done::Listed(names))
            }
        }
        Action::WriteFile => {
            let parent = target
                .parent()
                .ok_or_else(|| Stopped::Confined("path has no parent folder".to_owned()))?;
            let parent_real = fs::canonicalize(parent)
                .map_err(|error| Stopped::Failed(format!("parent folder: {error}")))?;
            if !parent_real.starts_with(&root) {
                return Err(confined(relative));
            }
            if target_exists(&target) {
                resolve_inside(&root, &target)?;
            }
            if cancel.is_cancelled() {
                return Err(Stopped::Cancelled);
            }
            fs::write(&target, content).map_err(|error| Stopped::Failed(error.to_string()))?;
            Ok(Done::Wrote(content.len()))
        }
    }
}

fn confined(relative: &str) -> Stopped {
    Stopped::Confined(format!("path leaves the sandbox: {relative}"))
}

/// True when something (a file, a folder, or a dangling symlink) sits at `target`.
fn target_exists(target: &Path) -> bool {
    fs::symlink_metadata(target).is_ok()
}

/// Canonicalizes `target` and checks that it stays under `root`. A dangling link is refused,
/// because writing through it could create a file outside the sandbox.
fn resolve_inside(root: &Path, target: &Path) -> Result<std::path::PathBuf, Stopped> {
    match fs::canonicalize(target) {
        Ok(found) if found.starts_with(root) => Ok(found),
        Ok(_) => Err(Stopped::Confined(format!(
            "path resolves outside the sandbox: {}",
            target.display()
        ))),
        Err(error) if target_exists(target) => Err(Stopped::Confined(format!(
            "link does not resolve inside the sandbox ({error}): {}",
            target.display()
        ))),
        Err(error) => Err(Stopped::Failed(format!("not found: {error}"))),
    }
}

#[cfg(test)]
#[path = "os_automation_test.rs"]
mod os_automation_test;

//! Format and completeness checks for each task folder. Read-only: no checklist command runs and
//! no folder moves. Covers the `task.md` frontmatter, the `issue.json` metadata and dependency
//! graph, and the structure of the `contracts.json` checklist.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use super::frontmatter::read_task_frontmatter;
use super::issue::{read_metadata_bytes, Issue};
use super::{check_integrity, list_tasks, Status, TasksError, CONTRACT_FILE, STATUSES};
use crate::checklist;
use crate::memory::fs_safety::DirHandle;

/// Problems found in one task folder. An empty `problems` list means the folder is well formed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskFormat {
    pub spec: String,
    pub status: Status,
    pub task: String,
    pub problems: Vec<String>,
}

/// Checks every task folder in lifecycle order. Returns one entry per folder, plus the
/// collection-level problems that no single folder owns (for example a cycle in the dependency
/// graph, or an `issue.json` that cannot be loaded as part of the collection).
///
/// # Errors
///
/// I/O failures while listing a status folder.
pub fn check_format(tasks_dir: &Path) -> Result<(Vec<TaskFormat>, Vec<String>), TasksError> {
    let mut reports = Vec::new();
    for status in STATUSES {
        for name in list_tasks(tasks_dir, status)?.unwrap_or_default() {
            reports.push(check_folder(tasks_dir, status, &name));
        }
    }
    let mut global = Vec::new();
    // Folder-level inconsistencies: missing or symlinked task.md, status mismatch, duplicates.
    for problem in check_integrity(tasks_dir)? {
        attach(&mut reports, &mut global, &problem.task, problem.message);
    }
    // Collection-level: labels, dependencies, parents, types, dates, and cycles. Each message
    // starts with the task ID it concerns; anything without a known ID stays global.
    match Issue::validate_collection(tasks_dir) {
        Ok(messages) => {
            for message in messages {
                match message.split_once(": ") {
                    Some((task, rest)) if reports.iter().any(|r| r.task == task) => {
                        attach(&mut reports, &mut global, task, rest.to_owned());
                    }
                    _ => global.push(message),
                }
            }
        }
        Err(message) => global.push(message),
    }
    Ok((reports, global))
}

/// Adds `message` to the first folder named `task`, or to the global list when none matches.
fn attach(reports: &mut [TaskFormat], global: &mut Vec<String>, task: &str, message: String) {
    if let Some(report) = reports.iter_mut().find(|r| r.task == task) {
        report.problems.push(message);
    } else {
        global.push(format!("{task}: {message}"));
    }
}

fn check_folder(tasks_dir: &Path, status: Status, name: &str) -> TaskFormat {
    let mut problems = Vec::new();
    let mut spec = String::new();

    match read_task_frontmatter(tasks_dir, status, name) {
        Ok(frontmatter) => {
            spec = frontmatter
                .get("spec")
                .map(|value| value.trim().to_owned())
                .unwrap_or_default();
            if spec.is_empty() {
                problems.push("task.md frontmatter has no spec".into());
            }
        }
        // A missing task.md is reported by check_integrity.
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => problems.push(format!("task.md is unreadable: {error}")),
    }

    let task_dir = tasks_dir.join(status.as_str()).join(name);
    match read_metadata_bytes(&task_dir) {
        Ok(None) => problems.push("issue.json is missing".into()),
        Ok(Some(_)) => {
            if let Err(error) = Issue::read(tasks_dir, status, name) {
                problems.push(format!("issue.json: {error}"));
            }
        }
        Err(error) => problems.push(error),
    }

    check_contracts(&task_dir, name, &mut problems);

    TaskFormat {
        spec,
        status,
        task: name.to_owned(),
        problems,
    }
}

fn check_contracts(task_dir: &Path, name: &str, problems: &mut Vec<String>) {
    let handle = match DirHandle::open_nofollow(task_dir) {
        Ok(handle) => handle,
        Err(error) => {
            problems.push(format!("task folder cannot be opened: {error}"));
            return;
        }
    };
    let list = match checklist::load_from_handle(&handle, CONTRACT_FILE) {
        Ok(list) => list,
        Err(error) => {
            problems.push(format!("{CONTRACT_FILE}: {error}"));
            return;
        }
    };
    if list.id != name {
        problems.push(format!(
            "{CONTRACT_FILE} id {:?} does not match task folder {name}",
            list.id
        ));
    }
    if list.checklist.is_empty() {
        problems.push(format!("{CONTRACT_FILE} has an empty checklist"));
    }
    let mut seen = BTreeSet::new();
    for item in &list.checklist {
        if !seen.insert(item.id.as_str()) {
            problems.push(format!("duplicate check id {}", item.id));
        }
        if item.check.trim().is_empty() {
            problems.push(format!("check {} has no description", item.id));
        }
        if item
            .evidence
            .as_deref()
            .is_some_and(|e| e.trim().is_empty())
        {
            problems.push(format!("check {} has an empty evidence value", item.id));
        }
    }
}

#[cfg(test)]
#[path = "format_test.rs"]
mod format_test;

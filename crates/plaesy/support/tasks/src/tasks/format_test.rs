//! Unit tests for `format` split out of `format.rs`.
//! Kept as a separate file so they are easy to find; included via `#[path]`.

use super::*;
use crate::tasks::{tasks_dir, CONTRACT_FILE, TASK_FILE};

const NAME: &str = "high_chore-example";

fn project() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    std::fs::create_dir_all(dir.path().join(".plaesy")).unwrap();
    let tasks = tasks_dir(dir.path());
    (dir, tasks)
}

fn task_md(status: &str) -> String {
    format!("---\nspec: demo\ntopic: example\ntitle: example\nstatus: {status}\n---\n\n# example\n")
}

fn issue_json(name: &str) -> String {
    format!(r#"{{"id":"{name}","type":"task","labels":["alpha"]}}"#)
}

fn contracts_json(name: &str) -> String {
    format!(
        r#"{{"id":"{name}","checklist":[{{"id":"c1","check":"file exists","run":"test -s task.md","expected":"pass","status":"pending","evidence":"doc"}}]}}"#
    )
}

/// Writes one task folder. `None` leaves the file out.
fn make_task(
    tasks: &std::path::Path,
    status: &str,
    name: &str,
    task: Option<String>,
    issue: Option<String>,
    contracts: Option<String>,
) {
    let dir = tasks.join(status).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    for (file, body) in [
        (TASK_FILE, task),
        ("issue.json", issue),
        (CONTRACT_FILE, contracts),
    ] {
        if let Some(body) = body {
            std::fs::write(dir.join(file), body).unwrap();
        }
    }
}

fn valid_task(tasks: &std::path::Path, status: &str, name: &str) {
    make_task(
        tasks,
        status,
        name,
        Some(task_md(status)),
        Some(issue_json(name)),
        Some(contracts_json(name)),
    );
}

fn problems_of(tasks: &std::path::Path, name: &str) -> Vec<String> {
    let (reports, global) = check_format(tasks).unwrap();
    let mut out: Vec<String> = reports
        .into_iter()
        .filter(|r| r.task == name)
        .flat_map(|r| r.problems)
        .collect();
    out.extend(
        global
            .into_iter()
            .filter(|g| g.starts_with(&format!("{name}:"))),
    );
    out
}

fn has(problems: &[String], needle: &str) -> bool {
    problems.iter().any(|p| p.contains(needle))
}

#[test]
fn well_formed_task_has_no_problems() {
    let (_dir, tasks) = project();
    valid_task(&tasks, "backlog", NAME);
    let (reports, global) = check_format(&tasks).unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].spec, "demo");
    assert!(reports[0].problems.is_empty(), "{:?}", reports[0].problems);
    assert!(global.is_empty(), "{global:?}");
}

#[test]
fn missing_issue_json_is_reported() {
    let (_dir, tasks) = project();
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some(task_md("backlog")),
        None,
        Some(contracts_json(NAME)),
    );
    assert!(has(&problems_of(&tasks, NAME), "issue.json is missing"));
}

#[test]
fn malformed_issue_json_is_reported() {
    let (_dir, tasks) = project();
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some(task_md("backlog")),
        Some("{ not json".into()),
        Some(contracts_json(NAME)),
    );
    assert!(has(&problems_of(&tasks, NAME), "issue.json:"));
}

#[test]
fn issue_id_that_differs_from_folder_is_reported() {
    let (_dir, tasks) = project();
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some(task_md("backlog")),
        Some(issue_json("other")),
        Some(contracts_json(NAME)),
    );
    assert!(has(
        &problems_of(&tasks, NAME),
        "does not match task folder"
    ));
}

#[test]
fn missing_dependency_is_reported() {
    let (_dir, tasks) = project();
    let issue = format!(r#"{{"id":"{NAME}","type":"task","depends_on":["ghost"]}}"#);
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some(task_md("backlog")),
        Some(issue),
        Some(contracts_json(NAME)),
    );
    assert!(has(&problems_of(&tasks, NAME), "missing dependency ghost"));
}

#[test]
fn duplicate_label_is_reported() {
    let (_dir, tasks) = project();
    let issue = format!(r#"{{"id":"{NAME}","type":"task","labels":["a","a"]}}"#);
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some(task_md("backlog")),
        Some(issue),
        Some(contracts_json(NAME)),
    );
    assert!(has(&problems_of(&tasks, NAME), "duplicate labels"));
}

#[test]
fn missing_task_md_is_reported_by_integrity_not_as_a_spec_error() {
    let (_dir, tasks) = project();
    make_task(
        &tasks,
        "backlog",
        NAME,
        None,
        Some(issue_json(NAME)),
        Some(contracts_json(NAME)),
    );
    let problems = problems_of(&tasks, NAME);
    assert!(has(&problems, "no task.md"), "{problems:?}");
    assert!(!has(&problems, "no spec"), "{problems:?}");
}

#[test]
fn frontmatter_without_spec_is_reported() {
    let (_dir, tasks) = project();
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some("---\nstatus: backlog\n---\n".into()),
        Some(issue_json(NAME)),
        Some(contracts_json(NAME)),
    );
    assert!(has(&problems_of(&tasks, NAME), "no spec"));
}

#[test]
fn frontmatter_status_that_differs_from_folder_is_reported() {
    let (_dir, tasks) = project();
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some(task_md("review")),
        Some(issue_json(NAME)),
        Some(contracts_json(NAME)),
    );
    assert!(has(&problems_of(&tasks, NAME), "status"));
}

#[test]
fn missing_contracts_json_is_reported() {
    let (_dir, tasks) = project();
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some(task_md("backlog")),
        Some(issue_json(NAME)),
        None,
    );
    assert!(has(&problems_of(&tasks, NAME), "contracts.json:"));
}

#[test]
fn empty_checklist_is_reported() {
    let (_dir, tasks) = project();
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some(task_md("backlog")),
        Some(issue_json(NAME)),
        Some(format!(r#"{{"id":"{NAME}","checklist":[]}}"#)),
    );
    assert!(has(&problems_of(&tasks, NAME), "empty checklist"));
}

#[test]
fn contracts_id_that_differs_from_folder_is_reported() {
    let (_dir, tasks) = project();
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some(task_md("backlog")),
        Some(issue_json(NAME)),
        Some(contracts_json("other")),
    );
    assert!(has(
        &problems_of(&tasks, NAME),
        "does not match task folder"
    ));
}

#[test]
fn duplicate_check_ids_are_reported() {
    let (_dir, tasks) = project();
    let item = r#"{"id":"c1","check":"x","run":"true","expected":"pass","status":"pending","evidence":"doc"}"#;
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some(task_md("backlog")),
        Some(issue_json(NAME)),
        Some(format!(r#"{{"id":"{NAME}","checklist":[{item},{item}]}}"#)),
    );
    assert!(has(&problems_of(&tasks, NAME), "duplicate check id c1"));
}

#[test]
fn check_without_description_is_reported() {
    let (_dir, tasks) = project();
    let item = r#"{"id":"c1","check":"  ","run":"true","expected":"pass","status":"pending","evidence":"doc"}"#;
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some(task_md("backlog")),
        Some(issue_json(NAME)),
        Some(format!(r#"{{"id":"{NAME}","checklist":[{item}]}}"#)),
    );
    assert!(has(&problems_of(&tasks, NAME), "has no description"));
}

#[test]
fn format_check_leaves_folder_in_place_and_runs_nothing() {
    let (_dir, tasks) = project();
    // The run command would create a marker file if it were executed.
    let marker = "format-check-ran.txt";
    let contracts = format!(
        r#"{{"id":"{NAME}","checklist":[{{"id":"c1","check":"marker","run":"echo ran > {marker}","expected":"pass","status":"pending","evidence":"doc"}}]}}"#
    );
    make_task(
        &tasks,
        "backlog",
        NAME,
        Some(task_md("backlog")),
        Some(issue_json(NAME)),
        Some(contracts),
    );
    let before =
        std::fs::read_to_string(tasks.join("backlog").join(NAME).join(CONTRACT_FILE)).unwrap();
    check_format(&tasks).unwrap();
    assert!(tasks.join("backlog").join(NAME).is_dir());
    assert!(!tasks.join("review").join(NAME).exists());
    assert!(!tasks.join("backlog").join(NAME).join(marker).exists());
    let after =
        std::fs::read_to_string(tasks.join("backlog").join(NAME).join(CONTRACT_FILE)).unwrap();
    assert_eq!(before, after, "contracts.json must not be rewritten");
}

#[test]
fn empty_tasks_directory_yields_no_reports() {
    let (_dir, tasks) = project();
    let (reports, global) = check_format(&tasks).unwrap();
    assert!(reports.is_empty());
    assert!(global.is_empty());
}

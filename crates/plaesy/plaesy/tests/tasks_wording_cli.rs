//! Wording of task lifecycle errors and help, through the built binary.

use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

const SPEC: &str = "wording";
const TASK: &str = "medium_qa-wording";

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_plaesy"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run plaesy CLI")
}

fn project_with_todo_task() -> TempDir {
    let project = TempDir::new().expect("create temporary project");
    // `.git` marks the temp dir as its own project boundary, as in `sessions_cli.rs`.
    std::fs::create_dir(project.path().join(".git")).expect("mark project root");
    assert!(run(project.path(), &["init"]).status.success());
    assert!(run(
        project.path(),
        &["tasks", "--spec", SPEC, "create", "medium", "qa", "Wording"]
    )
    .status
    .success());
    assert!(run(project.path(), &["tasks", "--spec", SPEC, "next"])
        .status
        .success());
    project
}

#[test]
fn blocking_a_todo_task_names_its_status_and_the_needed_one() {
    let project = project_with_todo_task();
    let output = run(
        project.path(),
        &["tasks", "--spec", SPEC, "block", TASK, "reason"],
    );
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!("{TASK} is in todo; block needs doing")),
        "{stderr}"
    );
}

#[test]
fn task_operands_are_named_task_in_help() {
    let project = TempDir::new().expect("create temporary project");
    let output = run(project.path(), &["tasks", "start", "--help"]);
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("<task>"), "{help}");
    assert!(!help.contains("<TASK>"), "{help}");
}

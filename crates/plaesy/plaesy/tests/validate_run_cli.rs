//! `plaesy tasks validate --run` against a real project folder, through the built binary.
//!
//! Covers the exit status for failed and empty checklists, the behaviour-evidence refusal, and
//! the report of which binary ran and which `plaesy` is on PATH.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

const SPEC: &str = "validate-run";
const TASK: &str = "high_qa-validate-run";

/// A project with `.plaesy/` initialised and one task in `doing/` whose contracts are `checklist`.
fn project_with_task(checklist: &str) -> TempDir {
    let project = TempDir::new().expect("create temporary project");
    // `.git` marks the temp dir as its own project boundary, as in `sessions_cli.rs`.
    std::fs::create_dir(project.path().join(".git")).expect("mark project root");
    assert!(run(project.path(), &["init"], None).status.success());
    assert!(run(
        project.path(),
        &[
            "tasks",
            "--spec",
            SPEC,
            "create",
            "high",
            "qa",
            "Validate run"
        ],
        None
    )
    .status
    .success());
    // `create` lands in backlog; `start` takes a todo task, so move it there first.
    assert!(
        run(project.path(), &["tasks", "--spec", SPEC, "next"], None)
            .status
            .success()
    );
    assert!(run(
        project.path(),
        &["tasks", "--spec", SPEC, "start", TASK],
        None
    )
    .status
    .success());
    let contracts = project
        .path()
        .join(".plaesy/tasks/doing")
        .join(TASK)
        .join("contracts.json");
    std::fs::write(
        contracts,
        format!(r#"{{"id":"{TASK}","checklist":[{checklist}]}}"#),
    )
    .expect("write contracts.json");
    project
}

/// One checklist item whose command is `run`, with no evidence label.
fn item(id: &str, run: &str) -> String {
    format!(
        r#"{{"id":"{id}","check":"check {id}","run":"{run}","expected":"pass","status":"pending"}}"#
    )
}

fn run(dir: &Path, args: &[&str], path: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_plaesy"));
    command.args(args).current_dir(dir);
    if let Some(path) = path {
        command.env("PATH", path);
    }
    command.output().expect("run plaesy CLI")
}

fn validate_run(dir: &Path, path: Option<&Path>) -> Output {
    run(dir, &["tasks", "--spec", SPEC, "validate", "--run"], path)
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn task_still_in_doing(dir: &Path) -> bool {
    dir.join(".plaesy/tasks/doing").join(TASK).is_dir()
}

#[test]
fn a_failing_check_exits_non_zero_and_the_task_stays_where_it_is() {
    let project = project_with_task(&item("c1", "exit 1"));
    let output = validate_run(project.path(), None);
    assert!(!output.status.success(), "{}", stdout(&output));
    let text = stdout(&output);
    assert!(text.contains(&format!("[!] {SPEC}/{TASK}")), "{text}");
    assert!(task_still_in_doing(project.path()));
}

#[test]
fn a_task_with_no_checks_exits_non_zero_and_says_so() {
    let project = project_with_task("");
    let output = validate_run(project.path(), None);
    assert!(!output.status.success(), "{}", stdout(&output));
    let text = stdout(&output);
    assert!(text.contains("no checks defined"), "{text}");
    assert!(!text.contains("0/0 checks passed"), "{text}");
    assert!(task_still_in_doing(project.path()));
}

#[test]
fn passing_checks_without_plaesy_evidence_are_refused_and_name_the_item() {
    // `true` passes, but it does not invoke the plaesy binary, so the task may not move to review.
    let project = project_with_task(&item("c1", "true"));
    let output = validate_run(project.path(), None);
    assert!(!output.status.success(), "{}", stdout(&output));
    let text = stdout(&output);
    assert!(
        text.contains("item c1 lacks behaviour-level evidence"),
        "{text}"
    );
    assert!(task_still_in_doing(project.path()));
}

#[test]
fn the_first_line_names_the_binary_that_ran() {
    let project = project_with_task("");
    let output = validate_run(project.path(), None);
    let first = stdout(&output)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned();
    assert!(first.starts_with("[INFO] plaesy "), "{first}");
    assert!(first.contains(" at "), "{first}");
}

#[test]
fn no_path_warning_when_no_plaesy_is_on_path() {
    let project = project_with_task("");
    let empty_path = TempDir::new().expect("empty PATH folder");
    let output = validate_run(project.path(), Some(empty_path.path()));
    assert!(
        !stdout(&output).contains("[WARN] plaesy on PATH"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn a_different_plaesy_on_path_warns_and_leaves_the_exit_code_alone() {
    let project = project_with_task("");
    let baseline = validate_run(
        project.path(),
        Some(TempDir::new().expect("empty PATH folder").path()),
    );

    let other = TempDir::new().expect("PATH folder with another plaesy");
    let other_binary: PathBuf = other
        .path()
        .join(format!("plaesy{}", std::env::consts::EXE_SUFFIX));
    std::fs::write(&other_binary, b"not the repository build").expect("write other binary");
    let warned = validate_run(project.path(), Some(other.path()));

    let text = stdout(&warned);
    assert!(
        text.contains("[WARN] plaesy on PATH is a different binary"),
        "{text}"
    );
    assert!(text.contains(&other_binary.display().to_string()), "{text}");
    assert_eq!(warned.status.code(), baseline.status.code());
}

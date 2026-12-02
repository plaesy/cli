//! End-to-end checks for `plaesy workflow run` (task
//! `high_feature-deliver-selected-investigate-build-compare-workflow`).
//!
//! The fixture program is the `plaesy` binary itself, so the test needs no network and no
//! other tool. Each test runs the real binary in a temporary project with its own
//! `.plaesy` state, and checks the printed evidence, the verdict, the exit status, and the
//! files written under `.plaesy/`.

use serde_json::json;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::tempdir;

const PROGRAM: &str = env!("CARGO_BIN_EXE_plaesy");

fn plaesy(root: &Path, args: &[&str], external_effects: bool) -> Output {
    let mut command = Command::new(PROGRAM);
    command.args(args).current_dir(root);
    command.env_remove("PLAESY_EXTERNAL_EFFECTS");
    if external_effects {
        command.env("PLAESY_EXTERNAL_EFFECTS", "1");
    }
    command.output().expect("run plaesy")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("UTF-8 stdout")
}

fn write_spec(dir: &Path, spec: serde_json::Value) -> std::path::PathBuf {
    let path = dir.join("workflow.json");
    fs::write(&path, spec.to_string()).expect("write spec");
    path
}

/// First line of `plaesy --version`, which is what the revision stage reports.
fn version_line() -> String {
    let output = Command::new(PROGRAM)
        .arg("--version")
        .output()
        .expect("run plaesy --version");
    String::from_utf8(output.stdout)
        .expect("UTF-8 version")
        .lines()
        .next()
        .expect("version line")
        .trim()
        .to_owned()
}

fn spec_with(criteria: serde_json::Value, idempotent: bool) -> serde_json::Value {
    json!({
        "name": "compare-version",
        "stages": [{
            "id": "revision",
            "program": PROGRAM,
            "args": ["--version"],
            "timeout_secs": 60,
            "idempotent": idempotent
        }],
        "criteria": criteria
    })
}

#[test]
fn workflow_unapproved_program_is_refused_and_runs_nothing() {
    let project = tempdir().expect("project");
    fs::create_dir(project.path().join(".plaesy")).expect("state dir");
    let spec_dir = tempdir().expect("spec dir");
    let spec = write_spec(
        spec_dir.path(),
        spec_with(
            json!([{"id":"C1","stage":"revision","field":"exit","expected":"0"}]),
            true,
        ),
    );
    let spec_arg = spec.to_str().expect("utf-8 path");

    // External effects are off by default, so the refusal names that first.
    let off = plaesy(
        project.path(),
        &["workflow", "run", "--spec", spec_arg],
        false,
    );
    assert_eq!(off.status.code(), Some(1));
    let text = stdout(&off);
    assert!(
        text.contains("refused (external_effects_disabled)"),
        "{text}"
    );
    assert!(!text.contains("done exit="), "no stage may run: {text}");
    assert!(text.contains("verdict: unknown"), "{text}");

    // Turning effects on still refuses: the program was never approved.
    let on = plaesy(
        project.path(),
        &["workflow", "run", "--spec", spec_arg],
        true,
    );
    assert_eq!(on.status.code(), Some(1));
    assert!(stdout(&on).contains("refused (approval_required)"));

    // Each decision reaches the audit trail, and the program path is recorded.
    let audit = fs::read_to_string(project.path().join(".plaesy/audit.log")).expect("audit log");
    assert!(
        audit.contains("exec:") && audit.contains("approval_required"),
        "{audit}"
    );
    let run_log =
        fs::read_to_string(project.path().join(".plaesy/workflow.log")).unwrap_or_default();
    assert!(
        !run_log.contains("started"),
        "a refused stage writes no start record: {run_log}"
    );
}

#[test]
fn workflow_approved_program_runs_once_and_resumes_without_repeating() {
    let project = tempdir().expect("project");
    fs::create_dir(project.path().join(".plaesy")).expect("state dir");
    let spec_dir = tempdir().expect("spec dir");
    let expected_head = version_line();
    let spec = write_spec(
        spec_dir.path(),
        spec_with(
            json!([
                {"id":"C1","stage":"revision","field":"exit","expected":"0"},
                {"id":"C2","stage":"revision","field":"output_head","expected":expected_head}
            ]),
            true,
        ),
    );
    let spec_arg = spec.to_str().expect("utf-8 path");

    let approve = plaesy(
        project.path(),
        &["approvals", "approve", &format!("exec:{PROGRAM}")],
        false,
    );
    assert!(approve.status.success(), "approve failed: {approve:?}");

    let first = plaesy(
        project.path(),
        &["workflow", "run", "--spec", spec_arg],
        true,
    );
    assert!(first.status.success(), "run failed: {first:?}");
    let text = stdout(&first);
    assert!(text.contains("stage revision: done exit=0"), "{text}");
    assert!(
        text.contains("criterion C1") && text.contains("criterion C2"),
        "{text}"
    );
    assert!(text.contains("verdict: pass"), "{text}");

    // A second run with the same id (the spec name) does not start the stage again.
    let second = plaesy(
        project.path(),
        &["workflow", "run", "--spec", spec_arg],
        true,
    );
    assert!(second.status.success());
    assert!(stdout(&second).contains("verdict: pass"));
    let log = fs::read_to_string(project.path().join(".plaesy/workflow.log")).expect("run log");
    let starts = log.matches("started|compare-version|revision").count();
    assert_eq!(starts, 1, "the stage must start exactly once: {log}");
}

#[test]
fn workflow_criteria_decide_the_verdict_not_the_output_text() {
    let project = tempdir().expect("project");
    fs::create_dir(project.path().join(".plaesy")).expect("state dir");
    let spec_dir = tempdir().expect("spec dir");
    approve(project.path());

    // The version text is not "PASS", so this criterion fails even though the stage exits 0.
    let spec = write_spec(
        spec_dir.path(),
        spec_with(
            json!([
                {"id":"C1","stage":"revision","field":"exit","expected":"0"},
                {"id":"C2","stage":"revision","field":"output_head","expected":"PASS"}
            ]),
            true,
        ),
    );
    let output = plaesy(
        project.path(),
        &[
            "workflow",
            "run",
            "--spec",
            spec.to_str().expect("utf-8 path"),
        ],
        true,
    );
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    assert!(
        text.contains("criterion C2 (revision output_head = PASS): fail"),
        "{text}"
    );
    assert!(text.contains("verdict: fail"), "{text}");
}

#[test]
fn workflow_criterion_on_missing_evidence_is_unknown_not_pass() {
    let project = tempdir().expect("project");
    fs::create_dir(project.path().join(".plaesy")).expect("state dir");
    let spec_dir = tempdir().expect("spec dir");
    approve(project.path());
    // `build` is not approved, so it is refused and has no evidence. Its criterion must be
    // unknown, even though the other stage passes.
    let mut spec = spec_with(
        json!([
            {"id":"C1","stage":"revision","field":"exit","expected":"0"},
            {"id":"C2","stage":"build","field":"exit","expected":"0"}
        ]),
        true,
    );
    // The program must be absolute on every OS (`/x` is not absolute on Windows), and must not
    // exist. It is never approved, so it is refused before anything is looked up.
    let missing_tool = spec_dir.path().join("nonexistent-tool-for-test");
    spec["stages"].as_array_mut().expect("stages").push(json!({
        "id": "build",
        "program": missing_tool.to_str().expect("utf-8 path"),
        "args": []
    }));
    let spec_path = write_spec(spec_dir.path(), spec);
    let output = plaesy(
        project.path(),
        &[
            "workflow",
            "run",
            "--spec",
            spec_path.to_str().expect("utf-8 path"),
        ],
        true,
    );
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    assert!(
        text.contains("stage build: refused (approval_required)"),
        "{text}"
    );
    assert!(
        text.contains("criterion C2 (build exit = 0): unknown"),
        "{text}"
    );
    assert!(text.contains("verdict: unknown"), "{text}");
}

#[test]
fn workflow_relative_program_is_rejected_before_anything_runs() {
    let project = tempdir().expect("project");
    fs::create_dir(project.path().join(".plaesy")).expect("state dir");
    let spec_dir = tempdir().expect("spec dir");
    let spec = write_spec(
        spec_dir.path(),
        json!({"name":"bad","stages":[{"id":"s","program":"plaesy"}]}),
    );
    let output = plaesy(
        project.path(),
        &[
            "workflow",
            "run",
            "--spec",
            spec.to_str().expect("utf-8 path"),
        ],
        true,
    );
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 stderr");
    assert!(stderr.contains("absolute path"), "{stderr}");
    assert!(!project.path().join(".plaesy/workflow.log").exists());
}

fn approve(root: &Path) {
    let output = plaesy(
        root,
        &["approvals", "approve", &format!("exec:{PROGRAM}")],
        false,
    );
    assert!(output.status.success(), "approve failed: {output:?}");
}

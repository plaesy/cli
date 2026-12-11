//! `plaesy operator` through the real binary: lookup by id, authorization on retry, queue
//! availability, and redaction of a synthetic secret. Synthetic data only.

use plaesy::task_run::{replay, Event};
use plaesy_adapter_runstore::RunLog;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output};

const SECRET: &str = "sk-operatorCliSyntheticSecret0123456789abcdefXYZ";

fn plaesy(root: &Path, principal: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_plaesy"))
        .current_dir(root)
        .env("PLAESY_PRINCIPAL", principal)
        .args(args)
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A project with an owner `boss`, a plain principal `agent-1`, and one run `run-1` in `task-1`
/// that is running. The run is started through the CLI, then failed with a synthetic secret in
/// its reason, as an executor would record it.
fn project_with_failed_run() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".plaesy")).unwrap();
    let added = plaesy(
        root,
        "boss",
        &["principal", "add", "boss", "--role", "owner"],
    );
    assert!(added.status.success(), "{}", text(&added));
    let added = plaesy(
        root,
        "boss",
        &["principal", "add", "agent-1", "--role", "none"],
    );
    assert!(added.status.success(), "{}", text(&added));
    let submitted = plaesy(
        root,
        "boss",
        &["run", "submit", "--task", "task-1", "--run", "run-1"],
    );
    assert!(submitted.status.success(), "{}", text(&submitted));
    let started = plaesy(root, "boss", &["run", "start", "--run", "run-1"]);
    assert!(started.status.success(), "{}", text(&started));

    let log = RunLog::open(root.join(".plaesy").join("runs.log"));
    let mut run = replay(&log, "task-1", "run-1", 3).unwrap();
    run.apply_logged(
        &log,
        &Event::Fail {
            reason: format!("auth_failed {SECRET}"),
        },
    )
    .unwrap();
    dir
}

fn project_with_running_run() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".plaesy")).unwrap();
    for (principal, role) in [("boss", "owner"), ("agent-1", "none")] {
        let added = plaesy(
            root,
            "boss",
            &["principal", "add", principal, "--role", role],
        );
        assert!(added.status.success(), "{}", text(&added));
    }
    let submitted = plaesy(
        root,
        "boss",
        &["run", "submit", "--task", "task-1", "--run", "run-1"],
    );
    assert!(submitted.status.success(), "{}", text(&submitted));
    let started = plaesy(root, "boss", &["run", "start", "--run", "run-1"]);
    assert!(started.status.success(), "{}", text(&started));
    dir
}

#[test]
fn operator_cli_show_finds_run_by_id_without_printing_the_secret() {
    let dir = project_with_failed_run();
    let root = dir.path();

    let shown = plaesy(
        root,
        "agent-1",
        &["operator", "show", "--run", "run-1", "--json"],
    );
    assert!(shown.status.success(), "{}", text(&shown));
    let stdout = String::from_utf8_lossy(&shown.stdout).into_owned();
    assert!(!stdout.contains("operatorCliSyntheticSecret"), "{stdout}");
    let value: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(value["task"], "task-1");
    assert_eq!(value["run"], "run-1");
    assert_eq!(value["state"], "failed");
    assert_eq!(value["owner"], "boss");
    assert!(value["created_at"].is_u64());
    assert!(value["updated_at"].is_u64());
    assert!(value["reason"].as_str().unwrap().starts_with("auth_failed"));

    let missing = plaesy(root, "agent-1", &["operator", "show", "--run", "run-404"]);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("no run named run-404"));
}

#[test]
fn operator_cli_retry_by_plain_principal_is_denied_and_audited_by_run() {
    let dir = project_with_failed_run();
    let root = dir.path();

    let denied = plaesy(root, "agent-1", &["operator", "retry", "--run", "run-1"]);
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("denied: not_run_owner"));
    let audit = std::fs::read_to_string(root.join(".plaesy").join("audit.log")).unwrap();
    assert!(
        audit
            .lines()
            .any(|line| line.contains("retry:task-1/run-1") && line.contains("|deny|")),
        "{audit}"
    );

    let retried = plaesy(
        root,
        "boss",
        &["operator", "retry", "--run", "run-1", "--new-run", "run-1b"],
    );
    assert!(retried.status.success(), "{}", text(&retried));
    let status = plaesy(root, "boss", &["operator", "status", "--json"]);
    assert!(status.status.success(), "{}", text(&status));
    let value: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&status.stdout).trim()).unwrap();
    assert_eq!(value["queue"], "ok");
    assert_eq!(value["runs"], 2);
}

#[test]
fn operator_cli_cancel_is_authorized_audited_and_persists_cancelled_state() {
    let dir = project_with_running_run();
    let root = dir.path();

    let denied = plaesy(root, "agent-1", &["operator", "cancel", "--run", "run-1"]);
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("denied: not_run_owner"));

    let cancelled = plaesy(root, "boss", &["operator", "cancel", "--run", "run-1"]);
    assert!(cancelled.status.success(), "{}", text(&cancelled));
    assert!(String::from_utf8_lossy(&cancelled.stdout).contains("state=cancelled"));

    let shown = plaesy(
        root,
        "agent-1",
        &["operator", "show", "--run", "run-1", "--json"],
    );
    assert!(shown.status.success(), "{}", text(&shown));
    let value: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&shown.stdout).trim()).unwrap();
    assert_eq!(value["state"], "cancelled");

    let audit = std::fs::read_to_string(root.join(".plaesy").join("audit.log")).unwrap();
    assert!(
        audit.lines().any(|line| line.contains("|cancel|allow|")),
        "{audit}"
    );
}

#[test]
fn operator_cli_recover_requeues_a_running_run_for_the_owner() {
    let dir = project_with_running_run();
    let root = dir.path();

    let recovered = plaesy(root, "boss", &["operator", "recover", "--run", "run-1"]);
    assert!(recovered.status.success(), "{}", text(&recovered));
    assert!(String::from_utf8_lossy(&recovered.stdout).contains("state=queued"));

    let shown = plaesy(
        root,
        "agent-1",
        &["operator", "show", "--run", "run-1", "--json"],
    );
    assert!(shown.status.success(), "{}", text(&shown));
    let value: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&shown.stdout).trim()).unwrap();
    assert_eq!(value["state"], "queued");
}

#[test]
fn operator_cli_status_reports_queue_unavailable_for_a_torn_run_log() {
    let dir = project_with_failed_run();
    let root = dir.path();
    let healthy = plaesy(root, "boss", &["operator", "status"]);
    assert!(healthy.status.success(), "{}", text(&healthy));
    assert!(String::from_utf8_lossy(&healthy.stdout).starts_with("queue ok"));

    let mut log = std::fs::OpenOptions::new()
        .append(true)
        .open(root.join(".plaesy").join("runs.log"))
        .unwrap();
    log.write_all(b"0123456789abcdef task-1|run-2").unwrap();
    drop(log);

    let unavailable = plaesy(root, "boss", &["operator", "status"]);
    assert!(!unavailable.status.success(), "{}", text(&unavailable));
    assert!(String::from_utf8_lossy(&unavailable.stderr).contains("queue unavailable"));
    assert!(!String::from_utf8_lossy(&unavailable.stdout).contains("queue ok"));
}

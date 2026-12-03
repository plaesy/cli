use super::{fetch, recover_at, retry_at, run_json, run_line, show_at, status_at, unavailable};
use crate::cli::principal;
use crate::cli::run::{change_at, open_log, submit_at, Change, DEFAULT_MAX_ATTEMPTS};
use plaesy_adapter_runstore::{AuthzAuditLog, RunLog};
use plaesy_domain_workflow::runstore::audit::{AuditQuery, AuditRecord};
use plaesy_domain_workflow::task_run::{list_runs, replay, Event, RunState};
use std::io::Write;
use std::path::Path;

/// A project with an owner `boss`, an operator `ops`, and plain principals `agent-1`, `agent-2`.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    principal::add_at(root, "boss", "owner", Some("boss")).unwrap();
    principal::add_at(root, "ops", "operator", Some("boss")).unwrap();
    principal::add_at(root, "agent-1", "none", Some("boss")).unwrap();
    principal::add_at(root, "agent-2", "none", Some("boss")).unwrap();
    dir
}

/// Applies one event to a stored run, as the controller would.
fn apply(root: &Path, task: &str, run_id: &str, event: &Event) {
    let log = RunLog::open(root.join(".plaesy").join("runs.log"));
    let mut run = replay(&log, task, run_id, DEFAULT_MAX_ATTEMPTS).unwrap();
    run.apply_logged(&log, event).unwrap();
}

fn audit(root: &Path) -> Vec<AuditRecord> {
    AuthzAuditLog::in_project(root)
        .unwrap()
        .list(&AuditQuery::default())
        .unwrap()
        .entries
}

fn queued_run_count(root: &Path) -> usize {
    let log = RunLog::open(root.join(".plaesy").join("runs.log"));
    list_runs(&log).unwrap().len()
}

#[test]
fn operator_show_reports_state_reason_owner_and_timestamps() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    change_at(root, "run-1", Some("ops"), Change::Start).unwrap();
    apply(
        root,
        "task-1",
        "run-1",
        &Event::Fail {
            reason: "disk_full".to_owned(),
        },
    );

    let log = open_log(root).unwrap();
    let run = fetch(&log, "run-1").unwrap();
    assert_eq!(
        run.state,
        RunState::Failed {
            reason: "disk_full".to_owned()
        }
    );
    assert_eq!(run.owner, "boss");
    assert!(run.created_at.is_some());
    assert!(run.updated_at.is_some());

    let line = run_line(&run);
    assert!(line.contains("state=failed"), "{line}");
    assert!(line.contains("reason=disk_full"), "{line}");
    assert!(line.contains("owner=boss"), "{line}");
    let json = run_json(&run);
    assert_eq!(json["state"], "failed");
    assert_eq!(json["reason"], "disk_full");
    assert!(json["evidence"].is_null());
    show_at(root, "run-1", true).unwrap();
    assert!(show_at(root, "run-404", false)
        .unwrap_err()
        .to_string()
        .contains("no run named run-404"));
}

#[test]
fn operator_retry_failed_run_queues_new_run_owned_by_caller_and_keeps_the_old_one() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    change_at(root, "run-1", Some("ops"), Change::Start).unwrap();
    apply(
        root,
        "task-1",
        "run-1",
        &Event::Fail {
            reason: "timeout_upstream".to_owned(),
        },
    );

    retry_at(root, "run-1", Some("run-1b"), Some("ops")).unwrap();

    let log = open_log(root).unwrap();
    let original = fetch(&log, "run-1").unwrap();
    assert!(matches!(original.state, RunState::Failed { .. }));
    let retried = fetch(&log, "run-1b").unwrap();
    assert_eq!(retried.state, RunState::Queued);
    assert_eq!(retried.task_id, "task-1");
    assert_eq!(retried.owner, "ops");
    assert!(audit(root)
        .iter()
        .any(|record| record.action == "retry:task-1/run-1" && record.allowed));
}

#[test]
fn operator_retry_denied_for_plain_principal_changes_nothing_and_is_audited() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    change_at(root, "run-1", Some("ops"), Change::Start).unwrap();
    apply(
        root,
        "task-1",
        "run-1",
        &Event::Fail {
            reason: "bad_input".to_owned(),
        },
    );
    let before = queued_run_count(root);

    let error = retry_at(root, "run-1", None, Some("agent-2")).unwrap_err();
    assert_eq!(error.to_string(), "denied: not_run_owner");
    assert_eq!(queued_run_count(root), before);
    let denial = audit(root)
        .into_iter()
        .find(|record| record.action == "retry:task-1/run-1")
        .unwrap();
    assert!(!denial.allowed);
    assert_eq!(denial.reason, "not_run_owner");
    assert_eq!(denial.principal, "agent-2");
}

#[test]
fn operator_retry_refuses_a_run_that_has_not_ended_in_failure() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    let error = retry_at(root, "run-1", None, Some("boss")).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("only failed, timed_out, or cancelled runs"),
        "{error}"
    );
    assert_eq!(queued_run_count(root), 1);
}

#[test]
fn operator_recover_interrupted_run_requeues_and_refuses_a_queued_run() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    change_at(root, "run-1", Some("ops"), Change::Start).unwrap();
    apply(root, "task-1", "run-1", &Event::Restart);

    recover_at(root, "run-1", Some("ops")).unwrap();
    let log = open_log(root).unwrap();
    let recovered = fetch(&log, "run-1").unwrap();
    assert_eq!(recovered.state, RunState::Queued);
    assert_eq!(recovered.attempt, 2);
    assert!(audit(root)
        .iter()
        .any(|record| record.action == "recover:task-1/run-1" && record.allowed));

    submit_at(root, "task-2", Some("run-2"), Some("boss")).unwrap();
    let error = recover_at(root, "run-2", Some("ops")).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("only running or interrupted runs"),
        "{error}"
    );
}

#[test]
fn operator_recover_denied_for_other_principal_is_audited() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    change_at(root, "run-1", Some("ops"), Change::Start).unwrap();
    apply(root, "task-1", "run-1", &Event::Restart);

    let error = recover_at(root, "run-1", Some("agent-1")).unwrap_err();
    assert_eq!(error.to_string(), "denied: not_run_owner");
    let log = open_log(root).unwrap();
    assert_eq!(fetch(&log, "run-1").unwrap().state, RunState::Interrupted);
    assert!(audit(root)
        .iter()
        .any(|record| record.action == "recover:task-1/run-1" && !record.allowed));
}

#[test]
fn operator_status_reports_queue_unavailable_for_a_torn_log_and_ok_otherwise() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    status_at(root, false).unwrap();
    status_at(root, true).unwrap();

    let mut log = std::fs::OpenOptions::new()
        .append(true)
        .open(root.join(".plaesy").join("runs.log"))
        .unwrap();
    log.write_all(b"0123456789abcdef task-1|run-2").unwrap();
    drop(log);

    let error = status_at(root, false).unwrap_err();
    assert!(
        error.to_string().starts_with("queue unavailable:"),
        "{error}"
    );
    assert!(show_at(root, "run-1", false)
        .unwrap_err()
        .to_string()
        .starts_with("queue unavailable:"));
}

#[test]
fn operator_output_redacts_synthetic_secret_in_run_and_error_text() {
    const SECRET_BODY: &str = "operatorSyntheticSecret0123456789abcdefXYZ";
    let secret = format!("sk-{SECRET_BODY}");
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    change_at(root, "run-1", Some("ops"), Change::Start).unwrap();
    apply(
        root,
        "task-1",
        "run-1",
        &Event::Fail {
            reason: format!("auth_failed {secret}"),
        },
    );

    let log = open_log(root).unwrap();
    let run = fetch(&log, "run-1").unwrap();
    let line = run_line(&run);
    let json = run_json(&run).to_string();
    assert!(!line.contains(SECRET_BODY), "{line}");
    assert!(!json.contains(SECRET_BODY), "{json}");
    assert!(line.contains("state=failed"), "{line}");

    let error = unavailable(format!("cannot read {secret}")).to_string();
    assert!(!error.contains(SECRET_BODY), "{error}");
    assert!(error.starts_with("queue unavailable:"));
}

use super::{change_at, submit_at, Change, DEFAULT_MAX_ATTEMPTS};
use crate::cli::principal;
use plaesy_adapter_runstore::{AuthzAuditLog, RunLog};
use plaesy_domain_workflow::runstore::audit::AuditQuery;
use plaesy_domain_workflow::task_run::{list_runs, replay, Event, Run, RunState};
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

fn state_of(root: &Path, run_id: &str) -> RunState {
    let log = RunLog::open(root.join(".plaesy").join("runs.log"));
    let (task, _) = list_runs(&log)
        .unwrap()
        .into_iter()
        .find(|(_, run)| run == run_id)
        .unwrap();
    replay(&log, &task, run_id, DEFAULT_MAX_ATTEMPTS)
        .unwrap()
        .state
}

fn audit(root: &Path) -> Vec<plaesy_domain_workflow::runstore::audit::AuditRecord> {
    AuthzAuditLog::in_project(root)
        .unwrap()
        .list(&AuditQuery::default())
        .unwrap()
        .entries
}

#[test]
fn run_owner_and_operator_control_runs_and_each_step_is_allowed() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    change_at(root, "run-1", Some("ops"), Change::Start).unwrap();
    assert_eq!(state_of(root, "run-1"), RunState::Running);

    submit_at(root, "task-2", Some("run-2"), Some("agent-1")).unwrap();
    change_at(root, "run-2", Some("agent-1"), Change::Cancel).unwrap();
    assert_eq!(state_of(root, "run-2"), RunState::Cancelled);
    assert!(audit(root).iter().all(|record| record.allowed));
}

#[test]
fn run_plain_principal_cannot_start_or_cancel_another_principals_run() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();

    let start = change_at(root, "run-1", Some("agent-2"), Change::Start).unwrap_err();
    assert_eq!(start.to_string(), "denied: not_run_owner");
    let cancel = change_at(root, "run-1", Some("agent-2"), Change::Cancel).unwrap_err();
    assert_eq!(cancel.to_string(), "denied: not_run_owner");

    // A denial changes no run, and each denial is in the audit log with its reason.
    assert_eq!(state_of(root, "run-1"), RunState::Queued);
    let denials: Vec<_> = audit(root)
        .into_iter()
        .filter(|record| !record.allowed)
        .collect();
    assert_eq!(denials.len(), 2);
    assert!(denials
        .iter()
        .all(|record| record.reason == "not_run_owner"));
    assert!(denials.iter().all(|record| record.principal == "agent-2"));
}

#[test]
fn run_unknown_principal_is_denied_without_changing_the_run() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    let error = change_at(root, "run-1", Some("ghost"), Change::Cancel).unwrap_err();
    assert_eq!(error.to_string(), "denied: unknown_principal");
    assert_eq!(state_of(root, "run-1"), RunState::Queued);
}

#[test]
fn run_principal_of_another_project_cannot_control_runs_here() {
    let here = project();
    let other = project();
    // `outsider` is registered only in the other project.
    principal::add_at(other.path(), "outsider", "owner", Some("boss")).unwrap();
    submit_at(here.path(), "task-1", Some("run-1"), Some("boss")).unwrap();

    let error = change_at(here.path(), "run-1", Some("outsider"), Change::Cancel).unwrap_err();
    assert_eq!(error.to_string(), "denied: unknown_principal");
    assert_eq!(state_of(here.path(), "run-1"), RunState::Queued);
}

#[test]
fn run_state_is_read_back_by_the_next_command() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    change_at(root, "run-1", Some("boss"), Change::Start).unwrap();
    // A later command sees Running and can cancel it.
    change_at(root, "run-1", Some("boss"), Change::Cancel).unwrap();
    assert_eq!(state_of(root, "run-1"), RunState::Cancelled);
    // The state machine refuses a second cancel.
    assert!(change_at(root, "run-1", Some("boss"), Change::Cancel).is_err());
}

#[test]
fn run_legacy_log_is_migrated_on_open_and_keeps_authorization_rules() {
    let dir = project();
    let root = dir.path();
    // A runs.log written before owners were recorded: no owner records.
    let legacy = RunLog::open(root.join(".plaesy").join("runs.log"));
    let mut old = Run::new("task-1", "run-1", DEFAULT_MAX_ATTEMPTS);
    old.apply_logged(&legacy, &Event::Start).unwrap();

    // Unowned, so only an operator may control it.
    let error = change_at(root, "run-1", Some("agent-1"), Change::Cancel).unwrap_err();
    assert_eq!(error.to_string(), "denied: not_run_owner");
    change_at(root, "run-1", Some("ops"), Change::Cancel).unwrap();
    assert_eq!(state_of(root, "run-1"), RunState::Cancelled);
}

#[test]
fn run_torn_log_refuses_commands_and_is_not_written() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    let path = root.join(".plaesy").join("runs.log");
    let mut raw = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    raw.write_all(b"deadbeef half-written").unwrap();
    drop(raw);
    let before = std::fs::read(&path).unwrap();

    let error = change_at(root, "run-1", Some("boss"), Change::Start).unwrap_err();
    assert!(error.to_string().contains("torn record"), "{error}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn run_submit_refuses_an_existing_run_id_and_bad_ids() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("boss")).unwrap();
    assert!(submit_at(root, "task-2", Some("run-1"), Some("boss")).is_err());
    assert!(submit_at(root, "a|b", None, Some("boss")).is_err());
    assert!(change_at(root, "missing", Some("boss"), Change::Start).is_err());
}

#[test]
fn run_submit_by_a_principal_without_rights_is_still_allowed_for_registered_principals() {
    // Submit needs only a registered principal in the project (spec section 12.1).
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-9"), Some("agent-2")).unwrap();
    assert_eq!(state_of(root, "run-9"), RunState::Queued);
}

#[test]
fn run_replay_keeps_the_owner_across_commands() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("run-1"), Some("agent-1")).unwrap();
    let log = RunLog::open(root.join(".plaesy").join("runs.log"));
    let (task, _) = list_runs(&log).unwrap().remove(0);
    assert_eq!(
        replay(&log, &task, "run-1", DEFAULT_MAX_ATTEMPTS)
            .unwrap()
            .owner,
        "agent-1"
    );
}

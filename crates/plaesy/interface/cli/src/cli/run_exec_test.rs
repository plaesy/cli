use super::{
    exec_at, reconcile_at, reconcile_at_with_adapter, run_json, settle_deferred_at, show_at,
    FakeOutcome, EVIDENCE_DIR,
};
use crate::cli::principal;
use crate::cli::run::{submit_at, submit_at_scoped, DEFAULT_MAX_ATTEMPTS};
use plaesy_adapter_runstore::{AuthzAuditLog, RunLog, RunSink};
use plaesy_adapter_runtime::adapter::{
    FakeAdapter, OperationIdentity, ReconciliationOutcome, Script,
};
use plaesy_common::evidence::{EvidenceRef, EvidenceStore};
use plaesy_domain_workflow::runstore::audit::AuditQuery;
use plaesy_domain_workflow::task_run::{list_runs, replay, CompletionOutcome, Event, RunState};
use std::path::Path;

/// A project with an owner `boss`, a plain principal `agent-1` and a second plain `agent-2`.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    principal::add_at(root, "boss", "owner", Some("boss")).unwrap();
    principal::add_at(root, "agent-1", "none", Some("boss")).unwrap();
    principal::add_at(root, "agent-2", "none", Some("boss")).unwrap();
    dir
}

fn log_of(root: &Path) -> RunLog {
    RunLog::open(root.join(".plaesy").join("runs.log"))
}

fn state_of(root: &Path, run_id: &str) -> RunState {
    let log = log_of(root);
    let (task, _) = list_runs(&log)
        .unwrap()
        .into_iter()
        .find(|(_, run)| run == run_id)
        .unwrap();
    replay(&log, &task, run_id, DEFAULT_MAX_ATTEMPTS)
        .unwrap()
        .state
}

#[test]
fn cli_persists_supplied_project_session_and_idempotency_identity() {
    let dir = project();
    let root = dir.path();
    submit_at_scoped(
        root,
        "task-1",
        Some("scoped-run"),
        Some("agent-1"),
        Some("project-explicit"),
        Some("session-explicit"),
        Some("request-explicit"),
    )
    .unwrap();

    let run = replay(&log_of(root), "task-1", "scoped-run", DEFAULT_MAX_ATTEMPTS).unwrap();
    assert_eq!(run.project_id, "project-explicit");
    assert_eq!(run.session_id, "session-explicit");
    assert_eq!(run.idempotency_key, "request-explicit");
    assert!(log_of(root)
        .recover()
        .unwrap()
        .records
        .iter()
        .any(
            |record| record.contains("v1|project-explicit|task-1|scoped-run")
                && record.contains("|session-explicit|")
                && record.contains("|request-explicit|")
        ));
}

#[test]
fn duplicate_cli_execution_attempt_does_not_append_events() {
    let dir = project();
    let root = dir.path();
    submit_at_scoped(
        root,
        "task-1",
        Some("idempotent-run"),
        Some("agent-1"),
        Some("project-explicit"),
        Some("session-explicit"),
        Some("request-explicit"),
    )
    .unwrap();
    exec_at(
        root,
        "idempotent-run",
        Some("agent-1"),
        FakeOutcome::Succeed,
        "unused",
    )
    .unwrap();
    let before = log_of(root).recover().unwrap().records;

    assert!(exec_at(
        root,
        "idempotent-run",
        Some("agent-1"),
        FakeOutcome::Succeed,
        "unused",
    )
    .is_err());
    assert_eq!(log_of(root).recover().unwrap().records, before);
}

fn audit_len(root: &Path) -> usize {
    AuthzAuditLog::in_project(root)
        .unwrap()
        .list(&AuditQuery::default())
        .unwrap()
        .entries
        .len()
}

/// Appends events to a run the way an earlier process would have, so tests can set up a
/// run that was left `running`, interrupted, or out of attempts.
fn append_events(root: &Path, run_id: &str, events: &[Event]) {
    let log = log_of(root);
    let (task, _) = list_runs(&log)
        .unwrap()
        .into_iter()
        .find(|(_, run)| run == run_id)
        .unwrap();
    let mut run = replay(&log, &task, run_id, DEFAULT_MAX_ATTEMPTS).unwrap();
    for event in events {
        run.apply_logged(&log, event).unwrap();
    }
}

#[test]
fn run_exec_success_stores_evidence_then_records_complete() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("r1"), Some("agent-1")).unwrap();
    exec_at(root, "r1", Some("agent-1"), FakeOutcome::Succeed, "unused").unwrap();

    let RunState::ExecutionCompleted {
        outcome: CompletionOutcome::Succeeded { evidence },
    } = state_of(root, "r1")
    else {
        panic!("run r1 did not complete successfully");
    };
    let hash = evidence
        .strip_prefix("sha256:")
        .expect("evidence is a sha256 reference");
    // `get` re-verifies the bytes against the hash, so this proves the artifact was stored.
    let bytes = EvidenceStore::open(root.join(".plaesy").join(EVIDENCE_DIR))
        .get(&EvidenceRef {
            sha256: hash.to_owned(),
        })
        .unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("plaesy fake run r1 task task-1 attempt 1"));
}

#[test]
fn run_exec_settles_deferred_work_as_distinct_durable_events() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("r-deferred"), Some("agent-1")).unwrap();
    exec_at(
        root,
        "r-deferred",
        Some("agent-1"),
        FakeOutcome::Succeed,
        "unused",
    )
    .unwrap();
    settle_deferred_at(root, "r-deferred", Some("agent-1"), "callback delivered").unwrap();
    assert_eq!(
        state_of(root, "r-deferred"),
        RunState::DeferredWorkSettled {
            reason: "callback delivered".into()
        }
    );
    let records = log_of(root).recover().unwrap().records;
    assert!(records
        .iter()
        .any(|record| record.contains("session_close")));
    assert!(records
        .iter()
        .any(|record| record.contains("execution_complete_success")));
    assert!(records
        .iter()
        .any(|record| record.contains("wait_for_deferred_work")));
    assert!(records
        .iter()
        .any(|record| record.contains("settle_deferred_work")));
}

#[test]
fn run_exec_records_scripted_failure_timeout_and_cancel() {
    let dir = project();
    let root = dir.path();
    for (run, outcome) in [
        ("r-fail", FakeOutcome::Fail),
        ("r-timeout", FakeOutcome::Timeout),
        ("r-cancel", FakeOutcome::Cancel),
    ] {
        submit_at(root, "task-1", Some(run), Some("agent-1")).unwrap();
        exec_at(root, run, Some("agent-1"), outcome, "boom").unwrap();
    }
    assert_eq!(
        state_of(root, "r-fail"),
        RunState::ExecutionCompleted {
            outcome: CompletionOutcome::Failed {
                reason: "boom".to_owned()
            }
        }
    );
    assert_eq!(state_of(root, "r-timeout"), RunState::TimedOut);
    assert_eq!(state_of(root, "r-cancel"), RunState::Cancelled);
}

#[test]
fn run_exec_denied_for_a_principal_that_does_not_own_the_run_changes_nothing() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("r1"), Some("agent-1")).unwrap();
    let before = audit_len(root);
    let err = exec_at(root, "r1", Some("agent-2"), FakeOutcome::Succeed, "x").unwrap_err();
    assert!(err.to_string().contains("not_run_owner"), "{err}");
    assert_eq!(state_of(root, "r1"), RunState::Queued);
    assert!(audit_len(root) > before, "denial must be audited");
}

#[test]
fn run_exec_recovers_a_run_left_running_as_a_new_attempt() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("r1"), Some("agent-1")).unwrap();
    // An earlier process started the run and died before it recorded an outcome.
    append_events(root, "r1", &[Event::Start]);

    exec_at(root, "r1", Some("agent-1"), FakeOutcome::Succeed, "x").unwrap();

    let log = log_of(root);
    let run = replay(&log, "task-1", "r1", DEFAULT_MAX_ATTEMPTS).unwrap();
    assert_eq!(run.attempt, 2);
    assert!(matches!(
        run.state,
        RunState::ExecutionCompleted {
            outcome: CompletionOutcome::Succeeded { .. }
        }
    ));
}

#[test]
fn run_exec_fails_with_retry_exhausted_when_no_attempt_is_left() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("r1"), Some("agent-1")).unwrap();
    // Three attempts, the last one interrupted: no attempt remains under the default policy.
    append_events(
        root,
        "r1",
        &[
            Event::Start,
            Event::Restart,
            Event::Requeue,
            Event::Start,
            Event::Restart,
            Event::Requeue,
            Event::Start,
        ],
    );

    let err = exec_at(root, "r1", Some("agent-1"), FakeOutcome::Succeed, "x").unwrap_err();
    assert!(err.to_string().contains("cannot start"), "{err}");
    assert_eq!(
        state_of(root, "r1"),
        RunState::Failed {
            reason: "retry_exhausted".to_owned()
        }
    );
}

#[test]
fn run_exec_refuses_a_run_that_already_has_an_outcome() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("r1"), Some("agent-1")).unwrap();
    exec_at(root, "r1", Some("agent-1"), FakeOutcome::Succeed, "x").unwrap();
    let before = state_of(root, "r1");

    assert!(exec_at(root, "r1", Some("agent-1"), FakeOutcome::Succeed, "x").is_err());
    assert_eq!(state_of(root, "r1"), before);
}

#[test]
fn run_exec_rejects_a_reason_with_a_line_break_before_any_write() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("r1"), Some("agent-1")).unwrap();
    let err = exec_at(root, "r1", Some("agent-1"), FakeOutcome::Fail, "a\nb").unwrap_err();
    assert!(err.to_string().contains("line break"), "{err}");
    assert_eq!(state_of(root, "r1"), RunState::Queued);
}

#[test]
fn run_exec_json_view_names_state_owner_and_evidence() {
    let dir = project();
    let root = dir.path();
    submit_at(root, "task-1", Some("r1"), Some("agent-1")).unwrap();
    exec_at(root, "r1", Some("agent-1"), FakeOutcome::Succeed, "x").unwrap();
    show_at(root, "r1", true).unwrap();

    let run = replay(&log_of(root), "task-1", "r1", DEFAULT_MAX_ATTEMPTS).unwrap();
    let view = run_json(&run);
    assert_eq!(view["state"], "execution_completed");
    assert_eq!(view["outcome"], "succeeded");
    assert_eq!(view["owner"], "agent-1");
    assert!(view["evidence"].as_str().unwrap().starts_with("sha256:"));
}

fn make_ambiguous(root: &Path, run_id: &str) {
    submit_at_scoped(
        root,
        "task-1",
        Some(run_id),
        Some("agent-1"),
        Some("project-explicit"),
        Some("session-explicit"),
        Some("request-explicit"),
    )
    .unwrap();
    append_events(
        root,
        run_id,
        &[
            Event::Start,
            Event::Restart,
            Event::AmbiguousExternalOutcome {
                reason: "response lost".into(),
            },
        ],
    );
}

#[test]
fn reconcile_unresolved_is_owner_authenticated_derived_and_idempotent() {
    let dir = project();
    let root = dir.path();
    make_ambiguous(root, "r-reconcile");
    let before = log_of(root).recover().unwrap().records.len();

    reconcile_at(root, "r-reconcile", Some("agent-1"), None, None, None).unwrap();
    let after_first = log_of(root).recover().unwrap().records;
    assert_eq!(after_first.len(), before + 1);
    assert!(matches!(
        state_of(root, "r-reconcile"),
        RunState::AmbiguousExternalOutcome { .. }
    ));

    reconcile_at(root, "r-reconcile", Some("agent-1"), None, None, None).unwrap();
    assert_eq!(log_of(root).recover().unwrap().records, after_first);
}

#[test]
fn reconcile_resolved_success_records_event_and_rejects_conflicting_identity_or_state() {
    let dir = project();
    let root = dir.path();
    make_ambiguous(root, "r-resolve");
    let operation =
        OperationIdentity::new("project-explicit", "r-resolve", 1, "request-explicit").unwrap();
    let mut adapter = FakeAdapter::new(Script::Timeout).with_reconciliation(
        operation,
        ReconciliationOutcome::ResolvedSuccess {
            evidence: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                .into(),
        },
    );
    reconcile_at_with_adapter(
        root,
        "r-resolve",
        Some("agent-1"),
        Some("project-explicit"),
        Some(1),
        Some("request-explicit"),
        &mut adapter,
    )
    .unwrap();
    assert!(matches!(
        state_of(root, "r-resolve"),
        RunState::ExecutionCompleted { .. }
    ));
    let records = log_of(root).recover().unwrap().records;
    assert_eq!(
        records
            .iter()
            .filter(|record| record.contains("reconcile_success"))
            .count(),
        1
    );

    let conflict = reconcile_at(
        root,
        "r-resolve",
        Some("agent-1"),
        Some("other-project"),
        None,
        None,
    )
    .unwrap_err();
    assert!(conflict.to_string().contains("conflicts"));
    assert_eq!(log_of(root).recover().unwrap().records, records);

    let non_ambiguous =
        reconcile_at(root, "r-resolve", Some("agent-1"), None, None, None).unwrap_err();
    assert!(non_ambiguous.to_string().contains("cannot be reconciled"));
}

use super::*;
use crate::runstore::MemoryLog;
use crate::task_run::{LifecycleOutcome, RunState};

const EVIDENCE: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn worker_facade_has_canonical_operation_parity_and_fails_closed() {
    assert_eq!(WORKER_OPERATIONS, CANONICAL_OPERATIONS);
    assert_eq!(
        <WorkerPersistenceFacade<'_, MemoryLog> as SessionStore>::operations(),
        CANONICAL_OPERATIONS
    );
    let log = MemoryLog::default();
    let worker = WorkerPersistenceFacade::new(&log);
    assert_eq!(
        worker.require_operation(StoreOperation::Unsupported),
        Err(PersistenceError::UnsupportedOperation(
            StoreOperation::Unsupported
        ))
    );
    let canonical = CanonicalStore::new(&log);
    assert_eq!(
        canonical.require_operation(StoreOperation::Unsupported),
        Err(PersistenceError::UnsupportedOperation(
            StoreOperation::Unsupported
        ))
    );
}

#[test]
fn disposable_storage_persists_distinct_session_execution_and_settlement_outcomes() {
    let log = MemoryLog::default();
    let worker = WorkerPersistenceFacade::new(&log);
    let mut run = worker.submit("task-1", "run-1", 3, "worker-1").unwrap();
    worker.apply(&mut run, &Event::Start).unwrap();
    worker.complete_execution(&mut run, EVIDENCE).unwrap();
    worker.defer_work(&mut run, "notify-1").unwrap();
    worker
        .settle_deferred(&mut run, "notify-1", "sent")
        .unwrap();
    worker.close_session(&mut run).unwrap();

    assert_eq!(
        run.state,
        RunState::Succeeded {
            evidence: EVIDENCE.into()
        }
    );
    assert_eq!(
        run.outcomes,
        vec![
            LifecycleOutcome::ExecutionCompleted {
                evidence: EVIDENCE.into()
            },
            LifecycleOutcome::DeferredSettlementPending {
                work_id: "notify-1".into()
            },
            LifecycleOutcome::DeferredSettlementCompleted {
                work_id: "notify-1".into(),
                result: "sent".into()
            },
            LifecycleOutcome::SessionClosed,
        ]
    );

    let restarted = worker.replay("task-1", "run-1", 3).unwrap();
    assert_eq!(restarted.outcomes, run.outcomes);
    assert_eq!(log.recover().unwrap().records.len(), 6);
}

#[test]
fn ambiguous_external_outcome_survives_restart_and_is_not_requeued() {
    let log = MemoryLog::default();
    let worker = WorkerPersistenceFacade::new(&log);
    let mut run = worker.submit("task-2", "run-2", 3, "worker-1").unwrap();
    worker.apply(&mut run, &Event::Start).unwrap();
    worker
        .mark_ambiguous_external(&mut run, "charge", "req-7")
        .unwrap();

    let restarted = worker.reconcile_restart("task-2", "run-2", 3).unwrap();
    assert_eq!(
        restarted.state,
        RunState::AmbiguousExternalOutcome {
            operation: "charge".into(),
            request_id: "req-7".into()
        }
    );
    assert!(restarted.outcomes.iter().any(|outcome| matches!(
        outcome,
        LifecycleOutcome::AmbiguousExternalOutcome { operation, request_id }
            if operation == "charge" && request_id == "req-7"
    )));
    assert_eq!(log.recover().unwrap().records.len(), 3);
}

#[test]
fn execution_completion_requires_hash_linked_acceptance_evidence() {
    let log = MemoryLog::default();
    let worker = WorkerPersistenceFacade::new(&log);
    let mut run = worker.submit("task-3", "run-3", 3, "worker-1").unwrap();
    worker.apply(&mut run, &Event::Start).unwrap();
    assert_eq!(
        worker.complete_execution(&mut run, "agent prose only"),
        Err(PersistenceError::Transition(
            TransitionError::InvalidEvidence
        ))
    );
    assert_eq!(log.recover().unwrap().records.len(), 2);
}

#[test]
fn idempotent_execution_completion_requires_matching_hash_linked_evidence() {
    let log = MemoryLog::default();
    let worker = WorkerPersistenceFacade::new(&log);
    let mut run = worker.submit("task-8", "run-8", 3, "worker-1").unwrap();
    worker.apply(&mut run, &Event::Start).unwrap();
    worker.complete_execution(&mut run, EVIDENCE).unwrap();

    assert_eq!(
        worker.complete_execution(&mut run, "agent prose only"),
        Err(PersistenceError::Transition(
            TransitionError::InvalidEvidence
        ))
    );
    let alternate_evidence =
        "sha256:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    assert_eq!(
        worker.complete_execution(&mut run, alternate_evidence),
        Err(PersistenceError::Transition(
            TransitionError::InvalidEvidence
        ))
    );
    assert_eq!(
        run.state,
        RunState::Succeeded {
            evidence: EVIDENCE.into()
        }
    );
    assert_eq!(
        run.outcomes,
        vec![LifecycleOutcome::ExecutionCompleted {
            evidence: EVIDENCE.into()
        }]
    );
    assert_eq!(log.recover().unwrap().records.len(), 3);
}

#[test]
fn restart_reconciles_interrupted_run_without_repeating_ambiguous_external_work() {
    let log = MemoryLog::default();
    let worker = WorkerPersistenceFacade::new(&log);
    let mut run = worker.submit("task-4", "run-4", 3, "worker-1").unwrap();
    worker.apply(&mut run, &Event::Start).unwrap();
    let recovered = worker.reconcile_restart("task-4", "run-4", 3).unwrap();
    assert_eq!(recovered.state, RunState::Queued);
    assert_eq!(recovered.attempt, 2);

    let mut ambiguous = worker.submit("task-5", "run-5", 3, "worker-1").unwrap();
    worker.apply(&mut ambiguous, &Event::Start).unwrap();
    worker
        .mark_ambiguous_external(&mut ambiguous, "write", "request-5")
        .unwrap();
    let reconciled = worker.reconcile_restart("task-5", "run-5", 3).unwrap();
    assert!(matches!(
        reconciled.state,
        RunState::AmbiguousExternalOutcome { .. }
    ));
    assert_eq!(reconciled.attempt, 1);
}

#[test]
fn duplicate_session_close_and_settlement_do_not_duplicate_outcomes() {
    let log = MemoryLog::default();
    let worker = WorkerPersistenceFacade::new(&log);
    let mut run = worker.submit("task-6", "run-6", 3, "worker-1").unwrap();
    worker.apply(&mut run, &Event::Start).unwrap();
    worker.complete_execution(&mut run, EVIDENCE).unwrap();
    worker.defer_work(&mut run, "work-6").unwrap();
    worker.defer_work(&mut run, "work-6").unwrap();
    worker.settle_deferred(&mut run, "work-6", "done").unwrap();
    worker.settle_deferred(&mut run, "work-6", "done").unwrap();
    worker.close_session(&mut run).unwrap();
    worker.close_session(&mut run).unwrap();
    assert_eq!(run.outcomes.len(), 4);
}

#[test]
fn encoded_lifecycle_fields_reject_delimiters_and_reserved_pending() {
    let log = MemoryLog::default();
    let worker = WorkerPersistenceFacade::new(&log);
    let mut run = worker.submit("task-7", "run-7", 3, "worker-1").unwrap();
    worker.apply(&mut run, &Event::Start).unwrap();

    assert!(matches!(
        worker.defer_work(&mut run, "notify:1"),
        Err(PersistenceError::Transition(_))
    ));
    assert!(matches!(
        worker.mark_ambiguous_external(&mut run, "write:1", "request-7"),
        Err(PersistenceError::Transition(_))
    ));
    assert!(matches!(
        worker.settle_deferred(&mut run, "notify-7", "pending"),
        Err(PersistenceError::Transition(_))
    ));
    assert_eq!(log.recover().unwrap().records.len(), 2);
}

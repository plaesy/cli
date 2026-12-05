use super::*;
use crate::runstore::MemoryLog;
use crate::task_run::{LifecycleOutcome, RunState};

#[test]
fn worker_facade_has_canonical_operation_parity_and_fails_closed() {
    assert_eq!(WORKER_OPERATIONS, CANONICAL_OPERATIONS);
    let log = MemoryLog::default();
    let worker = WorkerPersistenceFacade::new(&log);
    assert_eq!(
        worker.require_operation(StoreOperation::Unsupported),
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
    worker.complete_execution(&mut run, "evidence:1").unwrap();
    worker.defer_work(&mut run, "notify-1").unwrap();
    worker
        .settle_deferred(&mut run, "notify-1", "sent")
        .unwrap();
    worker.close_session(&mut run).unwrap();

    assert_eq!(
        run.state,
        RunState::Succeeded {
            evidence: "evidence:1".into()
        }
    );
    assert_eq!(
        run.outcomes,
        vec![
            LifecycleOutcome::ExecutionCompleted {
                evidence: "evidence:1".into()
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

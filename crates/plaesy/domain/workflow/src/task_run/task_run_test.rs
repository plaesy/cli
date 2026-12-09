use super::*;
use crate::runstore::MemoryLog;

#[test]
fn protected_operation_is_idempotent_and_conflicting_reuse_fails_closed() {
    let log = MemoryLog::default();
    let mut run = Run::scoped("project-1", "task-1", "run-1", "session-1", "request-1", 3);
    let identity = EventIdentity::new("project-1", "session-1", "event-1", 1, "request-1").unwrap();
    assert!(run
        .apply_idempotent_logged(&log, &Event::Start, &identity)
        .unwrap());
    assert!(!run
        .apply_idempotent_logged(&log, &Event::Start, &identity)
        .unwrap());
    assert_eq!(log.recover().unwrap().records.len(), 1);
    let conflict = EventIdentity::new("project-1", "session-1", "event-2", 2, "request-1").unwrap();
    assert_eq!(
        run.apply_idempotent_logged(&log, &Event::Cancel, &conflict),
        Err(TransitionError::ConflictingIdempotencyKey)
    );
}

#[test]
fn reconciliation_is_explicit_unresolved_then_resolved_and_replayable() {
    let log = MemoryLog::default();
    let mut run = Run::new("task-1", "run-1", 3);
    run.apply_logged(&log, &Event::Start).unwrap();
    run.apply_logged(&log, &Event::Restart).unwrap();
    run.apply_logged(
        &log,
        &Event::AmbiguousExternalOutcome {
            reason: "response lost".into(),
        },
    )
    .unwrap();
    run.apply_logged(
        &log,
        &Event::ReconcileExternal {
            outcome: ReconciliationOutcome::Unresolved {
                reason: "provider still unavailable".into(),
            },
        },
    )
    .unwrap();
    assert!(matches!(
        run.state,
        RunState::AmbiguousExternalOutcome { .. }
    ));
    run.apply_logged(
        &log,
        &Event::ReconcileExternal {
            outcome: ReconciliationOutcome::ResolvedFailure {
                reason: "provider rejected request".into(),
            },
        },
    )
    .unwrap();
    assert_eq!(
        replay(&log, "task-1", "run-1", 3).unwrap().state,
        RunState::ExecutionCompleted {
            outcome: CompletionOutcome::Failed {
                reason: "provider rejected request".into()
            }
        }
    );
}

#[test]
fn task_run_lifecycle_outcomes_require_payloads_and_follow_contract_order() {
    let mut run = Run::new("task-1", "run-1", 3);
    run.apply(&Event::Start).unwrap();
    assert_eq!(
        run.apply(&Event::ExecutionComplete {
            outcome: CompletionOutcome::Succeeded {
                evidence: "  ".into(),
            }
        }),
        Err(TransitionError::EmptyEvidence)
    );
    assert_eq!(
        run.apply(&Event::ExecutionComplete {
            outcome: CompletionOutcome::Succeeded {
                evidence: "receipt\nforbidden".into(),
            }
        }),
        Err(TransitionError::EmptyEvidence)
    );
    assert!(matches!(
        run.apply(&Event::WaitForDeferredWork),
        Err(TransitionError::Invalid { .. })
    ));
    run.apply(&Event::SessionClose).unwrap();
    assert!(matches!(
        run.apply(&Event::WaitForDeferredWork),
        Err(TransitionError::Invalid { .. })
    ));
    run.apply(&Event::ExecutionComplete {
        outcome: CompletionOutcome::Succeeded {
            evidence: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                .into(),
        },
    })
    .unwrap();
    assert_eq!(
        run.state,
        RunState::ExecutionCompleted {
            outcome: CompletionOutcome::Succeeded {
                evidence: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                    .into(),
            }
        }
    );
    assert!(matches!(
        run.apply(&Event::SettleDeferredWork {
            reason: "too early".into()
        }),
        Err(TransitionError::Invalid { .. })
    ));
    run.apply(&Event::WaitForDeferredWork).unwrap();
    assert_eq!(run.state, RunState::WaitingForDeferredWork);
    assert_eq!(
        run.apply(&Event::SettleDeferredWork {
            reason: "  ".into()
        }),
        Err(TransitionError::EmptyReason)
    );
    run.apply(&Event::SettleDeferredWork {
        reason: "callback delivered".into(),
    })
    .unwrap();
    assert_eq!(
        run.state,
        RunState::DeferredWorkSettled {
            reason: "callback delivered".into()
        }
    );
    assert!(matches!(
        run.apply(&Event::ExecutionComplete {
            outcome: CompletionOutcome::Succeeded {
                evidence: "late".into(),
            }
        }),
        Err(TransitionError::Invalid { .. })
    ));
}

#[test]
fn task_run_ambiguous_external_outcome_requires_reason_and_is_terminal() {
    let mut run = Run::new("task-1", "run-1", 3);
    run.apply(&Event::Start).unwrap();
    run.apply(&Event::Restart).unwrap();
    assert_eq!(
        run.apply(&Event::AmbiguousExternalOutcome {
            reason: "\t".into()
        }),
        Err(TransitionError::EmptyReason)
    );
    run.apply(&Event::AmbiguousExternalOutcome {
        reason: "response lost".into(),
    })
    .unwrap();
    assert_eq!(
        run.state,
        RunState::AmbiguousExternalOutcome {
            reason: "response lost".into()
        }
    );
    assert!(run.state.is_terminal());
    assert!(matches!(
        run.apply(&Event::ExecutionComplete {
            outcome: CompletionOutcome::Succeeded {
                evidence: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                    .into(),
            }
        }),
        Err(TransitionError::Invalid { .. })
    ));
}

#[test]
fn task_run_recovery_does_not_requeue_an_ambiguous_external_outcome() {
    let log = MemoryLog::default();
    let mut run = Run::new("task-1", "run-1", 3);
    run.apply_logged(&log, &Event::Start).unwrap();
    run.apply_logged(&log, &Event::Restart).unwrap();
    run.apply_logged(
        &log,
        &Event::AmbiguousExternalOutcome {
            reason: "external side effect may have happened".into(),
        },
    )
    .unwrap();
    let before = log.recover().unwrap().records;

    let recovered = recover(&log, "task-1", "run-1", 3).unwrap();
    assert_eq!(
        recovered.state,
        RunState::AmbiguousExternalOutcome {
            reason: "external side effect may have happened".into(),
        }
    );
    assert_eq!(log.recover().unwrap().records, before);
}

#[test]
fn task_run_execution_completion_preserves_failure_and_unknown_outcomes() {
    let mut failed = Run::new("task-1", "run-failed", 3);
    failed.apply(&Event::Start).unwrap();
    failed
        .apply(&Event::ExecutionComplete {
            outcome: CompletionOutcome::Failed {
                reason: "adapter rejected".into(),
            },
        })
        .unwrap();
    assert_eq!(
        failed.state,
        RunState::ExecutionCompleted {
            outcome: CompletionOutcome::Failed {
                reason: "adapter rejected".into(),
            }
        }
    );

    let mut unknown = Run::new("task-1", "run-unknown", 3);
    unknown.apply(&Event::Start).unwrap();
    unknown
        .apply(&Event::ExecutionComplete {
            outcome: CompletionOutcome::Unknown {
                reason: "external response was lost".into(),
            },
        })
        .unwrap();
    assert_eq!(
        unknown.state,
        RunState::ExecutionCompleted {
            outcome: CompletionOutcome::Unknown {
                reason: "external response was lost".into(),
            }
        }
    );
}

#[test]
fn task_run_lifecycle_events_append_and_replay_without_changing_run_id() {
    let log = MemoryLog::default();
    let mut run = Run::new("task-1", "run-1", 3);
    run.apply_logged(&log, &Event::Start).unwrap();
    run.apply_logged(&log, &Event::SessionClose).unwrap();
    run.apply_logged(
        &log,
        &Event::ExecutionComplete {
            outcome: CompletionOutcome::Succeeded {
                evidence: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                    .into(),
            },
        },
    )
    .unwrap();
    run.apply_logged(&log, &Event::WaitForDeferredWork).unwrap();
    run.apply_logged(
        &log,
        &Event::SettleDeferredWork {
            reason: "settled".into(),
        },
    )
    .unwrap();

    let replayed = replay(&log, "task-1", "run-1", 3).unwrap();
    assert_eq!(replayed.run_id, "run-1");
    assert_eq!(replayed.attempt, 1);
    assert_eq!(replayed.state, run.state);
    assert_eq!(
        log.recover().unwrap().records,
        vec![
            "v1|legacy-project|task-1|run-1|1|legacy-session|event-1|1|run:run-1|start",
            "v1|legacy-project|task-1|run-1|1|legacy-session|event-2|2|run:run-1|session_close",
            "v1|legacy-project|task-1|run-1|1|legacy-session|event-3|3|run:run-1|execution_complete_success:sha256:0000000000000000000000000000000000000000000000000000000000000000",
            "v1|legacy-project|task-1|run-1|1|legacy-session|event-4|4|run:run-1|wait_for_deferred_work",
            "v1|legacy-project|task-1|run-1|1|legacy-session|event-5|5|run:run-1|settle_deferred_work:settled",
        ]
    );
}

#[test]
fn task_run_ambiguous_external_outcome_replays_without_inferring_success() {
    let log = MemoryLog::default();
    let mut run = Run::new("task-1", "run-1", 3);
    run.apply_logged(&log, &Event::Start).unwrap();
    run.apply_logged(&log, &Event::Restart).unwrap();
    run.apply_logged(
        &log,
        &Event::AmbiguousExternalOutcome {
            reason: "no response after timeout".into(),
        },
    )
    .unwrap();

    let replayed = replay(&log, "task-1", "run-1", 3).unwrap();
    assert_eq!(replayed.run_id, "run-1");
    assert_eq!(
        replayed.state,
        RunState::AmbiguousExternalOutcome {
            reason: "no response after timeout".into()
        }
    );
}

#[test]
fn task_run_happy_path_succeeds_only_with_evidence() {
    let log = MemoryLog::default();
    let mut run = Run::new("task-1", "run-1", 3);
    run.apply_logged(&log, &Event::Start).unwrap();
    assert_eq!(
        run.apply_logged(
            &log,
            &Event::Complete {
                evidence: "  ".into()
            }
        ),
        Err(TransitionError::EmptyEvidence)
    );
    run.apply_logged(
        &log,
        &Event::Complete {
            evidence: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                .into(),
        },
    )
    .unwrap();
    assert_eq!(
        run.state,
        RunState::Succeeded {
            evidence: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
                .into()
        }
    );
    assert_eq!(log.recover().unwrap().records.len(), 2);
}

#[test]
fn task_run_rejects_separator_in_ids_before_writing() {
    let log = MemoryLog::default();
    for (task, run) in [
        ("task|1", "run-1"),
        ("task-1", "run|1"),
        ("task-1", "run\n1"),
    ] {
        let mut item = Run::new(task, run, 3);
        assert_eq!(
            item.apply_logged(&log, &Event::Start),
            Err(TransitionError::Log(RunLogError::InvalidPayload))
        );
        assert_eq!(item.state, RunState::Queued);
    }
    assert!(log.recover().unwrap().records.is_empty());
}

#[test]
fn task_run_recover_rejects_separator_in_ids() {
    let log = MemoryLog::default();
    assert_eq!(
        recover(&log, "task|1", "run-1", 3),
        Err(TransitionError::Log(RunLogError::InvalidPayload))
    );
}

#[test]
fn task_run_terminal_state_refuses_further_events() {
    let mut run = Run::new("task-1", "run-1", 3);
    run.apply(&Event::Start).unwrap();
    run.apply(&Event::Timeout).unwrap();
    assert!(run.state.is_terminal());
    assert!(matches!(
        run.apply(&Event::Start),
        Err(TransitionError::Invalid { .. })
    ));
}

#[test]
fn task_run_restart_while_running_is_requeued_within_policy() {
    let log = MemoryLog::default();
    let mut run = Run::new("task-1", "run-1", 3);
    run.apply_logged(&log, &Event::Start).unwrap();
    // Simulated crash: the controller never reaches a terminal event.
    let recovered = recover(&log, "task-1", "run-1", 3).unwrap();
    assert_eq!(recovered.state, RunState::Queued);
    assert_eq!(recovered.attempt, 2);
    let events = log.recover().unwrap().records;
    assert!(events.iter().any(|record| record.ends_with("|restart")));
    assert!(events.iter().any(|record| record.ends_with("|requeue")));
}

#[test]
fn task_run_retry_budget_exhausted_fails_after_restart() {
    let log = MemoryLog::default();
    let mut run = Run::new("task-1", "run-1", 1);
    run.apply_logged(&log, &Event::Start).unwrap();
    let recovered = recover(&log, "task-1", "run-1", 1).unwrap();
    assert_eq!(
        recovered.state,
        RunState::Failed {
            reason: "retry_exhausted".into()
        }
    );
}

#[test]
fn task_run_replay_of_completed_run_matches_live_state() {
    let log = MemoryLog::default();
    let mut run = Run::new("task-1", "run-1", 3);
    run.apply_logged(&log, &Event::Start).unwrap();
    run.apply_logged(
        &log,
        &Event::Fail {
            reason: "tool crashed".into(),
        },
    )
    .unwrap();
    let replayed = recover(&log, "task-1", "run-1", 3).unwrap();
    assert_eq!(replayed.state, run.state);
}

#[test]
fn task_run_submit_records_owner_before_any_state_event() {
    let log = MemoryLog::default();
    let run = submit(&log, "task-1", "run-1", 3, "agent-1").unwrap();
    assert_eq!(run.owner, "agent-1");
    assert_eq!(run.state, RunState::Queued);
    let records = log.recover().unwrap().records;
    assert_eq!(
        records,
        vec![
            "v1|legacy-project|task-1|run-1|1|legacy-session|event-1|1|run:run-1|owner:agent-1"
                .to_owned()
        ]
    );
    let replayed = replay(&log, "task-1", "run-1", 3).unwrap();
    assert_eq!(replayed.owner, "agent-1");
}

#[test]
fn task_run_submit_refuses_an_existing_run_id_and_bad_owners() {
    let log = MemoryLog::default();
    submit(&log, "task-1", "run-1", 3, "agent-1").unwrap();
    assert_eq!(
        submit(&log, "task-2", "run-1", 3, "agent-2"),
        Err(TransitionError::RunExists)
    );
    assert_eq!(
        submit(&log, "task-1", "run-2", 3, ""),
        Err(TransitionError::InvalidOwner)
    );
    assert_eq!(
        submit(&log, "task-1", "run-2", 3, "a|b"),
        Err(TransitionError::InvalidOwner)
    );
    // Refused submits write nothing.
    assert_eq!(log.recover().unwrap().records.len(), 1);
}

#[test]
fn task_run_replay_does_not_restart_a_running_run() {
    let log = MemoryLog::default();
    let mut run = submit(&log, "task-1", "run-1", 3, "agent-1").unwrap();
    run.apply_logged(&log, &Event::Start).unwrap();
    // A later CLI command reads the run: it stays Running and nothing is appended.
    let before = log.recover().unwrap().records.len();
    let replayed = replay(&log, "task-1", "run-1", 3).unwrap();
    assert_eq!(replayed.state, RunState::Running);
    assert_eq!(log.recover().unwrap().records.len(), before);
}

#[test]
fn task_run_list_runs_returns_each_pair_once_in_order() {
    let log = MemoryLog::default();
    submit(&log, "task-1", "run-1", 3, "agent-1").unwrap();
    let mut second = submit(&log, "task-2", "run-2", 3, "agent-2").unwrap();
    second.apply_logged(&log, &Event::Start).unwrap();
    assert_eq!(
        list_runs(&log).unwrap(),
        vec![
            ("task-1".to_owned(), "run-1".to_owned()),
            ("task-2".to_owned(), "run-2".to_owned()),
        ]
    );
}

/// Regresi BUG-RUN-003: id tugas atau run yang mengandung `|` atau baris baru ditolak sebelum
/// ditulis ke log, dan pemulihan tidak membaca catatan yang rusak sebagai run yang belum mulai.
#[test]
fn gap_bug_run_003() {
    let log = MemoryLog::default();
    for (task, run) in [("t|1", "r1"), ("t", "r|1"), ("t\n1", "r1"), ("t", "r\n1")] {
        let mut item = Run::new(task, run, 3);
        assert_eq!(
            item.apply_logged(&log, &Event::Start),
            Err(TransitionError::Log(RunLogError::InvalidPayload)),
            "task {task:?} run {run:?}"
        );
        assert_eq!(item.state, RunState::Queued);
        assert_eq!(
            recover(&log, task, run, 3),
            Err(TransitionError::Log(RunLogError::InvalidPayload)),
            "task {task:?} run {run:?}"
        );
    }
    assert!(log.recover().unwrap().records.is_empty());
}

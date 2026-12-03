use super::*;
use crate::runstore::MemoryLog;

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
            evidence: "sha256:abc".into(),
        },
    )
    .unwrap();
    assert_eq!(
        run.state,
        RunState::Succeeded {
            evidence: "sha256:abc".into()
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
    assert_eq!(records, vec!["task-1|run-1|1|owner:agent-1".to_owned()]);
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

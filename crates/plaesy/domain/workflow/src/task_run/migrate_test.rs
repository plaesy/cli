use super::{open_run_log, MigrationError};
use crate::runstore::{MemoryLog, Recovered, RunLogError, RunSink};
use crate::task_run::{replay, submit, Event, Run, RunState};

/// Writes runs the way a run log looked before owners were recorded: no owner records.
fn legacy_log() -> MemoryLog {
    let log = MemoryLog::default();
    let mut running = Run::new("task-1", "run-1", 3);
    running.apply_logged(&log, &Event::Start).unwrap();
    let mut failed = Run::new("task-2", "run-2", 3);
    failed.apply_logged(&log, &Event::Start).unwrap();
    failed
        .apply_logged(
            &log,
            &Event::Fail {
                reason: "tool crashed".into(),
            },
        )
        .unwrap();
    log
}

#[test]
fn migrate_old_log_gives_each_run_an_empty_owner_and_keeps_state() {
    let log = legacy_log();
    let before = replay(&log, "task-1", "run-1", 3).unwrap();
    assert_eq!(before.owner, "");

    assert_eq!(open_run_log(&log), Ok(2));

    let running = replay(&log, "task-1", "run-1", 3).unwrap();
    assert_eq!(running.owner, "");
    assert_eq!(running.state, RunState::Running);
    let failed = replay(&log, "task-2", "run-2", 3).unwrap();
    assert_eq!(failed.owner, "");
    assert_eq!(
        failed.state,
        RunState::Failed {
            reason: "tool crashed".into()
        }
    );
}

#[test]
fn migrate_is_idempotent_on_second_open() {
    let log = legacy_log();
    assert_eq!(open_run_log(&log), Ok(2));
    let records_after_first = log.recover().unwrap().records.len();
    assert_eq!(open_run_log(&log), Ok(0));
    assert_eq!(log.recover().unwrap().records.len(), records_after_first);
}

#[test]
fn migrate_leaves_runs_that_already_have_an_owner_alone() {
    let log = MemoryLog::default();
    submit(&log, "task-1", "run-1", 3, "boss").unwrap();
    let mut legacy = Run::new("task-2", "run-2", 3);
    legacy.apply_logged(&log, &Event::Start).unwrap();
    assert_eq!(open_run_log(&log), Ok(1));
    assert_eq!(replay(&log, "task-1", "run-1", 3).unwrap().owner, "boss");
    assert_eq!(replay(&log, "task-2", "run-2", 3).unwrap().owner, "");
}

/// A log whose storage ends in a torn record. Any append fails the test.
struct TornSink(MemoryLog);

impl RunSink for TornSink {
    fn append(&self, _payload: &str) -> Result<(), RunLogError> {
        Err(RunLogError::Io("append must not run on a torn log".into()))
    }

    fn recover(&self) -> Result<Recovered, RunLogError> {
        Ok(Recovered {
            records: self.0.recover()?.records,
            torn_tail: true,
        })
    }
}

#[test]
fn migrate_refuses_a_torn_log_without_writing() {
    let sink = TornSink(legacy_log());
    assert_eq!(open_run_log(&sink), Err(MigrationError::TornTail));
}

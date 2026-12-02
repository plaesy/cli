//! Opening a run log file written before owners were recorded (spec section 12.3).

use super::*;
use plaesy_domain_workflow::task_run::migrate::{open_run_log, MigrationError};
use plaesy_domain_workflow::task_run::{list_runs, replay, submit, Event, Run, RunState};
use std::io::Write;

/// Writes a log file the way the previous release did: runs with no owner records.
fn write_legacy_file(path: &std::path::Path) {
    let log = RunLog::open(path);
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
}

#[test]
fn run_owner_old_file_opens_migrated_and_keeps_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("runs.log");
    write_legacy_file(&path);
    let log = RunLog::open(&path);

    assert_eq!(open_run_log(&log), Ok(2));

    let running = replay(&log, "task-1", "run-1", 3).unwrap();
    assert_eq!(running.owner, "");
    assert_eq!(running.state, RunState::Running);
    let failed = replay(&log, "task-2", "run-2", 3).unwrap();
    assert_eq!(
        failed.state,
        RunState::Failed {
            reason: "tool crashed".into()
        }
    );
    // The migrated file reopens without further changes.
    let reopened = RunLog::open(&path);
    assert_eq!(open_run_log(&reopened), Ok(0));
    assert_eq!(list_runs(&reopened).unwrap().len(), 2);
}

#[test]
fn run_owner_torn_old_file_is_refused_and_left_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("runs.log");
    write_legacy_file(&path);
    let mut raw = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    raw.write_all(b"deadbeef half-written").unwrap();
    drop(raw);
    let before = std::fs::read(&path).unwrap();

    let log = RunLog::open(&path);
    assert_eq!(open_run_log(&log), Err(MigrationError::TornTail));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn run_owner_submitted_run_keeps_its_owner_after_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("runs.log");
    submit(&RunLog::open(&path), "task-1", "run-1", 3, "agent-1").unwrap();
    let log = RunLog::open(&path);
    assert_eq!(open_run_log(&log), Ok(0));
    assert_eq!(replay(&log, "task-1", "run-1", 3).unwrap().owner, "agent-1");
}

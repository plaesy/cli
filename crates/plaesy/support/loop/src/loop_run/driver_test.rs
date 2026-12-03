//! Unit tests for `tests` split out of `driver.rs`.
//! Kept as a separate file so they are easy to find; included via `#[path]`.

use std::sync::{Arc, Mutex};

use super::*;
use crate::loop_run::config::Threshold;
use crate::loop_run::learnings;
use crate::loop_run::measure::Measurement;

/// A writer that keeps its bytes so a test can read them afterwards.
#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn options(dir: &std::path::Path, step_clean: bool, config: Config) -> (Options, Capture) {
    let out = Capture::default();
    let opt = Options {
        state_path: dir.join("state.json"),
        report_dir: dir.join("reports"),
        config,
        step: Box::new(move |_, _, _| {
            Ok(StepResult {
                clean: step_clean,
                ..StepResult::default()
            })
        }),
        measure: Box::new(|name| Measurement {
            name: name.to_owned(),
            value: 95.0,
            known: true,
            note: "measured".into(),
        }),
        dirty: None,
        learnings_path: None,
        out: Box::new(out.clone()),
        now: Box::new(Utc::now),
    };
    (opt, out)
}

#[test]
fn clean_cycles_with_met_thresholds_complete_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let config = Config {
        clean_cycles_for_completion: 2,
        ..Config::default()
    };
    let (opt, _out) = options(dir.path(), true, config);
    let mut driver = Driver::new(opt).unwrap();
    driver.run().unwrap();
    assert_eq!(driver.status(), "complete");
    assert!(dir
        .path()
        .join("reports")
        .join(COMPLETION_REPORT_FILE)
        .exists());
}

#[test]
fn consecutive_failures_pause_the_run_with_a_stop_report() {
    let dir = tempfile::tempdir().unwrap();
    let (opt, _out) = options(dir.path(), false, Config::default());
    let mut driver = Driver::new(opt).unwrap();
    driver.run().unwrap();
    assert_eq!(driver.status(), "paused");
    assert!(dir.path().join("reports").join(STOP_REPORT_FILE).exists());
}

#[test]
fn a_completed_run_is_an_exit_success_and_a_paused_run_is_not() {
    assert!(exit_error("complete").is_ok());
    assert!(exit_error("paused")
        .unwrap_err()
        .contains("did not complete"));
}

fn driver_with(dir: &std::path::Path, config: Config, step: Step) -> Driver {
    let (mut opt, _out) = options(dir, true, config);
    opt.step = step;
    Driver::new(opt).unwrap()
}

fn stop_report(dir: &std::path::Path) -> String {
    std::fs::read_to_string(dir.join("reports").join(STOP_REPORT_FILE)).unwrap()
}

#[test]
fn iteration_cap_stops_before_the_next_step_and_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let config = Config {
        clean_cycles_for_completion: 0,
        max_run_iterations: 2,
        ..Config::default()
    };
    let (opt, _out) = options(dir.path(), true, config);
    let mut driver = Driver::new(opt).unwrap();
    driver.run().unwrap();
    assert_eq!(driver.status(), "paused");
    assert_eq!(driver.st.current_iteration, 2);
    let report = stop_report(dir.path());
    assert!(
        report.contains("cap reached: max_run_iterations = 2"),
        "{report}"
    );
    assert!(
        report.contains("Iterations: 2 of max_run_iterations = 2"),
        "{report}"
    );
}

#[test]
fn token_cap_stops_once_reported_usage_reaches_it() {
    let dir = tempfile::tempdir().unwrap();
    let step: Step = Box::new(|_, _, _| {
        Ok(StepResult {
            clean: true,
            tokens: Some(60),
            ..StepResult::default()
        })
    });
    let config = Config {
        clean_cycles_for_completion: 0,
        max_tokens: 100,
        ..Config::default()
    };
    let mut driver = driver_with(dir.path(), config, step);
    driver.run().unwrap();
    assert_eq!(driver.status(), "paused");
    assert_eq!(driver.st.tokens_used, 120);
    assert_eq!(
        driver.st.current_iteration, 2,
        "the cap is checked before step three"
    );
    let report = stop_report(dir.path());
    assert!(
        report.contains("max_tokens = 100 (120 tokens used)"),
        "{report}"
    );
}

#[test]
fn unreported_token_usage_never_trips_the_token_cap_and_is_disclosed() {
    let dir = tempfile::tempdir().unwrap();
    let step: Step = Box::new(|_, _, _| {
        Ok(StepResult {
            clean: true,
            tokens: None,
            ..StepResult::default()
        })
    });
    let config = Config {
        clean_cycles_for_completion: 0,
        max_run_iterations: 3,
        max_tokens: 100,
        ..Config::default()
    };
    let mut driver = driver_with(dir.path(), config, step);
    driver.run().unwrap();
    assert_eq!(driver.st.current_iteration, 3);
    let report = stop_report(dir.path());
    assert!(
        report.contains("cap reached: max_run_iterations = 3"),
        "{report}"
    );
    assert!(
        report.contains("UNKNOWN (no step reported a count); max_tokens = 100"),
        "{report}"
    );
}

#[test]
fn wall_clock_cap_stops_before_any_step_when_the_budget_has_elapsed() {
    let dir = tempfile::tempdir().unwrap();
    // The first clock reading stamps `started_at`; every later reading is 241 minutes on.
    let start = Utc::now();
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let config = Config {
        clean_cycles_for_completion: 0,
        ..Config::default()
    };
    let (mut opt, _out) = options(dir.path(), true, config);
    opt.now = Box::new(move || {
        if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            start
        } else {
            start + chrono::Duration::seconds(241 * 60)
        }
    });
    let mut driver = Driver::new(opt).unwrap();
    driver.run().unwrap();
    assert_eq!(driver.status(), "paused");
    assert_eq!(driver.st.current_iteration, 0);
    let report = stop_report(dir.path());
    assert!(report.contains("max_wall_minutes = 240"), "{report}");
}

#[test]
fn each_step_receives_the_remaining_wall_clock_budget() {
    let dir = tempfile::tempdir().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let step: Step = Box::new(move |_, remaining, _| {
        sink.lock().unwrap().push(remaining);
        Ok(StepResult {
            clean: true,
            ..StepResult::default()
        })
    });
    let config = Config {
        clean_cycles_for_completion: 0,
        max_run_iterations: 1,
        max_wall_minutes: 240,
        ..Config::default()
    };
    driver_with(dir.path(), config, step).run().unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    let remaining = seen[0].expect("a configured wall-clock cap is passed to the step");
    assert!(remaining <= std::time::Duration::from_secs(240 * 60));
    assert!(remaining > std::time::Duration::from_secs(239 * 60));
}

#[test]
fn no_wall_clock_remaining_is_passed_when_the_cap_is_off() {
    let dir = tempfile::tempdir().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let step: Step = Box::new(move |_, remaining, _| {
        sink.lock().unwrap().push(remaining);
        Ok(StepResult {
            clean: true,
            ..StepResult::default()
        })
    });
    let config = Config {
        clean_cycles_for_completion: 0,
        max_run_iterations: 1,
        max_wall_minutes: 0,
        ..Config::default()
    };
    driver_with(dir.path(), config, step).run().unwrap();
    assert_eq!(seen.lock().unwrap().as_slice(), &[None]);
}

#[test]
fn a_run_that_started_a_step_records_its_failures_and_the_next_run_gets_them_as_context() {
    let dir = tempfile::tempdir().unwrap();
    let learnings = dir.path().join("learnings.md");
    let config = Config {
        clean_cycles_for_completion: 0,
        max_run_iterations: 2,
        thresholds: vec![Threshold {
            name: "coverage".into(),
            min: 80.0,
            mandatory: true,
        }],
        ..Config::default()
    };
    // First run: every step fails, so the run pauses at the iteration cap.
    let failing: Step = Box::new(|_, _, _| Err("connection refused by model endpoint".into()));
    let (mut opt, _out) = options(dir.path(), true, config.clone());
    opt.step = failing;
    opt.learnings_path = Some(learnings.clone());
    Driver::new(opt).unwrap().run().unwrap();

    let records = learnings::read(&learnings).unwrap();
    assert_eq!(
        records.len(),
        1,
        "one record for the one run that started steps"
    );
    assert_eq!(records[0].outcome, "paused");
    assert_eq!(records[0].attempts, 2);
    assert_eq!(records[0].clean_steps, 0);
    assert_eq!(
        records[0].failures,
        vec!["connection refused by model endpoint".to_owned()]
    );

    // Second run (state reset): the step must receive the first run's record as context.
    std::fs::remove_file(dir.path().join("state.json")).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let step: Step = Box::new(move |_, _, context| {
        sink.lock().unwrap().push(context.to_owned());
        Ok(StepResult {
            clean: true,
            ..StepResult::default()
        })
    });
    let (mut opt, _out) = options(dir.path(), true, config);
    opt.step = step;
    opt.learnings_path = Some(learnings.clone());
    Driver::new(opt).unwrap().run().unwrap();

    let contexts = seen.lock().unwrap();
    assert!(!contexts.is_empty());
    assert!(
        contexts[0].contains("connection refused by model endpoint"),
        "{}",
        contexts[0]
    );
    assert_eq!(learnings::read(&learnings).unwrap().len(), 2);
}

#[test]
fn a_run_that_never_started_a_step_writes_no_learnings_record() {
    let dir = tempfile::tempdir().unwrap();
    let learnings = dir.path().join("learnings.md");
    let start = Utc::now();
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let config = Config {
        clean_cycles_for_completion: 0,
        ..Config::default()
    };
    let (mut opt, _out) = options(dir.path(), true, config);
    opt.learnings_path = Some(learnings.clone());
    opt.now = Box::new(move || {
        if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            start
        } else {
            start + chrono::Duration::seconds(241 * 60)
        }
    });
    let mut driver = Driver::new(opt).unwrap();
    driver.run().unwrap();
    assert_eq!(driver.status(), "paused");
    assert!(!learnings.exists(), "no step ran, so nothing is recorded");
}

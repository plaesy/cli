use super::*;
use crate::runstore::MemoryLog;

fn stage(id: &str, idempotent: bool) -> StageSpec {
    StageSpec {
        id: id.to_owned(),
        idempotent,
    }
}

fn evidence(stage: &str, exit: Option<i32>, stdout: &str) -> Evidence {
    Evidence::new(
        stage,
        vec!["tool".into(), "arg".into()],
        vec!["PATH".into()],
        exit,
        "f".repeat(64),
        stdout,
    )
}

fn criterion(id: &str, stage: &str, field: Field, expected: &str) -> Criterion {
    Criterion {
        id: id.into(),
        stage: stage.into(),
        field,
        expected: expected.into(),
    }
}

/// Test double. `side_effects` records every stage whose command ran, which is what a real
/// command would have changed. `crash` lists stages that fail after their side effect.
#[derive(Default)]
struct Fake {
    refuse: Vec<String>,
    crash: Vec<String>,
    exit_one: Vec<String>,
    side_effects: Vec<String>,
}

impl StageRunner for Fake {
    fn admit(&mut self, stage: &StageSpec) -> Result<(), String> {
        if self.refuse.contains(&stage.id) {
            return Err("program_not_approved".into());
        }
        Ok(())
    }

    fn run(&mut self, stage: &StageSpec) -> Result<Evidence, String> {
        self.side_effects.push(stage.id.clone());
        if self.crash.contains(&stage.id) {
            return Err("process killed".into());
        }
        let exit = if self.exit_one.contains(&stage.id) {
            Some(1)
        } else {
            Some(0)
        };
        Ok(evidence(&stage.id, exit, "rev-123\nmore output"))
    }
}

fn three_stages(second_idempotent: bool) -> Vec<StageSpec> {
    vec![
        stage("investigate", true),
        stage("build", second_idempotent),
        stage("compare", true),
    ]
}

#[test]
fn investigate_compare_without_criteria_is_unknown() {
    assert_eq!(compare(&[], &BTreeMap::new()), Verdict::Unknown);
}

#[test]
fn investigate_compare_all_matching_is_pass() {
    let mut found = BTreeMap::new();
    found.insert("build".to_owned(), evidence("build", Some(0), "rev-123"));
    let criteria = [
        criterion("C1", "build", Field::Exit, "0"),
        criterion("C2", "build", Field::OutputHead, "rev-123"),
    ];
    assert_eq!(compare(&criteria, &found), Verdict::Pass);
}

#[test]
fn investigate_compare_missing_evidence_is_unknown_never_pass() {
    let criteria = [criterion("C1", "build", Field::Exit, "0")];
    assert_eq!(compare(&criteria, &BTreeMap::new()), Verdict::Unknown);
}

#[test]
fn investigate_compare_mismatch_beats_missing_evidence() {
    let mut found = BTreeMap::new();
    found.insert("build".to_owned(), evidence("build", Some(2), "x"));
    let criteria = [
        criterion("C1", "build", Field::Exit, "0"),
        criterion("C2", "compare", Field::Exit, "0"),
    ];
    assert_eq!(compare(&criteria, &found), Verdict::Fail);
}

#[test]
fn investigate_compare_output_text_cannot_claim_a_pass() {
    // The output says PASS and the verdict line is there, but the exit code is 1.
    let mut found = BTreeMap::new();
    found.insert(
        "build".to_owned(),
        evidence("build", Some(1), "PASS\nverdict: pass"),
    );
    let criteria = [criterion("C1", "build", Field::Exit, "0")];
    assert_eq!(compare(&criteria, &found), Verdict::Fail);
}

#[test]
fn investigate_exit_criterion_without_exit_code_never_matches() {
    let mut found = BTreeMap::new();
    found.insert("build".to_owned(), evidence("build", None, "x"));
    let criteria = [criterion("C1", "build", Field::Exit, "0")];
    assert_eq!(compare(&criteria, &found), Verdict::Fail);
}

#[test]
fn investigate_output_head_keeps_first_line_without_controls_and_is_capped() {
    assert_eq!(output_head("first\nsecond"), "first");
    assert_eq!(output_head("a\u{1b}[31mred\r\nnext"), "a[31mred");
    assert_eq!(output_head(""), "");
    let long = "x".repeat(OUTPUT_HEAD_CHARS + 50);
    assert_eq!(output_head(&long).chars().count(), OUTPUT_HEAD_CHARS);
}

#[test]
fn investigate_evidence_survives_log_round_trip() {
    let original = evidence("build", Some(7), "rev");
    let text = original.to_json();
    assert_eq!(Evidence::from_json(&text), Some(original));
    assert_eq!(Evidence::from_json("{not json"), None);
}

#[test]
fn investigate_evidence_round_trip_keeps_missing_exit_code() {
    let original = evidence("build", None, "rev");
    assert_eq!(Evidence::from_json(&original.to_json()), Some(original));
}

#[test]
fn investigate_validate_rejects_bad_stage_lists() {
    assert!(validate_stages(&[]).is_err());
    assert!(validate_stages(&[stage("a", true), stage("a", true)]).is_err());
    assert!(validate_stages(&[stage("", true)]).is_err());
    assert!(validate_stages(&[stage("a|b", true)]).is_err());
    assert!(validate_stages(&[stage("a\nb", true)]).is_err());
    assert!(validate_stages(&three_stages(true)).is_ok());
}

#[test]
fn investigate_execute_runs_each_stage_once_then_resumes_without_repeating() {
    let log = MemoryLog::default();
    let stages = three_stages(true);
    let mut first = Fake::default();
    let report = execute(&log, "run-1", &stages, &mut first).unwrap();
    assert_eq!(report.stop, Stop::Completed);
    assert_eq!(first.side_effects, ["investigate", "build", "compare"]);
    assert_eq!(report.evidence.len(), 3);

    let mut second = Fake::default();
    let again = execute(&log, "run-1", &stages, &mut second).unwrap();
    assert_eq!(again.stop, Stop::Completed);
    assert!(
        second.side_effects.is_empty(),
        "a done stage must not run again"
    );
    assert_eq!(again.evidence, report.evidence);
}

#[test]
fn investigate_crash_mid_stage_does_not_duplicate_non_idempotent_side_effect() {
    let log = MemoryLog::default();
    let stages = three_stages(false);
    // First process: `build` changes state, then dies before its done record is written.
    let mut dying = Fake {
        crash: vec!["build".into()],
        ..Fake::default()
    };
    let crashed = execute(&log, "run-2", &stages, &mut dying);
    assert!(matches!(crashed, Err(ExecuteError::StageFailed { .. })));
    let mut effects = dying.side_effects;

    // Restarted process: the start record exists, the stage is not idempotent, so it is
    // not run again and the run stops as interrupted.
    let mut restarted = Fake::default();
    let report = execute(&log, "run-2", &stages, &mut restarted).unwrap();
    assert_eq!(
        report.stop,
        Stop::Interrupted {
            stage: "build".into()
        }
    );
    effects.append(&mut restarted.side_effects);
    assert_eq!(effects, ["investigate", "build"], "build ran exactly once");
    assert!(
        !report.evidence.contains_key("build") && !report.evidence.contains_key("compare"),
        "no evidence for an interrupted stage or the stages after it"
    );
}

#[test]
fn investigate_crash_mid_idempotent_stage_runs_it_again_after_restart() {
    let log = MemoryLog::default();
    let stages = three_stages(true);
    let mut dying = Fake {
        crash: vec!["build".into()],
        ..Fake::default()
    };
    assert!(execute(&log, "run-3", &stages, &mut dying).is_err());
    let mut restarted = Fake::default();
    let report = execute(&log, "run-3", &stages, &mut restarted).unwrap();
    assert_eq!(report.stop, Stop::Completed);
    assert_eq!(restarted.side_effects, ["build", "compare"]);
}

#[test]
fn investigate_refused_stage_runs_nothing_and_writes_no_record() {
    let log = MemoryLog::default();
    let stages = three_stages(true);
    let mut runner = Fake {
        refuse: vec!["build".into()],
        ..Fake::default()
    };
    let report = execute(&log, "run-4", &stages, &mut runner).unwrap();
    assert_eq!(
        report.stop,
        Stop::Refused {
            stage: "build".into(),
            reason: "program_not_approved".into()
        }
    );
    assert_eq!(runner.side_effects, ["investigate"]);
    let states = stage_states(&log, "run-4").unwrap();
    assert!(
        !states.contains_key("build"),
        "a refused stage leaves no record"
    );
}

#[test]
fn investigate_non_zero_exit_stops_the_run_and_is_recorded_as_evidence() {
    let log = MemoryLog::default();
    let stages = three_stages(true);
    let mut runner = Fake {
        exit_one: vec!["build".into()],
        ..Fake::default()
    };
    let report = execute(&log, "run-5", &stages, &mut runner).unwrap();
    assert_eq!(
        report.stop,
        Stop::Failed {
            stage: "build".into()
        }
    );
    assert_eq!(runner.side_effects, ["investigate", "build"]);
    assert_eq!(report.evidence["build"].exit_code, Some(1));
}

#[test]
fn investigate_runs_are_isolated_by_run_id() {
    let log = MemoryLog::default();
    let stages = three_stages(true);
    let mut runner = Fake::default();
    execute(&log, "run-a", &stages, &mut runner).unwrap();
    let mut other = Fake::default();
    execute(&log, "run-b", &stages, &mut other).unwrap();
    assert_eq!(
        other.side_effects.len(),
        3,
        "run-b must not see run-a's records"
    );
}

#[test]
fn investigate_execute_rejects_run_id_with_separator() {
    let log = MemoryLog::default();
    let mut runner = Fake::default();
    let error = execute(&log, "bad|id", &three_stages(true), &mut runner).unwrap_err();
    assert!(matches!(error, ExecuteError::InvalidStages(_)));
    assert!(runner.side_effects.is_empty());
}

#[test]
fn investigate_next_step_matrix() {
    let done = StageState::Done(evidence("s", Some(0), "x"));
    assert_eq!(next_step(&stage("s", true), &done), Next::Skip);
    assert_eq!(next_step(&stage("s", false), &done), Next::Skip);
    assert_eq!(
        next_step(&stage("s", true), &StageState::NotStarted),
        Next::Run
    );
    assert_eq!(
        next_step(&stage("s", true), &StageState::Started),
        Next::Run
    );
    assert_eq!(
        next_step(&stage("s", false), &StageState::Started),
        Next::Interrupted
    );
}

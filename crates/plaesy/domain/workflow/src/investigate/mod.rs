//! Investigate, build, and compare workflow (spec R12, R13).
//!
//! A workflow is an ordered list of stages. Each stage runs one bounded command and leaves an
//! [`Evidence`] record that binds the command, its environment keys, its exit code, the hash
//! of its output, and the first line of its output. Stage progress is written to the run log
//! before and after the command runs, so a restart can tell what already happened:
//!
//! - a stage recorded as done is never run again;
//! - a stage recorded as started but not done runs again only when it is declared
//!   idempotent. Otherwise the run stops as [`Stop::Interrupted`], so a side effect that may
//!   already have happened is not doubled;
//! - a stage the runner refuses (for example, its program is not approved) writes no record.
//!
//! The compare step turns evidence into a tri-state [`Verdict`]. A criterion whose stage has
//! no evidence is `Unknown`, never `Pass`. Criteria read structured fields only, so text in a
//! stage's output cannot claim a pass.
//!
//! This module performs no I/O. The runner that executes commands lives in the CLI.

use crate::runstore::{RunLogError, RunSink};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Longest output head kept in evidence, in characters.
pub const OUTPUT_HEAD_CHARS: usize = 200;

/// A stage in the workflow order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageSpec {
    /// Stable stage id, unique within the workflow.
    pub id: String,
    /// True when running the stage again after an interruption cannot duplicate a side effect.
    pub idempotent: bool,
}

/// What one finished stage observed. Only structured fields are compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    /// Stage id that produced the evidence.
    pub stage: String,
    /// Program and arguments, as run.
    pub argv: Vec<String>,
    /// Names of the environment variables passed to the command. Values are not stored.
    pub env_keys: Vec<String>,
    /// Exit code of the direct child, when it has one.
    pub exit_code: Option<i32>,
    /// Hex SHA-256 of the complete captured stdout.
    pub output_sha256: String,
    /// First line of stdout, control characters removed, at most [`OUTPUT_HEAD_CHARS`].
    pub output_head: String,
}

impl Evidence {
    /// Builds evidence for a finished stage. `output_head` is cut to the first line of
    /// `stdout_text`, without control characters, and to [`OUTPUT_HEAD_CHARS`] characters.
    #[must_use]
    pub fn new(
        stage: &str,
        argv: Vec<String>,
        env_keys: Vec<String>,
        exit_code: Option<i32>,
        output_sha256: String,
        stdout_text: &str,
    ) -> Self {
        Self {
            stage: stage.to_owned(),
            argv,
            env_keys,
            exit_code,
            output_sha256,
            output_head: output_head(stdout_text),
        }
    }

    fn to_json(&self) -> String {
        json!({
            "stage": self.stage,
            "argv": self.argv,
            "env_keys": self.env_keys,
            "exit_code": self.exit_code,
            "output_sha256": self.output_sha256,
            "output_head": self.output_head,
        })
        .to_string()
    }

    fn from_json(text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        let strings = |key: &str| -> Option<Vec<String>> {
            value
                .get(key)?
                .as_array()?
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect()
        };
        Some(Self {
            stage: value.get("stage")?.as_str()?.to_owned(),
            argv: strings("argv")?,
            env_keys: strings("env_keys")?,
            exit_code: match value.get("exit_code")? {
                Value::Null => None,
                code => Some(i32::try_from(code.as_i64()?).ok()?),
            },
            output_sha256: value.get("output_sha256")?.as_str()?.to_owned(),
            output_head: value.get("output_head")?.as_str()?.to_owned(),
        })
    }
}

/// First line of `text`, without control characters, cut to [`OUTPUT_HEAD_CHARS`].
#[must_use]
pub fn output_head(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(OUTPUT_HEAD_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Structured field of evidence that a criterion compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Exit code, as decimal text. A stage without an exit code never matches.
    Exit,
    /// Hex SHA-256 of the complete stdout.
    OutputSha256,
    /// First line of stdout (for example, a revision the command printed).
    OutputHead,
}

impl Field {
    /// Parses the spec name of a field: `exit`, `output_sha256`, or `output_head`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "exit" => Some(Self::Exit),
            "output_sha256" => Some(Self::OutputSha256),
            "output_head" => Some(Self::OutputHead),
            _ => None,
        }
    }
}

/// One expected value that a stage's evidence must match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Criterion {
    /// Stable criterion id, for the report.
    pub id: String,
    /// Stage whose evidence is compared.
    pub stage: String,
    /// Field of that evidence.
    pub field: Field,
    /// Expected value, compared as text.
    pub expected: String,
}

/// Result of comparing criteria with evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Every criterion has evidence and matches.
    Pass,
    /// At least one criterion has evidence that does not match.
    Fail,
    /// No criterion fails, and at least one has no evidence (or there are no criteria).
    Unknown,
}

impl Verdict {
    /// Stable text for reports: `pass`, `fail`, or `unknown`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Unknown => "unknown",
        }
    }
}

/// Result of one criterion, for the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CriterionResult {
    /// The stage's evidence matches.
    Pass,
    /// The stage's evidence does not match.
    Fail,
    /// The stage has no evidence.
    Unknown,
}

/// Compares every criterion with the evidence for its stage.
///
/// With no criteria the verdict is `Unknown`: nothing has been claimed, so nothing passes.
#[must_use]
pub fn compare(criteria: &[Criterion], evidence: &BTreeMap<String, Evidence>) -> Verdict {
    let results = criterion_results(criteria, evidence);
    if results.is_empty() {
        return Verdict::Unknown;
    }
    if results.iter().any(|(_, r)| *r == CriterionResult::Fail) {
        return Verdict::Fail;
    }
    if results.iter().any(|(_, r)| *r == CriterionResult::Unknown) {
        return Verdict::Unknown;
    }
    Verdict::Pass
}

/// Result of each criterion, in spec order.
#[must_use]
pub fn criterion_results<'a>(
    criteria: &'a [Criterion],
    evidence: &BTreeMap<String, Evidence>,
) -> Vec<(&'a str, CriterionResult)> {
    criteria
        .iter()
        .map(|criterion| {
            let result = match evidence.get(&criterion.stage) {
                None => CriterionResult::Unknown,
                Some(found) => {
                    if field_value(found, criterion.field).as_deref()
                        == Some(criterion.expected.as_str())
                    {
                        CriterionResult::Pass
                    } else {
                        CriterionResult::Fail
                    }
                }
            };
            (criterion.id.as_str(), result)
        })
        .collect()
}

fn field_value(evidence: &Evidence, field: Field) -> Option<String> {
    match field {
        Field::Exit => evidence.exit_code.map(|code| code.to_string()),
        Field::OutputSha256 => Some(evidence.output_sha256.clone()),
        Field::OutputHead => Some(evidence.output_head.clone()),
    }
}

/// Checks the stage list before anything runs: ids must be non-empty, unique, and free of
/// the run log separator and newlines.
///
/// # Errors
///
/// Returns a message naming the first invalid stage id.
pub fn validate_stages(stages: &[StageSpec]) -> Result<(), String> {
    if stages.is_empty() {
        return Err("workflow has no stages".to_owned());
    }
    let mut seen = std::collections::BTreeSet::new();
    for stage in stages {
        if !valid_id(&stage.id) {
            return Err(format!("invalid stage id: {:?}", stage.id));
        }
        if !seen.insert(stage.id.as_str()) {
            return Err(format!("duplicate stage id: {}", stage.id));
        }
    }
    Ok(())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && !id.contains(['|', '\n', '\r'])
}

/// Progress of one stage, read back from the run log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageState {
    /// No record for this stage in the run.
    NotStarted,
    /// A start record exists, but no done record.
    Started,
    /// The stage finished, and this is its evidence.
    Done(Evidence),
}

/// Reads the state of every stage recorded for `run`. A done record replaces a start record.
///
/// # Errors
///
/// Returns the log error when the log cannot be read.
pub fn stage_states(
    log: &impl RunSink,
    run: &str,
) -> Result<BTreeMap<String, StageState>, RunLogError> {
    let mut states = BTreeMap::new();
    for record in log.recover()?.records {
        let mut parts = record.splitn(5, '|');
        let (Some("stage"), Some(verb), Some(record_run), Some(stage)) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            continue;
        };
        if record_run != run {
            continue;
        }
        match verb {
            "started" => {
                states
                    .entry(stage.to_owned())
                    .or_insert(StageState::Started);
            }
            "done" => {
                if let Some(evidence) = parts.next().and_then(Evidence::from_json) {
                    states.insert(stage.to_owned(), StageState::Done(evidence));
                }
            }
            _ => {}
        }
    }
    Ok(states)
}

/// What the executor does with a stage, given its recorded state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Run the stage now.
    Run,
    /// The stage is done. Use its recorded evidence.
    Skip,
    /// The stage started before a restart and cannot be repeated safely. Stop the run.
    Interrupted,
}

/// Decides what to do with `stage` in state `state`.
#[must_use]
pub fn next_step(stage: &StageSpec, state: &StageState) -> Next {
    match state {
        StageState::Done(_) => Next::Skip,
        StageState::NotStarted => Next::Run,
        StageState::Started if stage.idempotent => Next::Run,
        StageState::Started => Next::Interrupted,
    }
}

/// Runs stages for the executor. The executor owns the ordering and the log records.
pub trait StageRunner {
    /// Checks whether the stage may run at all. Makes no side effect. An `Err` is the refusal
    /// reason, and the stage writes no record.
    ///
    /// # Errors
    ///
    /// Returns the refusal reason as text.
    fn admit(&mut self, stage: &StageSpec) -> Result<(), String>;

    /// Runs the stage once and returns its evidence. An `Err` means the stage did not finish.
    /// The executor then writes no done record, which is why a non-idempotent stage that
    /// failed here is not repeated after a restart.
    ///
    /// # Errors
    ///
    /// Returns the failure as text.
    fn run(&mut self, stage: &StageSpec) -> Result<Evidence, String>;
}

/// Why the executor stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// Every stage is done.
    Completed,
    /// A stage was refused before it ran.
    Refused { stage: String, reason: String },
    /// A stage ran and exited with a non-zero code or no code.
    Failed { stage: String },
    /// A non-idempotent stage was started before a restart and is not repeated.
    Interrupted { stage: String },
}

/// Result of one [`execute`] call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Why the run stopped.
    pub stop: Stop,
    /// Evidence of every stage that is done, as recorded in the run log.
    pub evidence: BTreeMap<String, Evidence>,
}

/// Errors from [`execute`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecuteError {
    /// The stage list is invalid.
    InvalidStages(String),
    /// The run log could not be read or written.
    Log(RunLogError),
    /// A stage did not finish. Its start record stays, and no done record is written.
    StageFailed { stage: String, reason: String },
}

impl From<RunLogError> for ExecuteError {
    fn from(error: RunLogError) -> Self {
        Self::Log(error)
    }
}

impl std::fmt::Display for ExecuteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidStages(message) => write!(f, "invalid workflow: {message}"),
            Self::Log(error) => write!(f, "{error}"),
            Self::StageFailed { stage, reason } => {
                write!(f, "stage {stage} did not finish: {reason}")
            }
        }
    }
}

impl std::error::Error for ExecuteError {}

/// Runs the stages in order, resuming from the run log.
///
/// Stages already done are skipped. A stage that was started and not finished is run again
/// only when it is idempotent. The run stops at the first refused, failed, or interrupted
/// stage.
///
/// # Errors
///
/// Returns [`ExecuteError`] for an invalid stage list, a log failure, or a stage that did not
/// finish. A stage that finished with a non-zero exit is a [`Stop::Failed`], not an error.
pub fn execute(
    log: &impl RunSink,
    run: &str,
    stages: &[StageSpec],
    runner: &mut dyn StageRunner,
) -> Result<Report, ExecuteError> {
    validate_stages(stages).map_err(ExecuteError::InvalidStages)?;
    if !valid_id(run) {
        return Err(ExecuteError::InvalidStages(format!("invalid run id: {run:?}")));
    }
    let mut states = stage_states(log, run)?;
    let mut stop = Stop::Completed;
    for stage in stages {
        let state = states
            .get(&stage.id)
            .cloned()
            .unwrap_or(StageState::NotStarted);
        match next_step(stage, &state) {
            Next::Skip => continue,
            Next::Interrupted => {
                stop = Stop::Interrupted {
                    stage: stage.id.clone(),
                };
                break;
            }
            Next::Run => {}
        }
        if let Err(reason) = runner.admit(stage) {
            stop = Stop::Refused {
                stage: stage.id.clone(),
                reason,
            };
            break;
        }
        log.append(&format!("stage|started|{run}|{}", stage.id))?;
        let evidence = runner
            .run(stage)
            .map_err(|reason| ExecuteError::StageFailed {
                stage: stage.id.clone(),
                reason,
            })?;
        log.append(&format!(
            "stage|done|{run}|{}|{}",
            stage.id,
            evidence.to_json()
        ))?;
        let exited_ok = evidence.exit_code == Some(0);
        states.insert(stage.id.clone(), StageState::Done(evidence));
        if !exited_ok {
            stop = Stop::Failed {
                stage: stage.id.clone(),
            };
            break;
        }
    }
    let evidence = stage_states(log, run)?
        .into_iter()
        .filter_map(|(id, state)| match state {
            StageState::Done(evidence) => Some((id, evidence)),
            _ => None,
        })
        .collect();
    Ok(Report { stop, evidence })
}

#[cfg(test)]
#[path = "investigate_test.rs"]
mod investigate_test;

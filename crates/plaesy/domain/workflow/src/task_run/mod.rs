//! Run lifecycle state machine with restart recovery (spec VS-01, VS-02, VS-09).
//!
//! Every transition is written to the run log before it is applied, so a restart
//! can rebuild the same state from the log alone.

use crate::runstore::{RunLogError, RunSink};

pub mod status;

/// Lifecycle state of one attempt of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunState {
    Queued,
    Running,
    Succeeded { evidence: String },
    Failed { reason: String },
    TimedOut,
    Cancelled,
    Interrupted,
}

impl RunState {
    /// True when no further transition is allowed.
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Succeeded { .. } | Self::Failed { .. } | Self::TimedOut | Self::Cancelled
        )
    }
}

/// An event that drives a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Start,
    Complete {
        evidence: String,
    },
    Fail {
        reason: String,
    },
    Timeout,
    Cancel,
    /// The controller restarted while the run was running.
    Restart,
    /// A new attempt is queued after an interruption.
    Requeue,
    /// Records the principal that submitted the run. Changes no state. An empty principal
    /// marks a run from before owners were recorded (spec section 12.3).
    Owner {
        principal: String,
    },
    /// Records when the run was touched, in unix seconds. Changes no state. An empty run log
    /// from before timestamps has none.
    At {
        unix: u64,
    },
}

impl Event {
    fn encode(&self) -> String {
        match self {
            Self::Start => "start".to_owned(),
            Self::Complete { evidence } => format!("complete:{evidence}"),
            Self::Fail { reason } => format!("fail:{reason}"),
            Self::Timeout => "timeout".to_owned(),
            Self::Cancel => "cancel".to_owned(),
            Self::Restart => "restart".to_owned(),
            Self::Requeue => "requeue".to_owned(),
            Self::Owner { principal } => format!("owner:{principal}"),
            Self::At { unix } => format!("at:{unix}"),
        }
    }

    fn decode(text: &str) -> Option<Self> {
        Some(match text {
            "start" => Self::Start,
            "timeout" => Self::Timeout,
            "cancel" => Self::Cancel,
            "restart" => Self::Restart,
            "requeue" => Self::Requeue,
            other => {
                if let Some(principal) = other.strip_prefix("owner:") {
                    Self::Owner {
                        principal: principal.to_owned(),
                    }
                } else if let Some(unix) = other.strip_prefix("at:") {
                    Self::At {
                        unix: unix.parse().ok()?,
                    }
                } else if let Some(evidence) = other.strip_prefix("complete:") {
                    Self::Complete {
                        evidence: evidence.to_owned(),
                    }
                } else {
                    Self::Fail {
                        reason: other.strip_prefix("fail:")?.to_owned(),
                    }
                }
            }
        })
    }
}

/// Why a transition was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransitionError {
    /// The event is not allowed in the current state.
    Invalid { state: String, event: String },
    /// A success must carry evidence.
    EmptyEvidence,
    /// A failure must carry a reason.
    EmptyReason,
    /// The run log could not be written or read.
    Log(RunLogError),
    /// The owner is empty, or contains `|` or a newline.
    InvalidOwner,
    /// A run with this task and run id already has records.
    RunExists,
}

impl std::fmt::Display for TransitionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid { state, event } => {
                write!(f, "event {event} is not allowed in state {state}")
            }
            Self::EmptyEvidence => write!(f, "a success must carry evidence"),
            Self::EmptyReason => write!(f, "a failure must carry a reason"),
            Self::Log(error) => write!(f, "{error}"),
            Self::InvalidOwner => {
                write!(f, "owner must be non-empty and contain no `|` or newline")
            }
            Self::RunExists => write!(f, "a run with this id already exists"),
        }
    }
}

impl std::error::Error for TransitionError {}

impl From<RunLogError> for TransitionError {
    fn from(error: RunLogError) -> Self {
        Self::Log(error)
    }
}

/// Pure transition function. Returns the next state or the refusal.
///
/// # Errors
///
/// Returns a [`TransitionError`] when the event is not allowed or its payload is empty.
pub fn transition(state: &RunState, event: &Event) -> Result<RunState, TransitionError> {
    let invalid = || TransitionError::Invalid {
        state: format!("{state:?}"),
        event: event.encode(),
    };
    match (state, event) {
        (RunState::Queued, Event::Start) => Ok(RunState::Running),
        (RunState::Running, Event::Complete { evidence }) => {
            if evidence.trim().is_empty() {
                Err(TransitionError::EmptyEvidence)
            } else {
                Ok(RunState::Succeeded {
                    evidence: evidence.clone(),
                })
            }
        }
        (RunState::Running, Event::Fail { reason }) => {
            if reason.trim().is_empty() {
                Err(TransitionError::EmptyReason)
            } else {
                Ok(RunState::Failed {
                    reason: reason.clone(),
                })
            }
        }
        (RunState::Running, Event::Timeout) => Ok(RunState::TimedOut),
        (RunState::Queued | RunState::Running, Event::Cancel) => Ok(RunState::Cancelled),
        (RunState::Running, Event::Restart) => Ok(RunState::Interrupted),
        (_, Event::Owner { .. } | Event::At { .. }) => Ok(state.clone()),
        (RunState::Interrupted, Event::Requeue) => Ok(RunState::Queued),
        (RunState::Interrupted, Event::Fail { reason }) => {
            if reason.trim().is_empty() {
                Err(TransitionError::EmptyReason)
            } else {
                Ok(RunState::Failed {
                    reason: reason.clone(),
                })
            }
        }
        _ => Err(invalid()),
    }
}

/// One run: a task, an attempt counter, the current state, and its retry budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub task_id: String,
    pub run_id: String,
    pub attempt: u32,
    pub max_attempts: u32,
    pub state: RunState,
    /// The principal that submitted the run. Empty for a run from before owners were recorded.
    pub owner: String,
    /// Unix seconds of the first timestamp record, the submission. `None` for a run written
    /// before timestamps were recorded.
    pub created_at: Option<u64>,
    /// Unix seconds of the latest timestamp record. `None` as for `created_at`.
    pub updated_at: Option<u64>,
}

impl Run {
    /// Creates a queued run at attempt 1 with no owner recorded.
    #[must_use]
    pub fn new(task_id: &str, run_id: &str, max_attempts: u32) -> Self {
        Self {
            task_id: task_id.to_owned(),
            run_id: run_id.to_owned(),
            attempt: 1,
            max_attempts,
            state: RunState::Queued,
            owner: String::new(),
            created_at: None,
            updated_at: None,
        }
    }

    /// Applies an event in memory only.
    ///
    /// # Errors
    ///
    /// Returns the [`TransitionError`] from [`transition`].
    pub fn apply(&mut self, event: &Event) -> Result<(), TransitionError> {
        let next = transition(&self.state, event)?;
        match event {
            Event::Requeue => self.attempt += 1,
            Event::Owner { principal } => self.owner.clone_from(principal),
            Event::At { unix } => {
                self.created_at.get_or_insert(*unix);
                self.updated_at = Some(*unix);
            }
            _ => {}
        }
        self.state = next;
        Ok(())
    }

    /// Writes the event to the log first, then applies it. Nothing changes if the write fails.
    ///
    /// # Errors
    ///
    /// Returns [`TransitionError::Log`] when the write fails, or the transition error.
    pub fn apply_logged(
        &mut self,
        log: &impl RunSink,
        event: &Event,
    ) -> Result<(), TransitionError> {
        transition(&self.state, event)?;
        check_ids(&self.task_id, &self.run_id)?;
        log.append(&self.record(event))?;
        self.apply(event)
    }

    fn record(&self, event: &Event) -> String {
        format!(
            "{}|{}|{}|{}",
            self.task_id,
            self.run_id,
            self.attempt,
            event.encode()
        )
    }
}

/// Refuses ids that the `|`-separated record format cannot hold: a `|` would shift the
/// fields on recovery, and a newline would split the record.
///
/// # Errors
///
/// Returns [`RunLogError::InvalidPayload`] when either id contains `|` or a newline.
fn check_ids(task_id: &str, run_id: &str) -> Result<(), RunLogError> {
    if [task_id, run_id].iter().any(|id| id.contains(['|', '\n'])) {
        return Err(RunLogError::InvalidPayload);
    }
    Ok(())
}

/// Rebuilds a run from the log after a restart.
///
/// A run left in `Running` is marked `Interrupted`. It is requeued as a new attempt
/// while attempts remain, and failed with reason `retry_exhausted` otherwise. Each
/// recovery step is logged before it is applied.
///
/// # Errors
///
/// Returns a [`TransitionError`] when the log cannot be read or contains an impossible sequence.
pub fn recover(
    log: &impl RunSink,
    task_id: &str,
    run_id: &str,
    max_attempts: u32,
) -> Result<Run, TransitionError> {
    check_ids(task_id, run_id)?;
    let mut run = replay(log, task_id, run_id, max_attempts)?;
    if run.state == RunState::Running {
        run.apply_logged(log, &Event::Restart)?;
    }
    if run.state == RunState::Interrupted {
        if run.attempt < run.max_attempts {
            run.apply_logged(log, &Event::Requeue)?;
        } else {
            run.apply_logged(
                log,
                &Event::Fail {
                    reason: "retry_exhausted".to_owned(),
                },
            )?;
        }
    }
    Ok(run)
}

/// Rebuilds a run from its records without writing to the log. Used by the CLI, where a run
/// left in `Running` by an earlier command has no live executor. The restart rule of
/// [`recover`] belongs to the long-running controller.
///
/// # Errors
///
/// Returns a [`TransitionError`] when the log cannot be read or contains an impossible sequence.
pub fn replay(
    log: &impl RunSink,
    task_id: &str,
    run_id: &str,
    max_attempts: u32,
) -> Result<Run, TransitionError> {
    let mut run = Run::new(task_id, run_id, max_attempts);
    for record in log.recover()?.records {
        let Some((task, run_name, encoded)) = split_record(&record) else {
            continue;
        };
        if task != task_id || run_name != run_id {
            continue;
        }
        let event = Event::decode(encoded).ok_or_else(|| TransitionError::Invalid {
            state: format!("{:?}", run.state),
            event: encoded.to_owned(),
        })?;
        run.apply(&event)?;
    }
    Ok(run)
}

/// Creates a queued run owned by `owner` and writes its owner record before any state event.
///
/// # Errors
///
/// Returns [`TransitionError::InvalidOwner`] for an empty owner or one with `|` or a newline,
/// [`TransitionError::RunExists`] when the run id already has records, or the log error.
pub fn submit(
    log: &impl RunSink,
    task_id: &str,
    run_id: &str,
    max_attempts: u32,
    owner: &str,
) -> Result<Run, TransitionError> {
    if owner.is_empty() || owner.contains(['|', '\n']) {
        return Err(TransitionError::InvalidOwner);
    }
    if list_runs(log)?.iter().any(|(_, run)| run == run_id) {
        return Err(TransitionError::RunExists);
    }
    let mut run = Run::new(task_id, run_id, max_attempts);
    run.apply_logged(
        log,
        &Event::Owner {
            principal: owner.to_owned(),
        },
    )?;
    Ok(run)
}

/// Lists each `(task id, run id)` pair that has records, in order of first appearance.
///
/// # Errors
///
/// Returns the log error when the log cannot be read or is corrupt.
pub fn list_runs(log: &impl RunSink) -> Result<Vec<(String, String)>, RunLogError> {
    let mut runs: Vec<(String, String)> = Vec::new();
    for record in log.recover()?.records {
        if let Some((task, run, _)) = split_record(&record) {
            if !runs.iter().any(|(t, r)| t == task && r == run) {
                runs.push((task.to_owned(), run.to_owned()));
            }
        }
    }
    Ok(runs)
}

/// Splits one record into task id, run id, and encoded event. Returns `None` when the record
/// does not have the four fields.
pub(crate) fn split_record(record: &str) -> Option<(&str, &str, &str)> {
    let mut parts = record.splitn(4, '|');
    let (Some(task), Some(run), Some(_attempt), Some(encoded)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    Some((task, run, encoded))
}

pub mod migrate;

#[cfg(test)]
#[path = "task_run_test.rs"]
mod task_run_test;

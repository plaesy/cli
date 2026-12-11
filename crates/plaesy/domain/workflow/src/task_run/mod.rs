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
    AmbiguousExternalOutcome { reason: String },
    SessionClosed,
    ExecutionCompleted { outcome: CompletionOutcome },
    WaitingForDeferredWork,
    DeferredWorkSettled { reason: String },
}

/// Recorded outcome reached when execution completes before deferred work is settled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionOutcome {
    Succeeded { evidence: String },
    Failed { reason: String },
    Unknown { reason: String },
}

/// Explicit result of reconciling an uncertain external operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconciliationOutcome {
    Unresolved { reason: String },
    ResolvedSuccess { evidence: String },
    ResolvedFailure { reason: String },
}

/// Stable identity carried by every current-version persisted event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventIdentity {
    pub project_id: String,
    pub session_id: String,
    pub event_id: String,
    pub sequence: u64,
    pub idempotency_key: String,
}

impl EventIdentity {
    /// Creates an event identity after validating the file-log-safe fields.
    pub fn new(
        project_id: &str,
        session_id: &str,
        event_id: &str,
        sequence: u64,
        idempotency_key: &str,
    ) -> Result<Self, TransitionError> {
        let fields = [project_id, session_id, event_id, idempotency_key];
        if fields
            .iter()
            .any(|value| value.is_empty() || value.contains(['|', '\n', '\r']))
        {
            return Err(TransitionError::InvalidIdentity);
        }
        if sequence == 0 {
            return Err(TransitionError::InvalidIdentity);
        }
        Ok(Self {
            project_id: project_id.to_owned(),
            session_id: session_id.to_owned(),
            event_id: event_id.to_owned(),
            sequence,
            idempotency_key: idempotency_key.to_owned(),
        })
    }
}

impl RunState {
    /// True when no further transition is allowed.
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Succeeded { .. }
                | Self::Failed { .. }
                | Self::TimedOut
                | Self::Cancelled
                | Self::AmbiguousExternalOutcome { .. }
                | Self::DeferredWorkSettled { .. }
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
    /// The controller closed the local session while execution remained durable.
    SessionClose,
    /// Execution completed with an explicit success, failure, or unknown outcome.
    ExecutionComplete {
        outcome: CompletionOutcome,
    },
    /// Execution completed and durable follow-up work remains.
    WaitForDeferredWork,
    /// Deferred work reached a recorded settlement outcome.
    SettleDeferredWork {
        reason: String,
    },
    /// An external operation has no certain durable result.
    AmbiguousExternalOutcome {
        reason: String,
    },
    ReconcileExternal {
        outcome: ReconciliationOutcome,
    },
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
            Self::SessionClose => "session_close".to_owned(),
            Self::ExecutionComplete { outcome } => match outcome {
                CompletionOutcome::Succeeded { evidence } => {
                    format!("execution_complete_success:{evidence}")
                }
                CompletionOutcome::Failed { reason } => {
                    format!("execution_complete_failure:{reason}")
                }
                CompletionOutcome::Unknown { reason } => {
                    format!("execution_complete_unknown:{reason}")
                }
            },
            Self::WaitForDeferredWork => "wait_for_deferred_work".to_owned(),
            Self::SettleDeferredWork { reason } => format!("settle_deferred_work:{reason}"),
            Self::AmbiguousExternalOutcome { reason } => {
                format!("ambiguous_external_outcome:{reason}")
            }
            Self::ReconcileExternal { outcome } => match outcome {
                ReconciliationOutcome::Unresolved { reason } => {
                    format!("reconcile_unresolved:{reason}")
                }
                ReconciliationOutcome::ResolvedSuccess { evidence } => {
                    format!("reconcile_success:{evidence}")
                }
                ReconciliationOutcome::ResolvedFailure { reason } => {
                    format!("reconcile_failure:{reason}")
                }
            },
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
            "session_close" => Self::SessionClose,
            "wait_for_deferred_work" => Self::WaitForDeferredWork,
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
                } else if let Some(evidence) = other.strip_prefix("execution_complete_success:") {
                    Self::ExecutionComplete {
                        outcome: CompletionOutcome::Succeeded {
                            evidence: evidence.to_owned(),
                        },
                    }
                } else if let Some(reason) = other.strip_prefix("execution_complete_failure:") {
                    Self::ExecutionComplete {
                        outcome: CompletionOutcome::Failed {
                            reason: reason.to_owned(),
                        },
                    }
                } else if let Some(reason) = other.strip_prefix("execution_complete_unknown:") {
                    Self::ExecutionComplete {
                        outcome: CompletionOutcome::Unknown {
                            reason: reason.to_owned(),
                        },
                    }
                } else if let Some(evidence) = other.strip_prefix("execution_complete:") {
                    Self::ExecutionComplete {
                        outcome: CompletionOutcome::Succeeded {
                            evidence: evidence.to_owned(),
                        },
                    }
                } else if let Some(reason) = other.strip_prefix("settle_deferred_work:") {
                    Self::SettleDeferredWork {
                        reason: reason.to_owned(),
                    }
                } else if let Some(reason) = other.strip_prefix("ambiguous_external_outcome:") {
                    Self::AmbiguousExternalOutcome {
                        reason: reason.to_owned(),
                    }
                } else if let Some(reason) = other.strip_prefix("reconcile_unresolved:") {
                    Self::ReconcileExternal {
                        outcome: ReconciliationOutcome::Unresolved {
                            reason: reason.to_owned(),
                        },
                    }
                } else if let Some(evidence) = other.strip_prefix("reconcile_success:") {
                    Self::ReconcileExternal {
                        outcome: ReconciliationOutcome::ResolvedSuccess {
                            evidence: evidence.to_owned(),
                        },
                    }
                } else if let Some(reason) = other.strip_prefix("reconcile_failure:") {
                    Self::ReconcileExternal {
                        outcome: ReconciliationOutcome::ResolvedFailure {
                            reason: reason.to_owned(),
                        },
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
    /// An evidence-bearing completion must carry evidence.
    EmptyEvidence,
    /// A reason-bearing outcome must carry a reason.
    EmptyReason,
    /// The run log could not be written or read.
    Log(RunLogError),
    /// The owner is empty, or contains `|` or a newline.
    InvalidOwner,
    /// A run with this task and run id already has records.
    RunExists,
    /// A persisted event identity is malformed.
    InvalidIdentity,
    /// An idempotency key was reused for a different operation.
    ConflictingIdempotencyKey,
}

impl std::fmt::Display for TransitionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid { state, event } => {
                write!(f, "event {event} is not allowed in state {state}")
            }
            Self::EmptyEvidence => write!(f, "an execution completion must carry evidence"),
            Self::EmptyReason => write!(f, "an outcome must carry a reason"),
            Self::Log(error) => write!(f, "{error}"),
            Self::InvalidOwner => {
                write!(f, "owner must be non-empty and contain no `|` or newline")
            }
            Self::RunExists => write!(f, "a run with this id already exists"),
            Self::InvalidIdentity => write!(f, "event identity is invalid"),
            Self::ConflictingIdempotencyKey => {
                write!(f, "idempotency key was reused for a different operation")
            }
        }
    }
}

impl std::error::Error for TransitionError {}

impl From<RunLogError> for TransitionError {
    fn from(error: RunLogError) -> Self {
        Self::Log(error)
    }
}

fn invalid_text(value: &str) -> bool {
    value.trim().is_empty() || value.contains(['\n', '\r'])
}

fn valid_evidence_reference(value: &str) -> bool {
    let Some(hash) = value.strip_prefix("sha256:") else {
        return false;
    };
    hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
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
            if !valid_evidence_reference(evidence) {
                Err(TransitionError::EmptyEvidence)
            } else {
                Ok(RunState::Succeeded {
                    evidence: evidence.clone(),
                })
            }
        }
        (RunState::Running, Event::SessionClose) => Ok(RunState::SessionClosed),
        (RunState::Running | RunState::SessionClosed, Event::ExecutionComplete { outcome }) => {
            match outcome {
                CompletionOutcome::Succeeded { evidence } => {
                    if !valid_evidence_reference(evidence) {
                        Err(TransitionError::EmptyEvidence)
                    } else {
                        Ok(RunState::ExecutionCompleted {
                            outcome: outcome.clone(),
                        })
                    }
                }
                CompletionOutcome::Failed { reason } | CompletionOutcome::Unknown { reason } => {
                    if invalid_text(reason) {
                        Err(TransitionError::EmptyReason)
                    } else {
                        Ok(RunState::ExecutionCompleted {
                            outcome: outcome.clone(),
                        })
                    }
                }
            }
        }
        (RunState::ExecutionCompleted { .. }, Event::WaitForDeferredWork) => {
            Ok(RunState::WaitingForDeferredWork)
        }
        (RunState::WaitingForDeferredWork, Event::SettleDeferredWork { reason }) => {
            if invalid_text(reason) {
                Err(TransitionError::EmptyReason)
            } else {
                Ok(RunState::DeferredWorkSettled {
                    reason: reason.clone(),
                })
            }
        }
        (RunState::Interrupted, Event::AmbiguousExternalOutcome { reason }) => {
            if invalid_text(reason) {
                Err(TransitionError::EmptyReason)
            } else {
                Ok(RunState::AmbiguousExternalOutcome {
                    reason: reason.clone(),
                })
            }
        }
        (RunState::AmbiguousExternalOutcome { .. }, Event::ReconcileExternal { outcome }) => {
            match outcome {
                ReconciliationOutcome::Unresolved { reason } => {
                    if invalid_text(reason) {
                        Err(TransitionError::EmptyReason)
                    } else {
                        Ok(RunState::AmbiguousExternalOutcome {
                            reason: reason.clone(),
                        })
                    }
                }
                ReconciliationOutcome::ResolvedSuccess { evidence } => {
                    if !valid_evidence_reference(evidence) {
                        Err(TransitionError::EmptyEvidence)
                    } else {
                        Ok(RunState::ExecutionCompleted {
                            outcome: CompletionOutcome::Succeeded {
                                evidence: evidence.clone(),
                            },
                        })
                    }
                }
                ReconciliationOutcome::ResolvedFailure { reason } => {
                    if invalid_text(reason) {
                        Err(TransitionError::EmptyReason)
                    } else {
                        Ok(RunState::ExecutionCompleted {
                            outcome: CompletionOutcome::Failed {
                                reason: reason.clone(),
                            },
                        })
                    }
                }
            }
        }
        (RunState::Running, Event::Fail { reason }) => {
            if invalid_text(reason) {
                Err(TransitionError::EmptyReason)
            } else {
                Ok(RunState::Failed {
                    reason: reason.clone(),
                })
            }
        }
        (RunState::Running | RunState::SessionClosed, Event::Timeout) => Ok(RunState::TimedOut),
        (RunState::Queued | RunState::Running | RunState::SessionClosed, Event::Cancel) => {
            Ok(RunState::Cancelled)
        }
        (RunState::Running, Event::Restart) => Ok(RunState::Interrupted),
        (_, Event::Owner { .. } | Event::At { .. }) => Ok(state.clone()),
        (RunState::Interrupted, Event::Requeue) => Ok(RunState::Queued),
        (RunState::Interrupted, Event::Fail { reason }) => {
            if invalid_text(reason) {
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
    pub project_id: String,
    pub task_id: String,
    pub run_id: String,
    pub session_id: String,
    pub idempotency_key: String,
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
            project_id: "legacy-project".to_owned(),
            task_id: task_id.to_owned(),
            run_id: run_id.to_owned(),
            session_id: "legacy-session".to_owned(),
            idempotency_key: format!("run:{run_id}"),
            attempt: 1,
            max_attempts,
            state: RunState::Queued,
            owner: String::new(),
            created_at: None,
            updated_at: None,
        }
    }

    /// Creates a run with explicit project, session, and request identity.
    #[must_use]
    pub fn scoped(
        project_id: &str,
        task_id: &str,
        run_id: &str,
        session_id: &str,
        idempotency_key: &str,
        max_attempts: u32,
    ) -> Self {
        let mut run = Self::new(task_id, run_id, max_attempts);
        run.project_id = project_id.to_owned();
        run.session_id = session_id.to_owned();
        run.idempotency_key = idempotency_key.to_owned();
        run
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
        check_ids(&self.task_id, &self.run_id)?;
        let sequence = log.recover()?.records.len() as u64 + 1;
        let identity = EventIdentity::new(
            &self.project_id,
            &self.session_id,
            &format!("event-{sequence}"),
            sequence,
            &self.idempotency_key,
        )?;
        self.apply_logged_with_identity(log, event, &identity)
    }

    /// Applies an event with an explicit v1 identity, deduplicating a repeated
    /// protected operation before the adapter boundary is reached.
    pub fn apply_idempotent_logged(
        &mut self,
        log: &impl RunSink,
        event: &Event,
        identity: &EventIdentity,
    ) -> Result<bool, TransitionError> {
        let operation = event.encode();
        for record in log.recover()?.records {
            if let Some(existing) = parse_event_record(&record) {
                if existing.task_id == self.task_id
                    && existing.run_id == self.run_id
                    && existing.identity.project_id == identity.project_id
                    && existing.identity.idempotency_key == identity.idempotency_key
                {
                    if existing.operation == operation {
                        return Ok(false);
                    }
                    return Err(TransitionError::ConflictingIdempotencyKey);
                }
            }
        }
        self.apply_logged_with_identity(log, event, identity)?;
        Ok(true)
    }

    /// Writes a v1 event record before applying its state transition.
    pub fn apply_logged_with_identity(
        &mut self,
        log: &impl RunSink,
        event: &Event,
        identity: &EventIdentity,
    ) -> Result<(), TransitionError> {
        transition(&self.state, event)?;
        check_ids(&self.task_id, &self.run_id)?;
        log.append(&self.record(event, identity))?;
        self.apply(event)
    }

    fn record(&self, event: &Event, identity: &EventIdentity) -> String {
        format!(
            "v1|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            identity.project_id,
            self.task_id,
            self.run_id,
            self.attempt,
            identity.session_id,
            identity.event_id,
            identity.sequence,
            identity.idempotency_key,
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

struct ParsedEvent<'a> {
    project_id: &'a str,
    task_id: &'a str,
    run_id: &'a str,
    identity: EventIdentity,
    operation: String,
}

fn parse_event_record(record: &str) -> Option<ParsedEvent<'_>> {
    let mut fields = record.splitn(10, '|');
    if fields.next()? == "v1" {
        let project_id = fields.next()?;
        let task_id = fields.next()?;
        let run_id = fields.next()?;
        let _attempt = fields.next()?;
        let session_id = fields.next()?;
        let event_id = fields.next()?;
        let sequence = fields.next()?.parse().ok()?;
        let idempotency_key = fields.next()?;
        let operation = fields.next()?.to_owned();
        let identity =
            EventIdentity::new(project_id, session_id, event_id, sequence, idempotency_key).ok()?;
        Some(ParsedEvent {
            project_id,
            task_id,
            run_id,
            identity,
            operation,
        })
    } else {
        let mut legacy = record.splitn(4, '|');
        let task_id = legacy.next()?;
        let run_id = legacy.next()?;
        let _attempt = legacy.next()?;
        let operation = legacy.next()?.to_owned();
        let identity = EventIdentity::new(
            "legacy-project",
            "legacy-session",
            "legacy-event-1",
            1,
            &format!("run:{run_id}"),
        )
        .ok()?;
        Some(ParsedEvent {
            project_id: "legacy-project",
            task_id,
            run_id,
            identity,
            operation,
        })
    }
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
    let mut identity_loaded = false;
    for record in log.recover()?.records {
        if let Some(parsed) = parse_event_record(&record) {
            if parsed.task_id == task_id && parsed.run_id == run_id && !identity_loaded {
                run.project_id = parsed.project_id.to_owned();
                run.session_id = parsed.identity.session_id.clone();
                run.idempotency_key = parsed.identity.idempotency_key.clone();
                identity_loaded = true;
            }
        }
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
    submit_scoped(
        log,
        "legacy-project",
        task_id,
        run_id,
        "legacy-session",
        &format!("run:{run_id}"),
        max_attempts,
        owner,
    )
}

/// Creates a queued run with explicit project, session, and request identity.
///
/// The legacy [`submit`] signature remains available for callers that do not yet provide
/// lifecycle scope.
#[allow(clippy::too_many_arguments)]
pub fn submit_scoped(
    log: &impl RunSink,
    project_id: &str,
    task_id: &str,
    run_id: &str,
    session_id: &str,
    idempotency_key: &str,
    max_attempts: u32,
    owner: &str,
) -> Result<Run, TransitionError> {
    if owner.is_empty() || owner.contains(['|', '\n']) {
        return Err(TransitionError::InvalidOwner);
    }
    if list_runs(log)?.iter().any(|(_, run)| run == run_id) {
        return Err(TransitionError::RunExists);
    }
    let mut run = Run::scoped(
        project_id,
        task_id,
        run_id,
        session_id,
        idempotency_key,
        max_attempts,
    );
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
    if record.starts_with("v1|") {
        let mut parts = record.splitn(10, '|');
        let _version = parts.next()?;
        let _project = parts.next()?;
        let task = parts.next()?;
        let run = parts.next()?;
        let _attempt = parts.next()?;
        let _session = parts.next()?;
        let _event_id = parts.next()?;
        let _sequence = parts.next()?;
        let _idempotency = parts.next()?;
        let encoded = parts.next()?;
        return Some((task, run, encoded));
    }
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

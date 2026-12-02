//! Work management and governance rules (spec R3, R5, R9; task
//! `feature-deliver-selected-work-management-and-governance-workflow`).
//!
//! This module holds rules and record shapes only. It does no I/O. The caller stores each
//! record as one JSON payload in a run log, so the log's checksum detects a torn tail.
//!
//! Rules implemented here:
//! - An unknown assignee is refused with a `blocked` record. Nothing falls back to another
//!   worker.
//! - An admission or a handoff carries an idempotency key. The same key returns the stored
//!   result and writes nothing new, so a retry cannot admit a second run.
//! - A review is either the same card (the work task itself) or a downstream review task that
//!   declares the work task as a dependency.
//! - A handoff is a structured record with a validated shape, not free text.
//!
//! Not implemented here: OS confinement of worker processes. A worker can still write outside
//! its worktree.

use serde::{Deserialize, Serialize};

/// The longest idempotency key accepted.
pub const MAX_KEY_LEN: usize = 80;

/// Review shape of a task that needs review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewShape {
    /// The work task itself moves to review. No second task is created.
    SameCard,
    /// A downstream review task depends on the work task and reviews its output.
    Downstream { review_task: String },
}

/// One governance record. Stored as a JSON payload, one record per log entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Record {
    /// A task was assigned to a registered principal.
    Assign {
        task: String,
        assignee: String,
        by: String,
    },
    /// An assignment was refused. The task keeps its previous assignee.
    Blocked {
        task: String,
        assignee: String,
        reason: String,
        by: String,
    },
    /// A run was admitted under an idempotency key.
    Admission {
        key: String,
        task: String,
        run: String,
        by: String,
    },
    /// A structured handoff from one principal to another.
    Handoff {
        key: String,
        task: String,
        run: String,
        from: String,
        to: String,
        summary: String,
        artifacts: Vec<String>,
    },
    /// The review shape chosen for a task.
    Review { task: String, shape: ReviewShape },
}

impl Record {
    /// The idempotency key of an admission or handoff record.
    #[must_use]
    pub fn key(&self) -> Option<&str> {
        match self {
            Self::Admission { key, .. } | Self::Handoff { key, .. } => Some(key),
            _ => None,
        }
    }

    /// The task a record belongs to.
    #[must_use]
    pub fn task(&self) -> &str {
        match self {
            Self::Assign { task, .. }
            | Self::Blocked { task, .. }
            | Self::Admission { task, .. }
            | Self::Handoff { task, .. }
            | Self::Review { task, .. } => task,
        }
    }
}

/// Errors from the governance rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GovernanceError {
    /// A required field is empty.
    EmptyField(&'static str),
    /// An idempotency key has characters outside `A-Z a-z 0-9 . _ -` or is too long.
    InvalidKey,
    /// The key was already used for a different task.
    KeyReuse { key: String },
    /// A handoff names the same principal as sender and receiver.
    SelfHandoff,
    /// An artifact path is absolute or escapes the workspace with `..`.
    UnsafeArtifact { path: String },
    /// A downstream review names the work task as its own review.
    ReviewIsWorkTask,
    /// The downstream review task does not declare the work task as a dependency.
    ReviewMissingDependency { work_task: String },
    /// A stored record could not be decoded.
    Decode { payload: String },
}

impl std::fmt::Display for GovernanceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyField(name) => write!(f, "{name} must not be empty"),
            Self::InvalidKey => write!(
                f,
                "idempotency key must be 1 to {MAX_KEY_LEN} characters from A-Z a-z 0-9 . _ -"
            ),
            Self::KeyReuse { key } => {
                write!(f, "idempotency key {key} was already used for another task")
            }
            Self::SelfHandoff => write!(f, "a handoff must name two different principals"),
            Self::UnsafeArtifact { path } => {
                write!(
                    f,
                    "artifact path {path} must be relative and stay inside the workspace"
                )
            }
            Self::ReviewIsWorkTask => {
                write!(f, "a downstream review task must differ from the work task")
            }
            Self::ReviewMissingDependency { work_task } => write!(
                f,
                "the review task must declare {work_task} as a dependency"
            ),
            Self::Decode { payload } => write!(f, "governance record cannot be decoded: {payload}"),
        }
    }
}

impl std::error::Error for GovernanceError {}

/// Result of checking an assignee against the project's principals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignOutcome {
    /// The assignee is registered: the assignment may be recorded.
    Assigned,
    /// The assignee is unknown: the outcome is blocked, with this reason.
    Blocked { reason: &'static str },
}

/// Decides an assignment from whether the assignee is registered in the project.
#[must_use]
pub fn resolve_assignee(is_registered: bool) -> AssignOutcome {
    if is_registered {
        AssignOutcome::Assigned
    } else {
        AssignOutcome::Blocked {
            reason: "unknown_assignee",
        }
    }
}

/// Checks an idempotency key: 1 to [`MAX_KEY_LEN`] characters from `A-Z a-z 0-9 . _ -`.
///
/// # Errors
///
/// Returns [`GovernanceError::InvalidKey`] when the key is empty, too long, or has other
/// characters.
pub fn validate_key(key: &str) -> Result<(), GovernanceError> {
    let ok = !key.is_empty()
        && key.len() <= MAX_KEY_LEN
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if ok {
        Ok(())
    } else {
        Err(GovernanceError::InvalidKey)
    }
}

/// Result of an admission request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admit {
    /// The key is new: the caller must create run `run` and record the admission.
    Created { run: String },
    /// The key was admitted before: the stored run is returned and nothing is created.
    Existing { run: String },
}

/// Plans an admission against the records already stored.
///
/// # Errors
///
/// Returns [`GovernanceError::KeyReuse`] when the key belongs to a different task, or the
/// key or task errors from [`validate_key`].
pub fn plan_admission(
    existing: &[Record],
    key: &str,
    task: &str,
    proposed_run: &str,
) -> Result<Admit, GovernanceError> {
    validate_key(key)?;
    if task.is_empty() {
        return Err(GovernanceError::EmptyField("task"));
    }
    for record in existing {
        if let Record::Admission {
            key: stored,
            task: stored_task,
            run,
            ..
        } = record
        {
            if stored == key {
                if stored_task != task {
                    return Err(GovernanceError::KeyReuse {
                        key: key.to_owned(),
                    });
                }
                return Ok(Admit::Existing { run: run.clone() });
            }
        }
    }
    Ok(Admit::Created {
        run: proposed_run.to_owned(),
    })
}

/// Checks the shape of a handoff. Artifacts must be relative paths with no `..` part.
///
/// # Errors
///
/// Returns the first rule the handoff breaks.
pub fn validate_handoff(record: &Record) -> Result<(), GovernanceError> {
    let Record::Handoff {
        key,
        task,
        run,
        from,
        to,
        summary,
        artifacts,
    } = record
    else {
        return Err(GovernanceError::EmptyField("handoff"));
    };
    validate_key(key)?;
    for (name, value) in [
        ("task", task),
        ("run", run),
        ("from", from),
        ("to", to),
        ("summary", summary),
    ] {
        if value.trim().is_empty() {
            return Err(GovernanceError::EmptyField(name));
        }
    }
    if from == to {
        return Err(GovernanceError::SelfHandoff);
    }
    for path in artifacts {
        let unsafe_path = path.is_empty()
            || path.starts_with('/')
            || path.starts_with('\\')
            || path.contains(':')
            || path.split(['/', '\\']).any(|part| part == "..");
        if unsafe_path {
            return Err(GovernanceError::UnsafeArtifact { path: path.clone() });
        }
    }
    Ok(())
}

/// Result of a handoff request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandoffOutcome {
    /// The record is new and must be stored.
    Recorded,
    /// The key was recorded before. Nothing new is stored.
    Existing,
}

/// Plans a handoff. The record is validated first, so an invalid retry is still refused.
///
/// # Errors
///
/// Returns the validation error, or [`GovernanceError::KeyReuse`] when the key was used for a
/// different task.
pub fn plan_handoff(
    existing: &[Record],
    record: &Record,
) -> Result<HandoffOutcome, GovernanceError> {
    validate_handoff(record)?;
    let key = record.key().unwrap_or_default();
    for stored in existing {
        if stored.key() == Some(key) {
            if stored.task() != record.task() {
                return Err(GovernanceError::KeyReuse {
                    key: key.to_owned(),
                });
            }
            return Ok(HandoffOutcome::Existing);
        }
    }
    Ok(HandoffOutcome::Recorded)
}

/// Checks a review shape. A downstream review task must differ from the work task and must
/// list the work task among its declared dependencies.
///
/// # Errors
///
/// Returns the review rule that is broken.
pub fn validate_review(
    work_task: &str,
    shape: &ReviewShape,
    review_depends_on: &[String],
) -> Result<(), GovernanceError> {
    if work_task.is_empty() {
        return Err(GovernanceError::EmptyField("task"));
    }
    match shape {
        ReviewShape::SameCard => Ok(()),
        ReviewShape::Downstream { review_task } => {
            if review_task.is_empty() {
                return Err(GovernanceError::EmptyField("review task"));
            }
            if review_task == work_task {
                return Err(GovernanceError::ReviewIsWorkTask);
            }
            if !review_depends_on.iter().any(|dep| dep == work_task) {
                return Err(GovernanceError::ReviewMissingDependency {
                    work_task: work_task.to_owned(),
                });
            }
            Ok(())
        }
    }
}

/// Encodes a record as one JSON payload. JSON escapes newlines, so the payload is one line.
#[must_use]
pub fn encode(record: &Record) -> String {
    // Serializing a plain struct of strings cannot fail.
    serde_json::to_string(record).unwrap_or_default()
}

/// Decodes a payload written by [`encode`].
///
/// # Errors
///
/// Returns [`GovernanceError::Decode`] when the payload is not a governance record.
pub fn decode(payload: &str) -> Result<Record, GovernanceError> {
    serde_json::from_str(payload).map_err(|_| GovernanceError::Decode {
        payload: payload.to_owned(),
    })
}

#[cfg(test)]
#[path = "governance_test.rs"]
mod governance_test;

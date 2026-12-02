//! Migration on open for run logs written before owners were recorded (spec section 12.3).
//!
//! The record layout is unchanged. Each run without an owner record gets one, with an empty
//! owner, which marks it as unowned. A second open adds nothing.

use super::{split_record, Event, Run, TransitionError};
use crate::runstore::{RunLogError, RunSink};
use std::collections::BTreeSet;
use std::fmt;

/// Why a run log could not be migrated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrationError {
    /// The log ends in an incomplete record. Appending after it would corrupt the log, so the
    /// migration refuses to run until the log is repaired.
    TornTail,
    /// The log could not be read or written.
    Log(RunLogError),
    /// An owner record could not be written.
    Transition(TransitionError),
}

impl From<RunLogError> for MigrationError {
    fn from(error: RunLogError) -> Self {
        Self::Log(error)
    }
}

impl fmt::Display for MigrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TornTail => write!(
                f,
                "run log ends in a torn record; repair it before opening (appending would corrupt it)"
            ),
            Self::Log(error) => write!(f, "run log: {error}"),
            Self::Transition(error) => write!(f, "run log owner record: {error:?}"),
        }
    }
}

impl std::error::Error for MigrationError {}

/// Adds an empty-owner record to every run that has no owner record. Returns how many runs
/// were migrated. Call it when the run log is opened.
///
/// # Errors
///
/// Returns [`MigrationError::TornTail`] when the log ends in an incomplete record, without
/// writing anything. Returns the log error when the log cannot be read or written.
pub fn open_run_log(log: &impl RunSink) -> Result<usize, MigrationError> {
    let recovered = log.recover()?;
    if recovered.torn_tail {
        return Err(MigrationError::TornTail);
    }
    let mut runs = BTreeSet::new();
    let mut owned = BTreeSet::new();
    for record in &recovered.records {
        if let Some((task, run, encoded)) = split_record(record) {
            let key = (task.to_owned(), run.to_owned());
            if encoded.starts_with("owner:") {
                owned.insert(key.clone());
            }
            runs.insert(key);
        }
    }
    let missing: Vec<(String, String)> = runs.difference(&owned).cloned().collect();
    for (task, run) in &missing {
        let mut legacy = Run::new(task, run, 1);
        legacy
            .apply_logged(
                log,
                &Event::Owner {
                    principal: String::new(),
                },
            )
            .map_err(|error| match error {
                TransitionError::Log(log_error) => MigrationError::Log(log_error),
                other => MigrationError::Transition(other),
            })?;
    }
    Ok(missing.len())
}

#[cfg(test)]
#[path = "migrate_test.rs"]
mod migrate_test;

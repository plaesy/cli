//! Read-only status line for one run (spec R10, minimal operator visibility).
//!
//! Shows persisted state plus any recorded evidence or reason. It does not offer
//! any control action.

use super::{Run, RunState};

/// One line describing a run's persisted state, attempt, evidence, or reason.
#[must_use]
pub fn status_line(run: &Run) -> String {
    let state = match &run.state {
        RunState::Queued => "queued".to_owned(),
        RunState::Running => "running".to_owned(),
        RunState::Succeeded { evidence } => format!("succeeded evidence={evidence}"),
        RunState::Failed { reason } => format!("failed reason={reason}"),
        RunState::TimedOut => "timed_out".to_owned(),
        RunState::Cancelled => "cancelled".to_owned(),
        RunState::Interrupted => "interrupted".to_owned(),
        RunState::AmbiguousExternalOutcome { reason } => {
            format!("ambiguous_external_outcome reason={reason}")
        }
        RunState::SessionClosed => "session_closed".to_owned(),
        RunState::ExecutionCompleted { outcome } => match outcome {
            super::CompletionOutcome::Succeeded { evidence } => {
                format!("execution_completed outcome=succeeded evidence={evidence}")
            }
            super::CompletionOutcome::Failed { reason } => {
                format!("execution_completed outcome=failed reason={reason}")
            }
            super::CompletionOutcome::Unknown { reason } => {
                format!("execution_completed outcome=unknown reason={reason}")
            }
        },
        RunState::WaitingForDeferredWork => "waiting_for_deferred_work".to_owned(),
        RunState::DeferredWorkSettled { reason } => {
            format!("deferred_work_settled reason={reason}")
        }
    };
    format!(
        "task={} run={} attempt={}/{} state={}",
        run.task_id, run.run_id, run.attempt, run.max_attempts, state
    )
}

#[cfg(test)]
#[path = "status_test.rs"]
mod status_test;

//! Development execution adapter backed by the durable file run log.
//!
//! This adapter intentionally produces deterministic local evidence instead of invoking an
//! external side effect. It is suitable for CLI/HTTP integration tests and development only.

use crate::RunLog;
use plaesy_domain_workflow::task_run::{self, Event, Run, RunState, TransitionError};
use plaesy_service::{RunExecutionPort, RunRequest, RunServiceError, RunSnapshot};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// Local executor that exercises the real durable run lifecycle without production side effects.
#[derive(Debug, Clone)]
pub struct DevelopmentRunExecutor {
    log: RunLog,
    max_attempts: u32,
}

impl DevelopmentRunExecutor {
    /// Opens the shared development run log at `path`.
    #[must_use]
    pub fn open(path: impl Into<PathBuf>) -> Self {
        Self::open_with_max_attempts(path, 3)
    }

    /// Opens a development executor with an explicit recovery retry budget.
    #[must_use]
    pub fn open_with_max_attempts(path: impl Into<PathBuf>, max_attempts: u32) -> Self {
        Self {
            log: RunLog::open(path),
            max_attempts,
        }
    }

    fn snapshot(run: Run) -> RunSnapshot {
        let evidence = match &run.state {
            RunState::Succeeded { evidence }
            | RunState::ExecutionCompleted {
                outcome: plaesy_domain_workflow::task_run::CompletionOutcome::Succeeded { evidence },
            } => Some(evidence.clone()),
            _ => None,
        };
        RunSnapshot {
            project_id: run.project_id,
            task_id: run.task_id,
            run_id: run.run_id,
            attempt: run.attempt,
            max_attempts: run.max_attempts,
            owner: run.owner,
            state: run.state,
            evidence,
        }
    }

    fn error(error: TransitionError) -> RunServiceError {
        match error {
            TransitionError::InvalidOwner | TransitionError::InvalidIdentity => {
                RunServiceError::InvalidRequest(error.to_string())
            }
            TransitionError::RunExists | TransitionError::ConflictingIdempotencyKey => {
                RunServiceError::Conflict(error.to_string())
            }
            TransitionError::Log(_) => RunServiceError::Backend(error.to_string()),
            _ => RunServiceError::InvalidRequest(error.to_string()),
        }
    }

    fn load(&self, task_id: &str, run_id: &str) -> Result<Run, RunServiceError> {
        task_run::replay(&self.log, task_id, run_id, self.max_attempts)
            .map_err(Self::error)
            .and_then(|run| {
                if run.owner.is_empty() {
                    Err(RunServiceError::NotFound(run_id.to_owned()))
                } else {
                    Ok(run)
                }
            })
    }

    fn authorize(run: &Run, owner: &str) -> Result<(), RunServiceError> {
        if run.owner != owner {
            return Err(RunServiceError::Forbidden(run.run_id.clone()));
        }
        Ok(())
    }

    fn evidence(task_id: &str, run_id: &str, attempt: u32) -> String {
        let digest = Sha256::digest(format!("{task_id}:{run_id}:{attempt}").as_bytes());
        format!("sha256:{digest:x}")
    }
}

impl RunExecutionPort for DevelopmentRunExecutor {
    fn submit(&self, request: RunRequest) -> Result<RunSnapshot, RunServiceError> {
        if request.task_id.is_empty() || request.run_id.is_empty() || request.session_id.is_empty()
        {
            return Err(RunServiceError::InvalidRequest(
                "task_id, run_id, and session_id are required".to_owned(),
            ));
        }
        if request.max_attempts == 0 || request.max_attempts != self.max_attempts {
            return Err(RunServiceError::InvalidRequest(format!(
                "max_attempts must equal configured development budget {}",
                self.max_attempts
            )));
        }
        let run = task_run::submit_scoped(
            &self.log,
            &request.project_id,
            &request.task_id,
            &request.run_id,
            &request.session_id,
            &request.idempotency_key,
            request.max_attempts,
            &request.owner,
        )
        .map_err(Self::error)?;
        Ok(Self::snapshot(run))
    }

    fn execute(
        &self,
        task_id: &str,
        run_id: &str,
        owner: &str,
    ) -> Result<RunSnapshot, RunServiceError> {
        let mut run = self.load(task_id, run_id)?;
        Self::authorize(&run, owner)?;
        run.apply_logged(&self.log, &Event::Start)
            .map_err(Self::error)?;
        let evidence = Self::evidence(task_id, run_id, run.attempt);
        run.apply_logged(&self.log, &Event::Complete { evidence })
            .map_err(Self::error)?;
        Ok(Self::snapshot(run))
    }

    fn cancel(
        &self,
        task_id: &str,
        run_id: &str,
        owner: &str,
    ) -> Result<RunSnapshot, RunServiceError> {
        let mut run = self.load(task_id, run_id)?;
        Self::authorize(&run, owner)?;
        run.apply_logged(&self.log, &Event::Cancel)
            .map_err(Self::error)?;
        Ok(Self::snapshot(run))
    }

    fn get(
        &self,
        task_id: &str,
        run_id: &str,
        owner: &str,
    ) -> Result<RunSnapshot, RunServiceError> {
        let run = self.load(task_id, run_id)?;
        Self::authorize(&run, owner)?;
        Ok(Self::snapshot(run))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn request(run_id: &str) -> RunRequest {
        RunRequest {
            project_id: "project-1".to_owned(),
            task_id: "task-1".to_owned(),
            run_id: run_id.to_owned(),
            session_id: "session-1".to_owned(),
            idempotency_key: format!("request:{run_id}"),
            owner: "alice".to_owned(),
            max_attempts: 2,
            payload: None,
        }
    }

    #[test]
    fn development_executor_persists_submit_execute_and_authorization() {
        let directory = tempdir().expect("temporary run log directory");
        let path = directory.path().join("runs.log");
        let executor = DevelopmentRunExecutor::open_with_max_attempts(&path, 2);

        let queued = executor.submit(request("run-1")).expect("submit run");
        assert_eq!(queued.state, RunState::Queued);
        assert_eq!(executor.get("task-1", "run-1", "alice").unwrap(), queued);
        assert!(matches!(
            executor.get("task-1", "run-1", "bob"),
            Err(RunServiceError::Forbidden(run_id)) if run_id == "run-1"
        ));

        let completed = executor
            .execute("task-1", "run-1", "alice")
            .expect("execute run");
        assert!(matches!(completed.state, RunState::Succeeded { .. }));
        assert!(completed
            .evidence
            .as_deref()
            .is_some_and(|evidence| evidence.starts_with("sha256:") && evidence.len() == 71));

        let reopened = DevelopmentRunExecutor::open_with_max_attempts(&path, 2);
        assert_eq!(reopened.get("task-1", "run-1", "alice").unwrap(), completed);
    }
}

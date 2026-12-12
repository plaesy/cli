//! Transport-neutral execution boundary for the durable task-run lifecycle.
//!
//! CLI and HTTP adapters must call the same implementation through this port. The port does not
//! select a transport, persistence backend, or production side-effect adapter.

use plaesy_domain_workflow::task_run::RunState;
use serde_json::Value;
use std::fmt;

/// Input needed to create or execute a run request.
#[derive(Debug, Clone, PartialEq)]
pub struct RunRequest {
    pub project_id: String,
    pub task_id: String,
    pub run_id: String,
    pub session_id: String,
    pub idempotency_key: String,
    pub owner: String,
    pub max_attempts: u32,
    pub payload: Option<Value>,
}

/// Transport-neutral read model returned by execution operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSnapshot {
    pub project_id: String,
    pub task_id: String,
    pub run_id: String,
    pub attempt: u32,
    pub max_attempts: u32,
    pub owner: String,
    pub state: RunState,
    pub evidence: Option<String>,
}

/// Errors exposed at the execution service boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunServiceError {
    InvalidRequest(String),
    NotFound(String),
    Conflict(String),
    Forbidden(String),
    Backend(String),
}

impl fmt::Display for RunServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequest(message) => write!(f, "invalid run request: {message}"),
            Self::NotFound(run_id) => write!(f, "run not found: {run_id}"),
            Self::Conflict(message) => write!(f, "run conflict: {message}"),
            Self::Forbidden(message) => write!(f, "run forbidden: {message}"),
            Self::Backend(message) => write!(f, "run backend failed: {message}"),
        }
    }
}

impl std::error::Error for RunServiceError {}

/// Shared application boundary for CLI and HTTP execution adapters.
pub trait RunExecutionPort {
    /// Queues a run using the request's stable idempotency identity.
    fn submit(&self, request: RunRequest) -> Result<RunSnapshot, RunServiceError>;

    /// Executes a queued run through the configured development/runtime adapter.
    fn execute(
        &self,
        task_id: &str,
        run_id: &str,
        owner: &str,
    ) -> Result<RunSnapshot, RunServiceError>;

    /// Cancels a queued or running run owned by the caller.
    fn cancel(
        &self,
        task_id: &str,
        run_id: &str,
        owner: &str,
    ) -> Result<RunSnapshot, RunServiceError>;

    /// Reads one run without changing its durable state.
    fn get(&self, task_id: &str, run_id: &str, owner: &str)
        -> Result<RunSnapshot, RunServiceError>;
}

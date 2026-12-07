//! Canonical and worker-facing persistence facades for task runs.
//!
//! The worker facade delegates to the canonical run-log operations. This keeps a child runtime
//! from inventing a second persistence contract while making unsupported operations fail closed.

use super::{recover, replay, submit, Event, Run, RunLogError, RunSink, TransitionError};

/// Operations required by the task-run runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreOperation {
    Submit,
    Replay,
    List,
    SessionClose,
    ExecutionComplete,
    DeferSettlement,
    SettleDeferred,
    MarkAmbiguousExternal,
    ReconcileRestart,
    /// Sentinel used by callers to prove unsupported operations fail closed.
    Unsupported,
}

/// Canonical operation inventory. The worker facade must stay in parity with this list.
pub const CANONICAL_OPERATIONS: &[StoreOperation] = &[
    StoreOperation::Submit,
    StoreOperation::Replay,
    StoreOperation::List,
    StoreOperation::SessionClose,
    StoreOperation::ExecutionComplete,
    StoreOperation::DeferSettlement,
    StoreOperation::SettleDeferred,
    StoreOperation::MarkAmbiguousExternal,
    StoreOperation::ReconcileRestart,
];

/// Operation inventory exposed to child/worker runtimes.
pub const WORKER_OPERATIONS: &[StoreOperation] = &[
    StoreOperation::Submit,
    StoreOperation::Replay,
    StoreOperation::List,
    StoreOperation::SessionClose,
    StoreOperation::ExecutionComplete,
    StoreOperation::DeferSettlement,
    StoreOperation::SettleDeferred,
    StoreOperation::MarkAmbiguousExternal,
    StoreOperation::ReconcileRestart,
];

/// Shared session-store contract used by the controller and worker runtime.
pub trait SessionStore {
    /// Returns the operations supported by this store surface.
    fn operations() -> &'static [StoreOperation]
    where
        Self: Sized;

    /// Refuses operations outside the declared surface.
    fn require_operation(&self, operation: StoreOperation) -> Result<(), PersistenceError>;
}

/// Errors returned by the persistence facade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersistenceError {
    /// The canonical run log failed.
    Log(RunLogError),
    /// The requested state transition was refused.
    Transition(TransitionError),
    /// A worker requested an operation outside the canonical contract.
    UnsupportedOperation(StoreOperation),
}

impl std::fmt::Display for PersistenceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Log(error) => write!(f, "task-run persistence log: {error}"),
            Self::Transition(error) => write!(f, "task-run persistence transition: {error}"),
            Self::UnsupportedOperation(operation) => {
                write!(
                    f,
                    "unsupported task-run persistence operation: {operation:?}"
                )
            }
        }
    }
}

impl std::error::Error for PersistenceError {}

impl From<RunLogError> for PersistenceError {
    fn from(error: RunLogError) -> Self {
        Self::Log(error)
    }
}

impl From<TransitionError> for PersistenceError {
    fn from(error: TransitionError) -> Self {
        Self::Transition(error)
    }
}

/// The canonical task-run persistence surface used by the controller.
#[derive(Debug, Clone, Copy)]
pub struct CanonicalStore<'a, L: RunSink> {
    log: &'a L,
}

impl<'a, L: RunSink> CanonicalStore<'a, L> {
    /// Creates a canonical facade over a run log.
    #[must_use]
    pub fn new(log: &'a L) -> Self {
        Self { log }
    }

    /// Returns the canonical session-store operation inventory.
    #[must_use]
    pub const fn operations() -> &'static [StoreOperation] {
        CANONICAL_OPERATIONS
    }

    /// Refuses an operation outside the canonical contract.
    pub fn require_operation(&self, operation: StoreOperation) -> Result<(), PersistenceError> {
        require_operation(CANONICAL_OPERATIONS, operation)
    }

    /// Persists a new run identity.
    pub fn submit(
        &self,
        task_id: &str,
        run_id: &str,
        max_attempts: u32,
        owner: &str,
    ) -> Result<Run, PersistenceError> {
        Ok(submit(self.log, task_id, run_id, max_attempts, owner)?)
    }

    /// Replays persisted state without mutating the log.
    pub fn replay(
        &self,
        task_id: &str,
        run_id: &str,
        max_attempts: u32,
    ) -> Result<Run, PersistenceError> {
        Ok(replay(self.log, task_id, run_id, max_attempts)?)
    }

    /// Lists persisted task/run identities.
    pub fn list(&self) -> Result<Vec<(String, String)>, PersistenceError> {
        Ok(super::list_runs(self.log)?)
    }

    /// Applies a durable lifecycle event to an existing run.
    pub fn apply(&self, run: &mut Run, event: &Event) -> Result<(), PersistenceError> {
        Ok(run.apply_logged(self.log, event)?)
    }

    /// Persists session closure as a distinct lifecycle outcome.
    pub fn close_session(&self, run: &mut Run) -> Result<(), PersistenceError> {
        self.apply(run, &Event::SessionClose)
    }

    /// Persists execution completion and acceptance evidence.
    pub fn complete_execution(
        &self,
        run: &mut Run,
        evidence: impl Into<String>,
    ) -> Result<(), PersistenceError> {
        self.apply(
            run,
            &Event::ExecutionComplete {
                evidence: evidence.into(),
            },
        )
    }

    /// Persists deferred work before settlement.
    pub fn defer_work(
        &self,
        run: &mut Run,
        work_id: impl Into<String>,
    ) -> Result<(), PersistenceError> {
        self.apply(
            run,
            &Event::DeferredSettlement {
                work_id: work_id.into(),
                result: None,
            },
        )
    }

    /// Persists deferred-work settlement as a separate lifecycle outcome.
    pub fn settle_deferred(
        &self,
        run: &mut Run,
        work_id: impl Into<String>,
        result: impl Into<String>,
    ) -> Result<(), PersistenceError> {
        self.apply(
            run,
            &Event::DeferredSettlement {
                work_id: work_id.into(),
                result: Some(result.into()),
            },
        )
    }

    /// Persists an ambiguous external result and blocks automatic retry.
    pub fn mark_ambiguous_external(
        &self,
        run: &mut Run,
        operation: impl Into<String>,
        request_id: impl Into<String>,
    ) -> Result<(), PersistenceError> {
        self.apply(
            run,
            &Event::AmbiguousExternalOutcome {
                operation: operation.into(),
                request_id: request_id.into(),
            },
        )
    }

    /// Reconciles an interrupted run after controller restart.
    pub fn reconcile_restart(
        &self,
        task_id: &str,
        run_id: &str,
        max_attempts: u32,
    ) -> Result<Run, PersistenceError> {
        Ok(recover(self.log, task_id, run_id, max_attempts)?)
    }
}

/// Worker/child facade with exactly the canonical persistence surface.
#[derive(Debug, Clone, Copy)]
pub struct WorkerPersistenceFacade<'a, L: RunSink> {
    canonical: CanonicalStore<'a, L>,
}

impl<'a, L: RunSink> WorkerPersistenceFacade<'a, L> {
    /// Creates a worker facade backed by the canonical store.
    #[must_use]
    pub fn new(log: &'a L) -> Self {
        Self {
            canonical: CanonicalStore::new(log),
        }
    }

    /// Returns the worker operation inventory for parity checks.
    #[must_use]
    pub const fn operations() -> &'static [StoreOperation] {
        WORKER_OPERATIONS
    }

    /// Refuses an operation not present in the canonical inventory.
    pub fn require_operation(&self, operation: StoreOperation) -> Result<(), PersistenceError> {
        require_operation(WORKER_OPERATIONS, operation)
    }

    /// Delegates run creation to the canonical store.
    pub fn submit(
        &self,
        task_id: &str,
        run_id: &str,
        max_attempts: u32,
        owner: &str,
    ) -> Result<Run, PersistenceError> {
        self.canonical.submit(task_id, run_id, max_attempts, owner)
    }

    /// Delegates replay to the canonical store.
    pub fn replay(
        &self,
        task_id: &str,
        run_id: &str,
        max_attempts: u32,
    ) -> Result<Run, PersistenceError> {
        self.canonical.replay(task_id, run_id, max_attempts)
    }

    /// Lists persisted runs through the canonical store.
    pub fn list(&self) -> Result<Vec<(String, String)>, PersistenceError> {
        self.canonical.list()
    }

    /// Delegates one persisted lifecycle event to the canonical store.
    pub fn apply(&self, run: &mut Run, event: &Event) -> Result<(), PersistenceError> {
        self.canonical.apply(run, event)
    }

    /// Persists session closure as a distinct lifecycle outcome.
    pub fn close_session(&self, run: &mut Run) -> Result<(), PersistenceError> {
        self.canonical.close_session(run)
    }

    /// Persists execution completion and acceptance evidence.
    pub fn complete_execution(
        &self,
        run: &mut Run,
        evidence: impl Into<String>,
    ) -> Result<(), PersistenceError> {
        self.canonical.complete_execution(run, evidence)
    }

    /// Persists deferred work before settlement.
    pub fn defer_work(
        &self,
        run: &mut Run,
        work_id: impl Into<String>,
    ) -> Result<(), PersistenceError> {
        self.canonical.defer_work(run, work_id)
    }

    /// Persists deferred-work settlement as a separate lifecycle outcome.
    pub fn settle_deferred(
        &self,
        run: &mut Run,
        work_id: impl Into<String>,
        result: impl Into<String>,
    ) -> Result<(), PersistenceError> {
        self.canonical.settle_deferred(run, work_id, result)
    }

    /// Persists an ambiguous external result and blocks automatic retry.
    pub fn mark_ambiguous_external(
        &self,
        run: &mut Run,
        operation: impl Into<String>,
        request_id: impl Into<String>,
    ) -> Result<(), PersistenceError> {
        self.canonical
            .mark_ambiguous_external(run, operation, request_id)
    }

    /// Delegates restart reconciliation to the canonical store.
    pub fn reconcile_restart(
        &self,
        task_id: &str,
        run_id: &str,
        max_attempts: u32,
    ) -> Result<Run, PersistenceError> {
        self.canonical
            .reconcile_restart(task_id, run_id, max_attempts)
    }
}

impl<'a, L: RunSink> SessionStore for CanonicalStore<'a, L> {
    fn operations() -> &'static [StoreOperation] {
        Self::operations()
    }

    fn require_operation(&self, operation: StoreOperation) -> Result<(), PersistenceError> {
        Self::require_operation(self, operation)
    }
}

impl<'a, L: RunSink> SessionStore for WorkerPersistenceFacade<'a, L> {
    fn operations() -> &'static [StoreOperation] {
        Self::operations()
    }

    fn require_operation(&self, operation: StoreOperation) -> Result<(), PersistenceError> {
        Self::require_operation(self, operation)
    }
}

fn require_operation(
    supported: &[StoreOperation],
    operation: StoreOperation,
) -> Result<(), PersistenceError> {
    supported
        .contains(&operation)
        .then_some(())
        .ok_or(PersistenceError::UnsupportedOperation(operation))
}

#[cfg(test)]
#[path = "persistence_test.rs"]
mod persistence_test;

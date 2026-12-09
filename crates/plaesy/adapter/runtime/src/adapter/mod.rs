//! Execution adapter contract and a deterministic fake (spec R4).
//!
//! An adapter reports one terminal [`Outcome`] per run. A success must carry
//! non-empty evidence. [`check_conformance`] runs the rules every adapter must meet.

pub use plaesy_domain_workflow::task_run::ReconciliationOutcome;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Terminal outcome reported by an adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The run finished. Evidence identifies the produced artifact.
    Succeeded { evidence: String },
    /// The run failed with a reason.
    Failed { reason: String },
    /// The run exceeded its time budget.
    TimedOut,
    /// The run was cancelled before it finished.
    Cancelled,
}

/// Cooperative cancellation flag shared between the controller and an adapter.
#[derive(Debug, Clone, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    /// Creates an unset flag.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests cancellation.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Returns true once cancellation was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Stable identity of one provider-side operation.
///
/// The identity is supplied by the durable run boundary and must be reused for every
/// reconciliation attempt. It is deliberately independent of an adapter's transient process
/// or container identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OperationIdentity {
    /// Project scope of the operation.
    pub project_id: String,
    /// Stable run identifier across retries.
    pub run_id: String,
    /// Attempt that created the provider operation.
    pub attempt: u32,
    /// Request idempotency key for the protected operation.
    pub idempotency_key: String,
}

impl OperationIdentity {
    /// Creates a validated provider operation identity.
    ///
    /// # Errors
    ///
    /// Returns an error when a field is empty or contains a log delimiter.
    pub fn new(
        project_id: impl Into<String>,
        run_id: impl Into<String>,
        attempt: u32,
        idempotency_key: impl Into<String>,
    ) -> Result<Self, &'static str> {
        let identity = Self {
            project_id: project_id.into(),
            run_id: run_id.into(),
            attempt,
            idempotency_key: idempotency_key.into(),
        };
        if identity.attempt == 0
            || [
                &identity.project_id,
                &identity.run_id,
                &identity.idempotency_key,
            ]
            .iter()
            .any(|value| value.is_empty() || value.contains(['|', '\n', '\r']))
        {
            return Err("invalid provider operation identity");
        }
        Ok(identity)
    }
}

/// Contract every execution backend implements.
pub trait ExecutionAdapter {
    /// Stable backend name, reported in run records.
    fn name(&self) -> &str;

    /// Runs one task to a terminal outcome. Must observe `cancel` before reporting success.
    fn execute(&mut self, task_id: &str, cancel: &CancelFlag) -> Outcome;

    /// Reconciles a provider operation after an ambiguous external outcome.
    ///
    /// The default is fail-closed: an adapter must not infer success without a durable provider
    /// record. Repeated calls with the same identity are expected to return the same result.
    fn reconcile(&mut self, _operation: &OperationIdentity) -> ReconciliationOutcome {
        ReconciliationOutcome::Unresolved {
            reason: format!("{}: provider operation record unavailable", self.name()),
        }
    }
}

/// Scripted behavior of [`FakeAdapter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Script {
    /// Succeed with the given evidence.
    Succeed(String),
    /// Fail with the given reason.
    Fail(String),
    /// Report a timeout.
    Timeout,
    /// Cancel the run and report it.
    Cancel,
}

/// Deterministic adapter for tests and simulations. Makes no external calls.
#[derive(Debug, Clone)]
pub struct FakeAdapter {
    script: Script,
    reconciliations: HashMap<OperationIdentity, ReconciliationOutcome>,
}

impl FakeAdapter {
    /// Creates a fake that follows `script`.
    #[must_use]
    pub fn new(script: Script) -> Self {
        Self {
            script,
            reconciliations: HashMap::new(),
        }
    }

    /// Adds a terminal provider record that reconciliation can prove.
    #[must_use]
    pub fn with_reconciliation(
        mut self,
        operation: OperationIdentity,
        outcome: ReconciliationOutcome,
    ) -> Self {
        self.reconciliations.insert(operation, outcome);
        self
    }
}

impl ExecutionAdapter for FakeAdapter {
    fn name(&self) -> &str {
        "fake"
    }

    fn execute(&mut self, _task_id: &str, cancel: &CancelFlag) -> Outcome {
        if cancel.is_cancelled() {
            return Outcome::Cancelled;
        }
        match &self.script {
            Script::Succeed(evidence) => Outcome::Succeeded {
                evidence: evidence.clone(),
            },
            Script::Fail(reason) => Outcome::Failed {
                reason: reason.clone(),
            },
            Script::Timeout => Outcome::TimedOut,
            Script::Cancel => {
                cancel.cancel();
                Outcome::Cancelled
            }
        }
    }

    fn reconcile(&mut self, operation: &OperationIdentity) -> ReconciliationOutcome {
        self.reconciliations
            .get(operation)
            .cloned()
            .unwrap_or(ReconciliationOutcome::Unresolved {
                reason: "provider operation record unavailable".to_owned(),
            })
    }
}

/// Returns the conformance violations of one outcome. Empty when conforming.
#[must_use]
pub fn outcome_violations(outcome: &Outcome) -> Vec<String> {
    match outcome {
        Outcome::Succeeded { evidence } if evidence.trim().is_empty() => {
            vec!["succeeded without evidence".to_owned()]
        }
        Outcome::Failed { reason } if reason.trim().is_empty() => {
            vec!["failed without a reason".to_owned()]
        }
        _ => Vec::new(),
    }
}

/// Runs the conformance rules against an adapter with a fresh cancel flag.
/// Returns all violations found. Empty when the adapter conforms.
pub fn check_conformance(adapter: &mut dyn ExecutionAdapter) -> Vec<String> {
    let outcome = adapter.execute("conformance-probe", &CancelFlag::new());
    outcome_violations(&outcome)
}

#[cfg(test)]
#[path = "adapter_test.rs"]
mod adapter_test;

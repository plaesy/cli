//! File-backed run log (adapter). Implements the `RunSink` port of `plaesy-domain-workflow`.

pub mod authz_audit;
pub mod execution;
pub mod file;

pub use authz_audit::AuthzAuditLog;
pub use execution::DevelopmentRunExecutor;
pub use file::{checksum, RunLog};
pub use plaesy_domain_workflow::runstore::{Recovered, RunLogError, RunSink};

#[cfg(test)]
#[path = "audit_test.rs"]
mod audit_test;

#[cfg(test)]
#[path = "authz_audit_test.rs"]
mod authz_audit_test;

#[cfg(test)]
#[path = "run_owner_test.rs"]
mod run_owner_test;

#[cfg(test)]
#[path = "restore_drill_test.rs"]
mod restore_drill_test;

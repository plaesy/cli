//! File-backed run log (adapter). Implements the `RunSink` port of `plaesy-domain-workflow`.

pub mod file;

pub use file::{checksum, RunLog};
pub use plaesy_domain_workflow::runstore::{Recovered, RunLogError, RunSink};

#[cfg(test)]
#[path = "audit_test.rs"]
mod audit_test;

#[cfg(test)]
#[path = "restore_drill_test.rs"]
mod restore_drill_test;

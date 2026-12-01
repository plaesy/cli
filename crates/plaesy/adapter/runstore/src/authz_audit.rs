//! Durable log of authorization decisions (FTR-AUTHZ-002, spec R5, threat model T3).
//!
//! Each decision from `plaesy_domain_identity::authz` is stored as one entry of the existing
//! audit trail: the same 6-field layout and the same `AuditTrail<RunLog>` storage that the
//! approvals log uses. The layout is unchanged, so no migration is needed.
//!
//! The domain supplies no clock. The caller passes `at` (unix seconds) with each decision.

use crate::file::RunLog;
use plaesy_domain_identity::authz::AuditEvent;
use plaesy_domain_workflow::runstore::audit::{
    AuditError, AuditListing, AuditQuery, AuditRecord, AuditTrail,
};
use std::io;
use std::path::{Path, PathBuf};

/// Durable authorization decision log, stored in one file.
#[derive(Debug, Clone)]
pub struct AuthzAuditLog {
    trail: AuditTrail<RunLog>,
}

impl AuthzAuditLog {
    /// Opens the log at `path`. The file is created on first append.
    #[must_use]
    pub fn open(path: impl Into<PathBuf>) -> Self {
        Self {
            trail: AuditTrail::new(RunLog::open(path)),
        }
    }

    /// Opens the project's audit log, `<root>/.plaesy/audit.log`. This is the file that the
    /// approvals audit writes and that `plaesy audit` lists by default. Creates `.plaesy`.
    ///
    /// # Errors
    ///
    /// Returns the I/O error when `.plaesy` cannot be created.
    pub fn in_project(root: &Path) -> io::Result<Self> {
        let dir = root.join(".plaesy");
        std::fs::create_dir_all(&dir)?;
        Ok(Self::open(dir.join("audit.log")))
    }

    /// Appends one decision and syncs it to disk before returning.
    ///
    /// A reason is stored as an empty field when the decision was allowed.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError`] when a field contains `|` or a newline, or when the write fails.
    pub fn append(&self, at: u64, event: &AuditEvent) -> Result<(), AuditError> {
        self.trail.append(&AuditRecord {
            at,
            principal: event.principal.clone(),
            project: event.project.clone(),
            action: event.action.clone(),
            allowed: event.allowed,
            reason: event.reason.unwrap_or("").to_owned(),
        })
    }

    /// Lists stored decisions, newest first, filtered by `query`.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError`] when the log is corrupt or a record does not parse.
    pub fn list(&self, query: &AuditQuery) -> Result<AuditListing, AuditError> {
        self.trail.list(query)
    }
}

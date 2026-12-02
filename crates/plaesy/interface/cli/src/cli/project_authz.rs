//! Project identity and authorization for `plaesy run` and `plaesy principal` (spec section 12).
//!
//! Principals and their roles live in `<root>/.plaesy/identity.json`. Each decision is appended
//! to `<root>/.plaesy/audit.log`, the file `plaesy audit list` reads. The caller is given with
//! `--principal` or `PLAESY_PRINCIPAL`. On this machine it is self-declared, not authenticated.
//! That is the open-mode trust of threat T13.

use plaesy_adapter_runstore::AuthzAuditLog;
use plaesy_domain_identity::authz::{check, Action, AuditEvent, AuditLog, Denial};
use plaesy_domain_identity::identity::{IdentityStore, PrincipalId, ProjectId};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Environment variable with the caller's principal id.
pub const PRINCIPAL_ENV: &str = "PLAESY_PRINCIPAL";

/// The project id is the project root folder name, as in `plaesy approvals`.
#[must_use]
pub fn project_id(root: &Path) -> ProjectId {
    let name = root.file_name().map_or_else(
        || "project".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    ProjectId::new(name)
}

fn identity_path(root: &Path) -> PathBuf {
    root.join(".plaesy").join("identity.json")
}

/// Loads the project's principals. A missing file is an empty store.
///
/// # Errors
///
/// Returns the I/O error, or the parse error when the file is not valid identity JSON.
pub fn load_store(root: &Path) -> Result<IdentityStore, Box<dyn Error>> {
    match std::fs::read_to_string(identity_path(root)) {
        Ok(text) => Ok(IdentityStore::from_json(&text)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(IdentityStore::new()),
        Err(error) => Err(error.into()),
    }
}

/// Writes the project's principals through a temporary file and a rename.
///
/// # Errors
///
/// Returns the I/O or serialization error.
pub fn save_store(root: &Path, store: &IdentityStore) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(root.join(".plaesy"))?;
    let path = identity_path(root);
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, store.to_json()?)?;
    std::fs::rename(temp, path)?;
    Ok(())
}

/// The caller's principal id: `--principal` first, then `PLAESY_PRINCIPAL`.
///
/// # Errors
///
/// Returns an error when neither is set, or the id is blank or contains `|` or a newline.
pub fn caller(flag: Option<&str>) -> Result<String, Box<dyn Error>> {
    let id = flag
        .map(str::to_owned)
        .or_else(|| std::env::var(PRINCIPAL_ENV).ok())
        .ok_or("no principal: pass --principal or set PLAESY_PRINCIPAL")?;
    validate_id("principal", &id)?;
    Ok(id)
}

/// Rejects empty ids and ids with `|` or a newline. Those would break the run and audit layouts.
///
/// # Errors
///
/// Returns an error describing the rejected field.
pub fn validate_id(kind: &str, id: &str) -> Result<(), Box<dyn Error>> {
    if id.trim().is_empty() || id.contains(['|', '\n']) {
        return Err(format!("{kind} must be non-empty and contain no `|` or newline").into());
    }
    Ok(())
}

/// The error for a denied action, with its stable reason.
#[must_use]
pub fn denied(denial: Denial) -> Box<dyn Error> {
    format!("denied: {}", denial.reason()).into()
}

fn now_secs() -> Result<u64, Box<dyn Error>> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

/// Appends one decision to the project's audit log.
///
/// # Errors
///
/// Returns the clock or audit-log error.
pub fn record(root: &Path, event: &AuditEvent) -> Result<(), Box<dyn Error>> {
    AuthzAuditLog::in_project(root)?.append(now_secs()?, event)?;
    Ok(())
}

/// Decides `action` for `caller`, records the decision, and returns it. The outer `Result`
/// reports storage failures; the inner one is the decision.
///
/// # Errors
///
/// Returns the audit-log error when the decision cannot be recorded.
pub fn authorize(
    root: &Path,
    store: &IdentityStore,
    caller: &str,
    action: &Action,
) -> Result<Result<(), Denial>, Box<dyn Error>> {
    let mut memory = AuditLog::new();
    let decision = check(
        store,
        &mut memory,
        &PrincipalId::new(caller),
        &project_id(root),
        action,
    );
    for event in memory.events() {
        record(root, event)?;
    }
    Ok(decision)
}

//! Authorization decisions for agent actions (spec R5, VS-04, VS-05, VS-14).
//!
//! Every decision is recorded in an [`AuditLog`], whether it allows or denies.

use crate::identity::{IdentityStore, PrincipalId, ProjectId, Role};

pub mod export;

/// An action a principal may attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Submit a task to the controller.
    Submit,
    /// Start a queued run. `run_owner` is the principal that submitted the run.
    Start { run_owner: PrincipalId },
    /// Request use of a tool. Needs a grant for that tool.
    ToolRequest { tool: String },
    /// Send a message to another principal in the same project.
    MessageSend,
    /// Cancel a run. `run_owner` is the principal that submitted the run.
    Cancel { run_owner: PrincipalId },
    /// Queue a new run of the same task after a run ended in failure, timeout, or cancellation.
    /// `target` is `task/run` of the run being retried, for the audit label.
    Retry {
        run_owner: PrincipalId,
        target: String,
    },
    /// Recover a run left running or interrupted. `target` is `task/run` of that run.
    Recover {
        run_owner: PrincipalId,
        target: String,
    },
    /// Add a principal or change a principal's role. Only the owner role may do this.
    ManageRoles,
}

impl Action {
    /// Short stable label for audit records.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Submit => "submit".to_owned(),
            Self::Start { .. } => "start".to_owned(),
            Self::ToolRequest { tool } => format!("tool:{tool}"),
            Self::MessageSend => "message_send".to_owned(),
            Self::Cancel { .. } => "cancel".to_owned(),
            Self::Retry { target, .. } => format!("retry:{target}"),
            Self::Recover { target, .. } => format!("recover:{target}"),
            Self::ManageRoles => "manage_roles".to_owned(),
        }
    }
}

/// Why an action was denied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Denial {
    /// The principal is not registered.
    UnknownPrincipal,
    /// The principal belongs to another project.
    WrongProject,
    /// The tool was never granted to the principal.
    NoGrant,
    /// The tool grant was revoked.
    GrantRevoked,
    /// The principal is neither the run owner nor an owner or operator of the project.
    NotRunOwner,
    /// The principal does not hold the owner role.
    NotOwner,
}

impl Denial {
    /// Stable reason string for run records and audit.
    #[must_use]
    pub fn reason(&self) -> &'static str {
        match self {
            Self::UnknownPrincipal => "unknown_principal",
            Self::WrongProject => "wrong_project",
            Self::NoGrant => "no_grant",
            Self::GrantRevoked => "grant_revoked",
            Self::NotRunOwner => "not_run_owner",
            Self::NotOwner => "not_owner",
        }
    }
}

/// One recorded decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEvent {
    /// Principal that attempted the action.
    pub principal: String,
    /// Project the action targeted.
    pub project: String,
    /// Action label.
    pub action: String,
    /// True when the action was allowed.
    pub allowed: bool,
    /// Denial reason when not allowed.
    pub reason: Option<&'static str>,
}

/// Append-only record of authorization decisions.
#[derive(Debug, Default)]
pub struct AuditLog {
    events: Vec<AuditEvent>,
}

impl AuditLog {
    /// Creates an empty log.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns all recorded events in order.
    #[must_use]
    pub fn events(&self) -> &[AuditEvent] {
        &self.events
    }
}

/// Decides one action and records the decision.
///
/// # Errors
///
/// Returns the [`Denial`] when the action is not allowed. The denial is still recorded.
pub fn check(
    store: &IdentityStore,
    log: &mut AuditLog,
    principal: &PrincipalId,
    project: &ProjectId,
    action: &Action,
) -> Result<(), Denial> {
    let decision = decide(store, principal, project, action);
    log.events.push(AuditEvent {
        principal: principal.as_str().to_owned(),
        project: project.as_str().to_owned(),
        action: action.label(),
        allowed: decision.is_ok(),
        reason: decision.as_ref().err().map(Denial::reason),
    });
    decision
}

fn decide(
    store: &IdentityStore,
    principal: &PrincipalId,
    project: &ProjectId,
    action: &Action,
) -> Result<(), Denial> {
    let record = store.get(principal).ok_or(Denial::UnknownPrincipal)?;
    if record.project() != project {
        return Err(Denial::WrongProject);
    }
    match action {
        Action::ToolRequest { tool } => {
            if record.has_grant(tool) {
                Ok(())
            } else if record.was_revoked(tool) {
                Err(Denial::GrantRevoked)
            } else {
                Err(Denial::NoGrant)
            }
        }
        Action::Start { run_owner }
        | Action::Cancel { run_owner }
        | Action::Retry { run_owner, .. }
        | Action::Recover { run_owner, .. } => {
            // An owner or operator controls every run in the project. Anyone else controls only
            // the runs they submitted. A run with no recorded owner has an empty owner id, which
            // matches no principal.
            let controls_all = matches!(record.role(), Some(Role::Owner | Role::Operator));
            let own_run = principal == run_owner && !run_owner.as_str().is_empty();
            if controls_all || own_run {
                Ok(())
            } else {
                Err(Denial::NotRunOwner)
            }
        }
        Action::ManageRoles => {
            if record.role() == Some(Role::Owner) {
                Ok(())
            } else {
                Err(Denial::NotOwner)
            }
        }
        Action::Submit | Action::MessageSend => Ok(()),
    }
}

#[cfg(test)]
#[path = "authz_test.rs"]
mod authz_test;

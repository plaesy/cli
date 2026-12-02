//! `plaesy principal`: register principals in a project and set their roles (spec section 12.1).
//!
//! Only the owner role may change roles. Bootstrap: while a project has no owner, `add --role
//! owner` is allowed without an owner caller, and the bootstrap is recorded in the audit log.

use super::{common::find_root, project_authz as pa, CliResult};
use clap::{Args as ClapArgs, Subcommand};
use plaesy_domain_identity::authz::{Action, AuditEvent};
use plaesy_domain_identity::identity::{PrincipalId, Role};
use std::path::Path;

#[derive(Debug, ClapArgs)]
#[command(arg_required_else_help = true)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Register a principal in this project with a role: owner, operator, or none.
    Add {
        /// Principal id.
        id: String,
        /// Role: owner, operator, or none.
        #[arg(long)]
        role: String,
        /// Caller principal. Defaults to `PLAESY_PRINCIPAL`.
        #[arg(long)]
        principal: Option<String>,
    },
    /// Change the role of a registered principal.
    SetRole {
        /// Principal id.
        id: String,
        /// Role: owner, operator, or none.
        #[arg(long)]
        role: String,
        /// Caller principal. Defaults to `PLAESY_PRINCIPAL`.
        #[arg(long)]
        principal: Option<String>,
    },
}

/// Runs the principal command in the project found from the working directory.
///
/// # Errors
///
/// Returns the error of the command: no project, a denied action, or an unknown principal.
pub fn run(args: &Args) -> CliResult {
    let root = find_root()?;
    match &args.command {
        Command::Add {
            id,
            role,
            principal,
        } => add_at(&root, id, role, principal.as_deref()),
        Command::SetRole {
            id,
            role,
            principal,
        } => set_role_at(&root, id, role, principal.as_deref()),
    }
}

/// Parses `owner`, `operator`, or `none`. `none` means no role.
///
/// # Errors
///
/// Returns an error naming the accepted values for any other text.
pub fn parse_role(text: &str) -> Result<Option<Role>, Box<dyn std::error::Error>> {
    if text == "none" {
        return Ok(None);
    }
    Role::parse(text)
        .map(Some)
        .ok_or_else(|| format!("role must be owner, operator, or none, not {text}").into())
}

/// Registers a principal. Adding an owner to a project without one is the bootstrap.
///
/// # Errors
///
/// Returns an error for an invalid id or role, a denied add, or an id already registered.
pub fn add_at(root: &Path, id: &str, role: &str, principal: Option<&str>) -> CliResult {
    pa::validate_id("principal", id)?;
    let role = parse_role(role)?;
    let caller = pa::caller(principal)?;
    let mut store = pa::load_store(root)?;
    let project = pa::project_id(root);
    if role == Some(Role::Owner) && !store.has_owner(&project) {
        pa::record(
            root,
            &AuditEvent {
                principal: caller.clone(),
                project: project.as_str().to_owned(),
                action: Action::ManageRoles.label(),
                allowed: true,
                reason: None,
            },
        )?;
    } else {
        pa::authorize(root, &store, &caller, &Action::ManageRoles)?.map_err(pa::denied)?;
    }
    let target = PrincipalId::new(id);
    store.register(target.clone(), project)?;
    store.set_role(&target, role)?;
    pa::save_store(root, &store)?;
    println!("principal={id} role={}", role_label(role));
    Ok(())
}

/// Changes the role of a registered principal. Only an owner may do this.
///
/// # Errors
///
/// Returns an error for an invalid role, a denied change, or an unknown principal.
pub fn set_role_at(root: &Path, id: &str, role: &str, principal: Option<&str>) -> CliResult {
    let role = parse_role(role)?;
    let caller = pa::caller(principal)?;
    let mut store = pa::load_store(root)?;
    pa::authorize(root, &store, &caller, &Action::ManageRoles)?.map_err(pa::denied)?;
    store.set_role(&PrincipalId::new(id), role)?;
    pa::save_store(root, &store)?;
    println!("principal={id} role={}", role_label(role));
    Ok(())
}

fn role_label(role: Option<Role>) -> &'static str {
    role.map_or("none", Role::as_str)
}

#[cfg(test)]
#[path = "principal_test.rs"]
mod principal_test;

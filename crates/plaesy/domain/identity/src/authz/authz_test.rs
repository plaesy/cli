use super::*;
use crate::identity::Role;

fn setup() -> (IdentityStore, PrincipalId) {
    let mut store = IdentityStore::new();
    let id = PrincipalId::new("agent-1");
    store
        .register(id.clone(), ProjectId::new("project-a"))
        .unwrap();
    (store, id)
}

/// Registers `id` in project-a with `role` and returns the store.
fn store_with_role(id: &str, role: Option<Role>) -> IdentityStore {
    let mut store = IdentityStore::new();
    let id = PrincipalId::new(id);
    store
        .register(id.clone(), ProjectId::new("project-a"))
        .unwrap();
    store.set_role(&id, role).unwrap();
    store
}

fn start(owner: &str) -> Action {
    Action::Start {
        run_owner: PrincipalId::new(owner),
    }
}

fn cancel(owner: &str) -> Action {
    Action::Cancel {
        run_owner: PrincipalId::new(owner),
    }
}

#[test]
fn identity_policy_denies_tool_without_grant_and_audits_it() {
    let (store, id) = setup();
    let mut log = AuditLog::new();
    let action = Action::ToolRequest {
        tool: "shell".into(),
    };
    let result = check(&store, &mut log, &id, &ProjectId::new("project-a"), &action);
    assert_eq!(result, Err(Denial::NoGrant));
    assert_eq!(log.events().len(), 1);
    assert!(!log.events()[0].allowed);
    assert_eq!(log.events()[0].reason, Some("no_grant"));
}

#[test]
fn identity_policy_granted_tool_is_allowed_and_audited() {
    let (mut store, id) = setup();
    let mut log = AuditLog::new();
    store.grant(&id, "shell").unwrap();
    let action = Action::ToolRequest {
        tool: "shell".into(),
    };
    let result = check(&store, &mut log, &id, &ProjectId::new("project-a"), &action);
    assert_eq!(result, Ok(()));
    assert_eq!(log.events().len(), 1);
    assert!(log.events()[0].allowed);
    assert_eq!(log.events()[0].reason, None);
    assert_eq!(log.events()[0].action, "tool:shell");
}

#[test]
fn identity_policy_revoked_grant_is_denied_on_next_action() {
    let (mut store, id) = setup();
    let mut log = AuditLog::new();
    let project = ProjectId::new("project-a");
    let action = Action::ToolRequest {
        tool: "shell".into(),
    };
    store.grant(&id, "shell").unwrap();
    assert_eq!(check(&store, &mut log, &id, &project, &action), Ok(()));
    store.revoke(&id, "shell").unwrap();
    assert_eq!(
        check(&store, &mut log, &id, &project, &action),
        Err(Denial::GrantRevoked)
    );
    assert_eq!(log.events().last().unwrap().reason, Some("grant_revoked"));
}

#[test]
fn identity_policy_other_project_cannot_act_on_this_project() {
    let (store, id) = setup();
    let mut log = AuditLog::new();
    let result = check(
        &store,
        &mut log,
        &id,
        &ProjectId::new("project-b"),
        &Action::MessageSend,
    );
    assert_eq!(result, Err(Denial::WrongProject));
}

#[test]
fn identity_policy_owner_starts_and_cancels_another_principals_run() {
    let store = store_with_role("boss", Some(Role::Owner));
    let mut log = AuditLog::new();
    let project = ProjectId::new("project-a");
    let boss = PrincipalId::new("boss");
    assert_eq!(
        check(&store, &mut log, &boss, &project, &start("agent-1")),
        Ok(())
    );
    assert_eq!(
        check(&store, &mut log, &boss, &project, &cancel("agent-1")),
        Ok(())
    );
    assert!(log.events().iter().all(|event| event.allowed));
}

#[test]
fn identity_policy_operator_starts_and_cancels_another_principals_run() {
    let store = store_with_role("ops", Some(Role::Operator));
    let mut log = AuditLog::new();
    let project = ProjectId::new("project-a");
    let ops = PrincipalId::new("ops");
    assert_eq!(
        check(&store, &mut log, &ops, &project, &start("agent-1")),
        Ok(())
    );
    assert_eq!(
        check(&store, &mut log, &ops, &project, &cancel("agent-1")),
        Ok(())
    );
}

#[test]
fn identity_policy_principal_without_role_controls_only_its_own_run() {
    let (store, id) = setup();
    let mut log = AuditLog::new();
    let project = ProjectId::new("project-a");
    assert_eq!(
        check(&store, &mut log, &id, &project, &start("agent-1")),
        Ok(())
    );
    assert_eq!(
        check(&store, &mut log, &id, &project, &cancel("agent-1")),
        Ok(())
    );
    assert_eq!(
        check(&store, &mut log, &id, &project, &start("agent-2")),
        Err(Denial::NotRunOwner)
    );
    assert_eq!(
        check(&store, &mut log, &id, &project, &cancel("agent-2")),
        Err(Denial::NotRunOwner)
    );
    assert_eq!(log.events().last().unwrap().reason, Some("not_run_owner"));
}

#[test]
fn identity_policy_legacy_run_without_owner_needs_a_role() {
    // A run written before owners were recorded has an empty owner id.
    let (store, id) = setup();
    let mut log = AuditLog::new();
    let project = ProjectId::new("project-a");
    assert_eq!(
        check(&store, &mut log, &id, &project, &start("")),
        Err(Denial::NotRunOwner)
    );
    let ops = store_with_role("ops", Some(Role::Operator));
    assert_eq!(
        check(
            &ops,
            &mut log,
            &PrincipalId::new("ops"),
            &project,
            &start("")
        ),
        Ok(())
    );
}

#[test]
fn identity_policy_owner_manages_roles_operator_does_not() {
    let owner = store_with_role("boss", Some(Role::Owner));
    let operator = store_with_role("ops", Some(Role::Operator));
    let none = store_with_role("agent-1", None);
    let project = ProjectId::new("project-a");
    let mut log = AuditLog::new();
    assert_eq!(
        check(
            &owner,
            &mut log,
            &PrincipalId::new("boss"),
            &project,
            &Action::ManageRoles
        ),
        Ok(())
    );
    assert_eq!(
        check(
            &operator,
            &mut log,
            &PrincipalId::new("ops"),
            &project,
            &Action::ManageRoles
        ),
        Err(Denial::NotOwner)
    );
    assert_eq!(
        check(
            &none,
            &mut log,
            &PrincipalId::new("agent-1"),
            &project,
            &Action::ManageRoles
        ),
        Err(Denial::NotOwner)
    );
    assert_eq!(log.events().last().unwrap().reason, Some("not_owner"));
}

#[test]
fn identity_policy_owner_of_other_project_cannot_control_this_projects_runs() {
    let store = store_with_role("boss", Some(Role::Owner));
    let mut log = AuditLog::new();
    let boss = PrincipalId::new("boss");
    let other = ProjectId::new("project-b");
    assert_eq!(
        check(&store, &mut log, &boss, &other, &start("agent-1")),
        Err(Denial::WrongProject)
    );
    assert_eq!(
        check(&store, &mut log, &boss, &other, &cancel("agent-1")),
        Err(Denial::WrongProject)
    );
    assert_eq!(
        check(&store, &mut log, &boss, &other, &Action::ManageRoles),
        Err(Denial::WrongProject)
    );
    assert!(log.events().iter().all(|event| !event.allowed));
}

#[test]
fn identity_policy_unknown_principal_is_denied() {
    let store = IdentityStore::new();
    let mut log = AuditLog::new();
    let result = check(
        &store,
        &mut log,
        &PrincipalId::new("ghost"),
        &ProjectId::new("p"),
        &Action::Submit,
    );
    assert_eq!(result, Err(Denial::UnknownPrincipal));
}

#[test]
fn gap_ftr_authz_001_tool_request_is_decided_and_recorded() {
    let (store, id) = setup();
    let mut log = AuditLog::new();
    let project = ProjectId::new("project-a");
    let action = Action::ToolRequest {
        tool: "shell".into(),
    };
    assert_eq!(
        check(&store, &mut log, &id, &project, &action),
        Err(Denial::NoGrant)
    );
    assert_eq!(log.events().len(), 1);
    assert_eq!(log.events()[0].action, "tool:shell");
    assert!(!log.events()[0].allowed);
}

#[test]
fn gap_ftr_authz_002_every_decision_is_kept_with_its_verdict() {
    let (mut store, id) = setup();
    store.grant(&id, "shell").unwrap();
    let project = ProjectId::new("project-a");
    let mut log = AuditLog::new();
    let shell = Action::ToolRequest {
        tool: "shell".into(),
    };
    let git = Action::ToolRequest { tool: "git".into() };
    assert_eq!(check(&store, &mut log, &id, &project, &shell), Ok(()));
    assert_eq!(
        check(&store, &mut log, &id, &project, &git),
        Err(Denial::NoGrant)
    );

    // Both decisions are kept, in order, with the verdict and reason the durable log stores.
    let events = log.events();
    assert_eq!(events.len(), 2);
    assert!(events[0].allowed);
    assert_eq!(events[0].reason, None);
    assert!(!events[1].allowed);
    assert_eq!(events[1].reason, Some("no_grant"));
}

#[test]
fn gap_ftr_authz_003_start_and_cancel_need_run_owner_or_role() {
    let mut store = IdentityStore::new();
    let project = ProjectId::new("project-a");
    let owner = PrincipalId::new("agent-1");
    let other = PrincipalId::new("agent-2");
    store.register(owner.clone(), project.clone()).unwrap();
    store.register(other.clone(), project.clone()).unwrap();
    let mut log = AuditLog::new();

    assert_eq!(
        check(&store, &mut log, &other, &project, &cancel("agent-1")),
        Err(Denial::NotRunOwner)
    );
    assert_eq!(
        check(&store, &mut log, &other, &project, &start("agent-1")),
        Err(Denial::NotRunOwner)
    );
    assert_eq!(
        check(&store, &mut log, &owner, &project, &cancel("agent-1")),
        Ok(())
    );
}

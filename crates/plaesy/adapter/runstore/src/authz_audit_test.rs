use super::*;
use plaesy_domain_identity::authz::{check, Action, AuditEvent, AuditLog};
use plaesy_domain_identity::identity::{IdentityStore, PrincipalId, ProjectId};
use plaesy_domain_workflow::runstore::audit::{AuditQuery, AuditTrail};

fn store_with_shell_grant() -> IdentityStore {
    let mut store = IdentityStore::new();
    let id = PrincipalId::new("agent-1");
    store
        .register(id.clone(), ProjectId::new("project-a"))
        .unwrap();
    store.grant(&id, "shell").unwrap();
    store
}

/// Decides one action with the domain policy and returns the newest recorded event.
fn decide_and_take(
    store: &IdentityStore,
    log: &mut AuditLog,
    project: &str,
    action: &Action,
) -> AuditEvent {
    let _ = check(
        store,
        log,
        &PrincipalId::new("agent-1"),
        &ProjectId::new(project),
        action,
    );
    log.events().last().unwrap().clone()
}

#[test]
fn authz_audit_allow_decision_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("audit.log");
    let store = store_with_shell_grant();
    let mut memory = AuditLog::new();
    let allowed = decide_and_take(
        &store,
        &mut memory,
        "project-a",
        &Action::ToolRequest {
            tool: "shell".into(),
        },
    );
    assert!(allowed.allowed);

    AuthzAuditLog::open(&path).append(100, &allowed).unwrap();
    // A new handle on the same path stands in for a process restart.
    let listing = AuthzAuditLog::open(&path)
        .list(&AuditQuery::default())
        .unwrap();

    assert!(!listing.torn_tail);
    assert_eq!(listing.entries.len(), 1);
    let entry = &listing.entries[0];
    assert_eq!(entry.at, 100);
    assert_eq!(entry.principal, "agent-1");
    assert_eq!(entry.project, "project-a");
    assert_eq!(entry.action, "tool:shell");
    assert!(entry.allowed);
    assert_eq!(entry.reason, "");
}

#[test]
fn authz_audit_deny_decisions_survive_restart_with_reason() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("audit.log");
    let store = store_with_shell_grant();
    let mut memory = AuditLog::new();
    let no_grant = decide_and_take(
        &store,
        &mut memory,
        "project-a",
        &Action::ToolRequest { tool: "net".into() },
    );
    let wrong_project = decide_and_take(
        &store,
        &mut memory,
        "project-b",
        &Action::Cancel {
            run_owner: PrincipalId::new("agent-1"),
        },
    );
    assert!(!no_grant.allowed);
    assert!(!wrong_project.allowed);

    let log = AuthzAuditLog::open(&path);
    log.append(200, &no_grant).unwrap();
    log.append(300, &wrong_project).unwrap();

    let listing = AuthzAuditLog::open(&path)
        .list(&AuditQuery::default())
        .unwrap();
    // Newest first.
    assert_eq!(listing.entries.len(), 2);
    let newest = &listing.entries[0];
    assert_eq!(newest.at, 300);
    assert_eq!(newest.action, "cancel");
    assert_eq!(newest.project, "project-b");
    assert!(!newest.allowed);
    assert_eq!(newest.reason, "wrong_project");
    let older = &listing.entries[1];
    assert_eq!(older.action, "tool:net");
    assert!(!older.allowed);
    assert_eq!(older.reason, "no_grant");
}

#[test]
fn authz_audit_filter_by_action_keeps_only_matching_verdicts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("audit.log");
    let store = store_with_shell_grant();
    let mut memory = AuditLog::new();
    let allowed = decide_and_take(
        &store,
        &mut memory,
        "project-a",
        &Action::ToolRequest {
            tool: "shell".into(),
        },
    );
    assert!(allowed.allowed);
    // Same action label, later denial after a revocation: only the verdict differs.
    let revoked = AuditEvent {
        allowed: false,
        reason: Some("grant_revoked"),
        ..allowed.clone()
    };

    let log = AuthzAuditLog::open(&path);
    log.append(1, &allowed).unwrap();
    log.append(2, &revoked).unwrap();

    let query = AuditQuery {
        action: Some("tool:shell".into()),
        ..AuditQuery::default()
    };
    let listing = log.list(&query).unwrap();
    assert_eq!(listing.entries.len(), 2);
    assert!(!listing.entries[0].allowed);
    assert_eq!(listing.entries[0].reason, "grant_revoked");
    assert!(listing.entries[1].allowed);
}

#[test]
fn authz_audit_in_project_writes_the_file_plaesy_audit_lists() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = store_with_shell_grant();
    let mut memory = AuditLog::new();
    let started = decide_and_take(
        &store,
        &mut memory,
        "project-a",
        &Action::Start {
            run_owner: PrincipalId::new("agent-1"),
        },
    );
    assert!(started.allowed);

    AuthzAuditLog::in_project(root)
        .unwrap()
        .append(400, &started)
        .unwrap();
    // `plaesy audit` reads `<root>/.plaesy/audit.log` by default (cli/audit.rs).
    let listed = AuditTrail::new(RunLog::open(root.join(".plaesy").join("audit.log")))
        .list(&AuditQuery::default())
        .unwrap();
    assert_eq!(listed.entries.len(), 1);
    assert_eq!(listed.entries[0].action, "start");
    assert_eq!(listed.entries[0].at, 400);

    // Reopening the project log after a restart returns the same entry.
    let reopened = AuthzAuditLog::in_project(root)
        .unwrap()
        .list(&AuditQuery::default())
        .unwrap();
    assert_eq!(reopened.entries, listed.entries);
}

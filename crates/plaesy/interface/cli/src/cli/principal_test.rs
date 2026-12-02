use crate::cli::principal::{add_at, set_role_at};
use plaesy_adapter_runstore::AuthzAuditLog;
use plaesy_domain_identity::identity::Role;
use plaesy_domain_workflow::runstore::audit::AuditQuery;
use std::path::Path;

fn project_with_owner() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    add_at(dir.path(), "boss", "owner", Some("boss")).unwrap();
    dir
}

fn role_of(root: &Path, id: &str) -> Option<Role> {
    let text = std::fs::read_to_string(root.join(".plaesy").join("identity.json")).unwrap();
    let store = plaesy_domain_identity::identity::IdentityStore::from_json(&text).unwrap();
    store
        .get(&plaesy_domain_identity::identity::PrincipalId::new(id))
        .unwrap()
        .role()
}

#[test]
fn principal_bootstrap_adds_the_first_owner_and_records_it() {
    let dir = tempfile::tempdir().unwrap();
    add_at(dir.path(), "boss", "owner", Some("boss")).unwrap();
    assert_eq!(role_of(dir.path(), "boss"), Some(Role::Owner));
    let records = AuthzAuditLog::in_project(dir.path())
        .unwrap()
        .list(&AuditQuery::default())
        .unwrap()
        .entries;
    assert_eq!(records.len(), 1);
    assert!(records[0].allowed);
    assert_eq!(records[0].action, "manage_roles");
    assert_eq!(records[0].principal, "boss");
}

#[test]
fn principal_owner_adds_and_changes_roles() {
    let dir = project_with_owner();
    let root = dir.path();
    add_at(root, "ops", "operator", Some("boss")).unwrap();
    assert_eq!(role_of(root, "ops"), Some(Role::Operator));
    set_role_at(root, "ops", "none", Some("boss")).unwrap();
    assert_eq!(role_of(root, "ops"), None);
}

#[test]
fn principal_operator_cannot_add_or_change_roles() {
    let dir = project_with_owner();
    let root = dir.path();
    add_at(root, "ops", "operator", Some("boss")).unwrap();

    let add = add_at(root, "agent-1", "none", Some("ops")).unwrap_err();
    assert_eq!(add.to_string(), "denied: not_owner");
    let change = set_role_at(root, "ops", "owner", Some("ops")).unwrap_err();
    assert_eq!(change.to_string(), "denied: not_owner");

    // A denied change leaves the role as it was.
    assert_eq!(role_of(root, "ops"), Some(Role::Operator));
    assert!(add_at(root, "agent-1", "none", Some("ops")).is_err());
}

#[test]
fn principal_owner_role_is_not_granted_by_bootstrap_once_an_owner_exists() {
    let dir = project_with_owner();
    let root = dir.path();
    // The project has an owner, so the bootstrap does not apply to an unknown caller.
    let error = add_at(root, "second", "owner", Some("nobody")).unwrap_err();
    assert_eq!(error.to_string(), "denied: unknown_principal");
    let identity = std::fs::read_to_string(root.join(".plaesy").join("identity.json")).unwrap();
    assert!(
        !identity.contains("second"),
        "a denied add must not register"
    );
}

#[test]
fn principal_rejects_bad_roles_duplicates_and_unknown_targets() {
    let dir = project_with_owner();
    let root = dir.path();
    assert!(add_at(root, "ops", "boss", Some("boss")).is_err());
    add_at(root, "ops", "operator", Some("boss")).unwrap();
    assert!(add_at(root, "ops", "operator", Some("boss")).is_err());
    assert!(set_role_at(root, "ghost", "operator", Some("boss")).is_err());
}

#[test]
fn principal_bad_ids_are_refused() {
    let dir = project_with_owner();
    assert!(add_at(dir.path(), "a|b", "none", Some("boss")).is_err());
    assert!(add_at(dir.path(), "  ", "none", Some("boss")).is_err());
}

use super::*;

#[test]
fn identity_policy_store_survives_restart_via_json() {
    use super::*;
    let mut store = IdentityStore::new();
    let id = PrincipalId::new("agent-1");
    store.register(id.clone(), ProjectId::new("x")).unwrap();
    store.grant(&id, "shell").unwrap();
    store.revoke(&id, "shell").unwrap();
    let restored = IdentityStore::from_json(&store.to_json().unwrap()).unwrap();
    let principal = restored.get(&id).unwrap();
    assert!(!principal.has_grant("shell"));
    assert!(principal.was_revoked("shell"));
    assert_eq!(principal.project().as_str(), "x");
}

#[test]
fn identity_policy_grant_then_revoke_is_recorded() {
    let mut store = IdentityStore::new();
    let id = PrincipalId::new("agent-1");
    store.register(id.clone(), ProjectId::new("x")).unwrap();
    store.grant(&id, "shell").unwrap();
    assert!(store.get(&id).unwrap().has_grant("shell"));
    store.revoke(&id, "shell").unwrap();
    let principal = store.get(&id).unwrap();
    assert!(!principal.has_grant("shell"));
    assert!(principal.was_revoked("shell"));
}

#[test]
fn identity_policy_duplicate_and_unknown_are_errors() {
    let mut store = IdentityStore::new();
    let id = PrincipalId::new("agent-1");
    store.register(id.clone(), ProjectId::new("x")).unwrap();
    assert!(matches!(
        store.register(id.clone(), ProjectId::new("x")),
        Err(IdentityError::Duplicate(_))
    ));
    assert!(matches!(
        store.grant(&PrincipalId::new("nobody"), "shell"),
        Err(IdentityError::Unknown(_))
    ));
}

#[test]
fn identity_policy_set_role_persists_through_json() {
    let mut store = IdentityStore::new();
    let id = PrincipalId::new("ops");
    store.register(id.clone(), ProjectId::new("x")).unwrap();
    assert_eq!(store.get(&id).unwrap().role(), None);
    store.set_role(&id, Some(Role::Operator)).unwrap();
    assert!(!store.has_owner(&ProjectId::new("x")));
    store
        .set_role(&PrincipalId::new("boss"), Some(Role::Owner))
        .unwrap_err();
    let restored = IdentityStore::from_json(&store.to_json().unwrap()).unwrap();
    assert_eq!(restored.get(&id).unwrap().role(), Some(Role::Operator));
}

#[test]
fn identity_policy_store_without_role_key_reads_as_no_role() {
    // A store written before roles existed has no `role` key on its principals.
    let legacy = r#"{"principals":{"agent-1":{"project":"x","grants":[],"revoked":[]}}}"#;
    let store = IdentityStore::from_json(legacy).unwrap();
    let principal = store.get(&PrincipalId::new("agent-1")).unwrap();
    assert_eq!(principal.role(), None);
    assert_eq!(principal.project().as_str(), "x");
}

#[test]
fn identity_policy_has_owner_is_scoped_to_the_project() {
    let mut store = IdentityStore::new();
    let boss = PrincipalId::new("boss");
    store.register(boss.clone(), ProjectId::new("x")).unwrap();
    store.set_role(&boss, Some(Role::Owner)).unwrap();
    assert!(store.has_owner(&ProjectId::new("x")));
    assert!(!store.has_owner(&ProjectId::new("y")));
}

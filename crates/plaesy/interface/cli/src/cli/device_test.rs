use super::*;
use plaesy_domain_identity::devices::{authenticate, AuthError, DEFAULT_TOKEN_TTL_SECS};

const NOW: u64 = 1_000_000;

#[test]
fn bad_scope_is_refused_before_the_database_is_touched() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = dir.path().join("tidak-dibuat.sqlite");
    let result = issue_pairing(&db, &["alpha:read".to_owned()], NOW);
    assert!(result.is_err());
    assert!(!db.exists());
}

#[test]
fn pairing_exchange_then_revoke_stops_the_token() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = dir.path().join("server.sqlite");

    let code = issue_pairing(&db, &["prj_alpha:read,write".to_owned()], NOW).expect("pair");
    assert!(code.starts_with(devices::PAIRING_PREFIX));

    let token = exchange_code(&db, &code, NOW + 1).expect("exchange");
    assert!(token.starts_with(devices::TOKEN_PREFIX));
    assert!(
        exchange_code(&db, &code, NOW + 2).is_err(),
        "code is single use"
    );

    let store = SqliteStore::open(&db).expect("open");
    let listed = store.list_devices().expect("list");
    assert_eq!(listed.len(), 1);
    let device = &listed[0];
    assert_eq!(authenticate(device, &token, NOW + 3), Ok(()));
    assert_eq!(status(device, NOW + 3), "aktif");
    assert_eq!(
        status(device, NOW + 1 + DEFAULT_TOKEN_TTL_SECS),
        "kedaluwarsa"
    );

    revoke(&db, &device.id, NOW + 4).expect("revoke");
    let store = SqliteStore::open(&db).expect("reopen");
    let revoked = store.get_device(&device.id).expect("get").expect("exists");
    assert_eq!(
        authenticate(&revoked, &token, NOW + 5),
        Err(AuthError::Revoked)
    );
    assert_eq!(status(&revoked, NOW + 5), "dicabut");
}

#[test]
fn rotate_prints_a_new_token_and_keeps_the_old_one_for_the_grace_window() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = dir.path().join("server.sqlite");
    let code = issue_pairing(&db, &["prj_alpha:read".to_owned()], NOW).expect("pair");
    let old = exchange_code(&db, &code, NOW + 1).expect("exchange");

    let id = SqliteStore::open(&db)
        .expect("open")
        .list_devices()
        .expect("list")[0]
        .id
        .clone();
    let new = rotate(&db, &id, NOW + 2).expect("rotate");
    assert_ne!(old, new);

    let store = SqliteStore::open(&db).expect("open");
    let device = store.get_device(&id).expect("get").expect("exists");
    assert_eq!(authenticate(&device, &new, NOW + 3), Ok(()));
    assert_eq!(authenticate(&device, &old, NOW + 3), Ok(()));
}

#[test]
fn describe_scopes_lists_project_and_permissions() {
    let scopes = vec![Scope::parse("prj_alpha:read,write").expect("scope")];
    assert_eq!(describe_scopes(&scopes), "prj_alpha:read,write");
}

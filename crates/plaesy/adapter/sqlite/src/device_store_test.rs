use super::*;
use plaesy_domain_identity::devices::{
    enroll, new_pairing, DeviceStore, Permission, Scope, DEFAULT_TOKEN_TTL_SECS, PAIRING_TTL_SECS,
};

fn open_temp() -> (tempfile::TempDir, SqliteStore) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = SqliteStore::open(dir.path().join("docs.sqlite")).expect("open");
    (dir, store)
}

fn scope() -> Vec<Scope> {
    vec![Scope {
        project: "prj_alpha".to_owned(),
        permissions: vec![Permission::Read, Permission::Write],
    }]
}

#[test]
fn device_round_trips_with_scopes_and_revocation() {
    let (_dir, store) = open_temp();
    let mut device = enroll(
        "dev_000000000001",
        "ponsel",
        scope(),
        "plt_secret",
        100,
        DEFAULT_TOKEN_TTL_SECS,
    );
    store.put_device(&device).expect("put");
    assert_eq!(
        store.get_device("dev_000000000001").expect("get"),
        Some(device.clone())
    );
    assert_eq!(store.get_device("dev_tidak_ada").expect("get"), None);

    device.revoked_at = Some(200);
    store.put_device(&device).expect("update");
    assert_eq!(store.list_devices().expect("list"), vec![device]);
}

#[test]
fn pairing_redeems_once_and_only_within_its_window() {
    let (_dir, store) = open_temp();
    let pairing = new_pairing("PAIR-ABCDEFGHJKMN", scope(), 100);
    store.put_pairing(&pairing).expect("put");
    assert_eq!(
        store
            .redeem_pairing(&pairing.code_hash, 101)
            .expect("redeem"),
        Some(scope())
    );
    assert_eq!(
        store
            .redeem_pairing(&pairing.code_hash, 102)
            .expect("second"),
        None
    );

    let late = new_pairing("PAIR-ZZZZZZZZZZZZ", scope(), 100);
    store.put_pairing(&late).expect("put late");
    assert_eq!(
        store
            .redeem_pairing(&late.code_hash, 100 + PAIRING_TTL_SECS)
            .expect("late"),
        None
    );
}

#[test]
fn exchange_creates_a_device_that_authenticates_once_per_code() {
    use plaesy_domain_identity::devices::{authenticate, exchange};

    let (_dir, store) = open_temp();
    let pairing = new_pairing("PAIR-ABCDEFGHJKMN", scope(), 100);
    store.put_pairing(&pairing).expect("put");

    let (device, token) = exchange(&store, "pair-abcdefghjkmn", &[9; 6], &[8; 32], 101)
        .expect("exchange")
        .expect("code accepted");
    assert_eq!(authenticate(&device, &token, 102), Ok(()));
    assert_eq!(store.get_device(&device.id).expect("get"), Some(device));

    let again = exchange(&store, "PAIR-ABCDEFGHJKMN", &[7; 6], &[6; 32], 103).expect("second");
    assert!(again.is_none());
}

#[test]
fn version_one_database_is_migrated_and_keeps_documents() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("lama.sqlite");
    {
        let conn = rusqlite::Connection::open(&path).expect("open");
        conn.execute_batch(
            "CREATE TABLE documents (
                 kind TEXT NOT NULL,
                 id TEXT NOT NULL,
                 body TEXT NOT NULL,
                 PRIMARY KEY (kind, id)
             );
             INSERT INTO documents (kind, id, body) VALUES ('flow-ir/1', 'lama', '{\"nama\":\"lama\"}');
             PRAGMA user_version = 1;",
        )
        .expect("seed version 1");
    }

    let store = SqliteStore::open(&path).expect("migrate on open");
    assert_eq!(store.schema_version().expect("version"), 2);
    assert_eq!(
        store.get("flow-ir/1", "lama").expect("document kept"),
        Some(serde_json::json!({ "nama": "lama" }))
    );
    let device = enroll("dev_000000000002", "tablet", scope(), "plt_b", 1, 60);
    store
        .put_device(&device)
        .expect("device table exists after migration");
}

//! Unit tests for `relay.rs`, included via `#[path]`.

use super::*;
use std::path::Path;

/// Runs `plaesy relay --db <db> <args>` through the same parser the binary uses.
fn run_cli(db: &Path, args: &[&str]) -> CliResult {
    let mut argv = vec![
        "relay".to_owned(),
        "--db".to_owned(),
        db.display().to_string(),
    ];
    argv.extend(args.iter().map(|arg| (*arg).to_owned()));
    let parsed = Args::try_parse_from(argv).map_err(|err| err.to_string())?;
    run(&parsed)
}

#[test]
fn gap_ftr_relay_001_cli_release_returns_a_held_claim_to_the_queue() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("relay.sqlite");
    let mut store = crate::relay::MessageStore::open(&db).unwrap();
    store.send("rel-cli-1", "alpha", "beta", "payload").unwrap();
    let claimed = store.claim_next("beta", 300).unwrap().unwrap();
    let token = claimed.lease_owner.unwrap();
    assert!(
        store.claim_next("beta", 300).unwrap().is_none(),
        "the lease holds the message until it is released"
    );

    run_cli(
        &db,
        &[
            "release",
            "--id",
            "rel-cli-1",
            "--from",
            "alpha",
            "--agent",
            "beta",
            "--lease-token",
            &token,
        ],
    )
    .expect("release with the current token succeeds");

    let again = store
        .claim_next("beta", 300)
        .unwrap()
        .expect("the released message is claimable before the lease would expire");
    assert_eq!(again.id, "rel-cli-1");
}

#[test]
fn gap_ftr_relay_001_cli_release_with_a_stale_token_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("relay.sqlite");
    let mut store = crate::relay::MessageStore::open(&db).unwrap();
    store.send("rel-cli-2", "alpha", "beta", "payload").unwrap();
    store.claim_next("beta", 300).unwrap().unwrap();

    let result = run_cli(
        &db,
        &[
            "release",
            "--id",
            "rel-cli-2",
            "--from",
            "alpha",
            "--agent",
            "beta",
            "--lease-token",
            "not-the-token",
        ],
    );
    let error = result
        .expect_err("a wrong lease token must not release the claim")
        .to_string();
    assert!(error.contains("lease token is stale"), "{error}");
    assert!(
        store.claim_next("beta", 300).unwrap().is_none(),
        "the claim is still held"
    );
}

use std::time::{Duration, Instant};

use plaesy_adapter_memory::memory::mcp::tokens::{self, TokenFile};
use tempfile::tempdir;

use super::AgentAuth;

#[test]
fn no_source_means_open_mode() {
    let dir = tempdir().unwrap();
    let auth = AgentAuth::open(None, None, dir.path()).expect("open");
    assert!(auth.is_none());
}

#[test]
fn environment_token_is_the_default_label() {
    let dir = tempdir().unwrap();
    let auth = AgentAuth::open(Some("env-secret".to_owned()), None, dir.path())
        .expect("open")
        .expect("auth");
    assert_eq!(auth.authorize("env-secret").as_deref(), Some("default"));
    assert_eq!(auth.authorize("wrong"), None);
}

#[test]
fn missing_token_file_stops_the_server_from_starting() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("agent-tokens.toml");
    let error = AgentAuth::open(None, Some(path), &dir.path().join("vault"))
        .err()
        .expect("refused");
    assert!(error.contains("does not exist"), "{error}");
}

#[test]
fn token_file_label_default_is_refused() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("agent-tokens.toml");
    let mut file = TokenFile::default();
    file.add("worker-a", tokens::now_unix()).expect("add");
    // `add` itself refuses the reserved label, so the entry is renamed on disk instead.
    file.tokens[0].label = "default".to_owned();
    tokens::save(&path, &file).expect("save");
    let error = AgentAuth::open(None, Some(path), &dir.path().join("vault"))
        .err()
        .expect("refused");
    assert!(error.contains("default"), "{error}");
}

#[test]
fn token_file_token_authenticates_its_own_label() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("agent-tokens.toml");
    let mut file = TokenFile::default();
    let token = file.add("worker-a", tokens::now_unix()).expect("add");
    tokens::save(&path, &file).expect("save");
    let auth = AgentAuth::open(None, Some(path), &dir.path().join("vault"))
        .expect("open")
        .expect("auth");
    assert_eq!(auth.authorize(&token).as_deref(), Some("worker-a"));
    assert_eq!(auth.authorize("plsy_wrong_token"), None);
}

#[test]
fn malformed_token_file_keeps_last_valid_tokens() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("agent-tokens.toml");
    let mut initial = TokenFile::default();
    let token = initial.add("worker-a", tokens::now_unix()).expect("add");
    tokens::save(&path, &initial).expect("save initial");
    let auth = AgentAuth::open(None, Some(path.clone()), &dir.path().join("vault"))
        .expect("open")
        .expect("auth");

    std::fs::write(&path, "not valid token data").expect("write invalid file");
    let later = Instant::now() + Duration::from_secs(3);
    assert_eq!(
        auth.authorize_at(&token, tokens::now_unix(), later)
            .as_deref(),
        Some("worker-a")
    );
}

#[test]
fn changed_token_file_replaces_active_tokens_after_reload_interval() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("agent-tokens.toml");
    let mut initial = TokenFile::default();
    let old_token = initial
        .add("worker-a", tokens::now_unix())
        .expect("add old");
    tokens::save(&path, &initial).expect("save initial");
    let auth = AgentAuth::open(None, Some(path.clone()), &dir.path().join("vault"))
        .expect("open")
        .expect("auth");
    assert_eq!(auth.authorize(&old_token).as_deref(), Some("worker-a"));

    let mut replacement = TokenFile::default();
    let new_token = replacement
        .add("worker-b", tokens::now_unix())
        .expect("add new");
    tokens::save(&path, &replacement).expect("save replacement");
    let later = Instant::now() + Duration::from_secs(3);
    assert_eq!(
        auth.authorize_at(&old_token, tokens::now_unix(), later),
        None
    );
    assert_eq!(
        auth.authorize_at(&new_token, tokens::now_unix(), later)
            .as_deref(),
        Some("worker-b")
    );
}

#[test]
fn removed_token_file_denies_its_tokens_and_keeps_the_environment_token() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("agent-tokens.toml");
    let mut file = TokenFile::default();
    let token = file.add("worker-a", tokens::now_unix()).expect("add");
    tokens::save(&path, &file).expect("save");
    let auth = AgentAuth::open(
        Some("env-secret".to_owned()),
        Some(path.clone()),
        &dir.path().join("vault"),
    )
    .expect("open")
    .expect("auth");
    std::fs::remove_file(&path).expect("remove");
    // Look two seconds ahead, so the reload interval has passed.
    let later = Instant::now() + Duration::from_secs(3);
    assert_eq!(auth.authorize_at(&token, tokens::now_unix(), later), None);
    assert_eq!(
        auth.authorize_at("env-secret", tokens::now_unix(), later)
            .as_deref(),
        Some("default")
    );
}

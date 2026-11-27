use std::net::{SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};
use std::thread;

use plaesy_adapter_relay::relay::MessageStore;
use serde_json::json;

use super::*;
use crate::cli::agent_node::NodeRegistry;
use crate::cli::agent_serve::serve;

fn profile(id: &str, endpoint: &str, token_env: Option<&str>) -> Environment {
    Environment {
        id: id.to_owned(),
        kind: Kind::Vps,
        endpoint: endpoint.to_owned(),
        token_env: token_env.map(str::to_owned),
    }
}

/// Starts a real node on an ephemeral loopback port, the same way `plaesy agent serve` does.
fn start_node(token: Option<&str>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let store = Arc::new(Mutex::new(MessageStore::in_memory().expect("store")));
    let nodes = Arc::new(Mutex::new(NodeRegistry::default()));
    let token = token.map(str::to_owned);
    let watch_dir = std::path::PathBuf::from("no-such-dir-for-tests");
    thread::spawn(move || serve(listener, store, nodes, token, watch_dir));
    addr
}

/// An address that refuses connections: bind, read the port, then drop the listener.
fn closed_addr() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.local_addr().expect("addr")
}

#[test]
fn https_is_accepted_for_any_host_and_http_only_for_loopback() {
    assert_eq!(
        normalize_endpoint("https://node.example.com/").as_deref(),
        Ok("https://node.example.com")
    );
    assert!(normalize_endpoint("http://127.0.0.1:8765").is_ok());
    assert!(normalize_endpoint("http://localhost:8765").is_ok());
    assert!(normalize_endpoint("http://[::1]:8765").is_ok());
    assert!(normalize_endpoint("http://10.0.0.5:8765").is_err());
    assert!(normalize_endpoint("http://node.example.com").is_err());
}

#[test]
fn endpoints_without_scheme_host_or_with_credentials_are_rejected() {
    assert!(normalize_endpoint("node.example.com").is_err());
    assert!(normalize_endpoint("https://").is_err());
    assert!(normalize_endpoint("https://user:pw@node.example.com").is_err());
    assert!(normalize_endpoint("https://node example.com").is_err());
}

#[test]
fn add_rejects_duplicates_and_bad_ids_and_remove_reports_unknown() {
    let mut envs = Vec::new();
    add(&mut envs, profile("vps-1", "https://a.example", None)).expect("first add");
    assert!(add(&mut envs, profile("vps-1", "https://b.example", None)).is_err());
    assert!(add(&mut envs, profile("bad id", "https://c.example", None)).is_err());
    assert_eq!(envs.len(), 1);
    assert!(remove(&mut envs, "missing").is_err());
    assert!(find(&envs, "missing").is_err());
    let removed = remove(&mut envs, "vps-1").expect("remove");
    assert_eq!(removed.id, "vps-1");
    assert!(envs.is_empty());
}

#[test]
fn profiles_round_trip_and_never_store_a_token() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("nested").join("environments.json");
    assert!(load(&path).expect("missing file").is_empty());

    let envs = vec![profile("vps-1", "https://a.example", Some("PLAESY_VPS1_TOKEN"))];
    save(&path, &envs).expect("save");
    let text = std::fs::read_to_string(&path).expect("read");
    assert!(text.contains("PLAESY_VPS1_TOKEN"));
    assert!(!text.contains("Bearer"));
    assert_eq!(load(&path).expect("load"), envs);
}

#[test]
fn spawn_is_idempotent_and_listing_shows_unreachable_nodes_instead_of_dropping_them() {
    let node_a = start_node(None);
    let node_b = start_node(None);
    let envs = vec![
        profile("node-a", &format!("http://{node_a}"), None),
        profile("node-b", &format!("http://{node_b}"), None),
        profile("node-dead", &format!("http://{}", closed_addr()), None),
    ];

    let request = json!({ "id": "s1", "harness": "claude-code", "worktree": "/work/a" });
    let (status, record) = register_session(&envs[0], &request).expect("first spawn");
    assert_eq!(status, 201);
    assert_eq!(record["state"], "registered");

    let (status, _) = register_session(&envs[0], &request).expect("retry");
    assert_eq!(status, 200, "a retried spawn must not create a second session");

    let conflict = json!({ "id": "s1", "harness": "codex", "worktree": "/work/a" });
    assert!(register_session(&envs[0], &conflict).is_err());

    let rows = collect_sessions(&envs);
    assert_eq!(rows.len(), 3);
    let on_a = rows[0].sessions.as_ref().expect("node-a reachable");
    assert_eq!(on_a.len(), 1);
    assert_eq!(on_a[0]["id"], "s1");
    assert!(rows[1].sessions.as_ref().expect("node-b reachable").is_empty());
    let dead = rows[2].sessions.as_ref().expect_err("dead node must be reported");
    assert!(!dead.is_empty());
    assert_eq!(rows[2].env_id, "node-dead");
}

#[test]
fn a_token_protected_node_needs_the_named_variable_and_gets_it_sent() {
    let var = "PLAESY_TEST_ENV_TOKEN_NODE_C";
    let addr = start_node(Some("c-secret"));
    let endpoint = format!("http://{addr}");

    // Without the variable, no request is sent and the error names the variable.
    std::env::remove_var(var);
    let missing = profile("node-c", &endpoint, Some(var));
    let error = collect_sessions(std::slice::from_ref(&missing))
        .remove(0)
        .sessions
        .expect_err("missing variable");
    assert!(error.contains(var));

    // A wrong token is refused by the node, and the reason shows the HTTP status.
    std::env::set_var(var, "wrong");
    let wrong = collect_sessions(std::slice::from_ref(&missing))
        .remove(0)
        .sessions
        .expect_err("wrong token");
    assert!(wrong.starts_with("HTTP 401"), "got: {wrong}");

    std::env::set_var(var, "c-secret");
    let good = collect_sessions(std::slice::from_ref(&missing))
        .remove(0)
        .sessions
        .expect("right token");
    assert!(good.is_empty());
    std::env::remove_var(var);
}

#[test]
fn doctor_style_check_reads_health_and_capabilities() {
    let addr = start_node(None);
    let env = profile("node-a", &format!("http://{addr}"), None);
    let health = expect_ok(call(&env, Verb::Get, "/v1/health", None).expect("health")).expect("ok");
    assert_eq!(health["status"], "ok");
    let caps =
        expect_ok(call(&env, Verb::Get, "/v1/capabilities", None).expect("caps")).expect("ok");
    assert_eq!(caps["api_version"], API_VERSION);
}

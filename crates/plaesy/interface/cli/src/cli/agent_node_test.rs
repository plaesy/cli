use super::*;

fn register_body(id: &str, harness: &str, worktree: &str) -> Vec<u8> {
    json!({ "id": id, "harness": harness, "worktree": worktree })
        .to_string()
        .into_bytes()
}

fn parse(reply: &str) -> Value {
    serde_json::from_str(reply).expect("reply is JSON")
}

#[test]
fn health_and_capabilities_report_the_api_version() {
    let mut registry = NodeRegistry::default();
    let (status, body) = route(&mut registry, "GET", "/v1/health", b"");
    assert_eq!(status, 200);
    assert_eq!(parse(&body)["status"], "ok");

    let (status, body) = route(&mut registry, "GET", "/v1/capabilities", b"");
    assert_eq!(status, 200);
    assert_eq!(parse(&body)["api_version"], API_VERSION);
    assert_eq!(parse(&body)["spawn"], "register");
}

#[test]
fn registering_is_idempotent_for_the_same_content() {
    let mut registry = NodeRegistry::default();
    let body = register_body("s1", "claude-code", "/work/a");

    let (status, reply) = route(&mut registry, "POST", "/v1/sessions", &body);
    assert_eq!(status, 201);
    assert_eq!(parse(&reply)["state"], "registered");

    let (status, _) = route(&mut registry, "POST", "/v1/sessions", &body);
    assert_eq!(status, 200, "a retried request must not create a second session");

    let (_, listed) = route(&mut registry, "GET", "/v1/sessions", b"");
    assert_eq!(parse(&listed)["sessions"].as_array().map(Vec::len), Some(1));
}

#[test]
fn an_existing_id_with_different_content_is_a_conflict() {
    let mut registry = NodeRegistry::default();
    route(&mut registry, "POST", "/v1/sessions", &register_body("s1", "codex", "/a"));
    let (status, reply) =
        route(&mut registry, "POST", "/v1/sessions", &register_body("s1", "codex", "/b"));
    assert_eq!(status, 409);
    assert!(parse(&reply)["error"].is_string());
}

#[test]
fn invalid_registrations_are_rejected_before_storage() {
    let mut registry = NodeRegistry::default();
    let cases = [
        register_body("", "codex", "/a"),
        register_body("bad id", "codex", "/a"),
        register_body("s1", "", "/a"),
        register_body("s1", "codex", "   "),
        register_body("s1", "codex", "/a\0b"),
        b"not json".to_vec(),
        br#"{"id":"s1","harness":"codex"}"#.to_vec(),
    ];
    for body in &cases {
        let (status, _) = route(&mut registry, "POST", "/v1/sessions", body);
        assert_eq!(status, 400, "body {:?} must be rejected", String::from_utf8_lossy(body));
    }
    let (_, listed) = route(&mut registry, "GET", "/v1/sessions", b"");
    assert_eq!(parse(&listed)["sessions"].as_array().map(Vec::len), Some(0));
}

#[test]
fn unknown_paths_and_wrong_methods_get_clear_statuses() {
    let mut registry = NodeRegistry::default();
    assert_eq!(route(&mut registry, "GET", "/v1/nope", b"").0, 404);
    assert_eq!(route(&mut registry, "DELETE", "/v1/health", b"").0, 405);
    assert_eq!(route(&mut registry, "POST", "/v1/health", b"").0, 405);
}

#[test]
fn oversized_bodies_are_refused() {
    let mut registry = NodeRegistry::default();
    let big = vec![b' '; MAX_BODY_BYTES + 1];
    assert_eq!(route(&mut registry, "POST", "/v1/sessions", &big).0, 413);
}

//! Node-side routes for the multi-environment control plane (ADR 0012), as pure functions over an
//! in-memory registry, like `agent_http`.
//!
//! - `GET /v1/health` returns `{"status":"ok"}`.
//! - `GET /v1/capabilities` returns the API version, the package version, and `"spawn":"register"`.
//! - `GET /v1/sessions` lists the registered sessions.
//! - `POST /v1/sessions` with `{"id","harness","worktree"}` registers a session: 201 when it is new,
//!   200 when the same request is retried, 409 when the id exists with different content.
//!
//! Registration records intent only. It does not start a harness. The registry is not persisted, so
//! a node restart loses it (ADR 0012, decision 7). Replies are `(status, json body)`.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{json, Value};

use super::agent_http::MAX_BODY_BYTES;

/// Version of the `/v1` node API. Control nodes check it before any mutation.
pub const API_VERSION: u32 = 1;
const MAX_ID_CHARS: usize = 100;
const MAX_HARNESS_CHARS: usize = 64;
const MAX_WORKTREE_CHARS: usize = 4096;

/// One registered session on a node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRecord {
    pub id: String,
    pub harness: String,
    pub worktree: String,
}

/// Sessions registered on this node, keyed by session id.
#[derive(Debug, Default)]
pub struct NodeRegistry {
    sessions: BTreeMap<String, SessionRecord>,
}

#[derive(Debug, Deserialize)]
struct RegisterRequest {
    id: String,
    harness: String,
    worktree: String,
}

/// Routes one `/v1` request. Returns the HTTP status and a JSON body.
pub fn route(registry: &mut NodeRegistry, method: &str, path: &str, body: &[u8]) -> (u16, String) {
    if body.len() > MAX_BODY_BYTES {
        return error(413, "request body is too large");
    }
    match (path, method) {
        ("/v1/health", "GET") => ok(json!({ "status": "ok" })),
        ("/v1/capabilities", "GET") => ok(json!({
            "api_version": API_VERSION,
            "version": env!("CARGO_PKG_VERSION"),
            "spawn": "register",
        })),
        ("/v1/sessions", "GET") => {
            let sessions: Vec<Value> = registry.sessions.values().map(record_json).collect();
            ok(json!({ "sessions": sessions }))
        }
        ("/v1/sessions", "POST") => register(registry, body),
        ("/v1/health" | "/v1/capabilities" | "/v1/sessions", _) => {
            error(405, "method not allowed")
        }
        _ => error(404, "not found"),
    }
}

fn register(registry: &mut NodeRegistry, body: &[u8]) -> (u16, String) {
    let request: RegisterRequest = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(_) => return error(400, "body must be JSON with id, harness and worktree"),
    };
    if let Err(message) = validate(&request) {
        return error(400, message);
    }
    let record = SessionRecord {
        id: request.id,
        harness: request.harness,
        worktree: request.worktree,
    };
    match registry.sessions.get(&record.id) {
        Some(existing) if *existing == record => (200, record_json(existing).to_string()),
        Some(_) => error(409, "session id exists with different content"),
        None => {
            let reply = record_json(&record).to_string();
            registry.sessions.insert(record.id.clone(), record);
            (201, reply)
        }
    }
}

fn validate(request: &RegisterRequest) -> Result<(), &'static str> {
    if !is_token(&request.id, MAX_ID_CHARS, |c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return Err("id must be 1-100 characters: letters, digits, '-', '_' or '.'");
    }
    if !is_token(&request.harness, MAX_HARNESS_CHARS, |c| {
        c.is_ascii_alphanumeric() || c == '-' || c == '_'
    }) {
        return Err("harness must be 1-64 characters: letters, digits, '-' or '_'");
    }
    let worktree = &request.worktree;
    if worktree.trim().is_empty()
        || worktree.chars().count() > MAX_WORKTREE_CHARS
        || worktree.contains('\0')
    {
        return Err("worktree must be a non-empty path of at most 4096 characters");
    }
    Ok(())
}

fn is_token(value: &str, max_chars: usize, allowed: impl Fn(char) -> bool) -> bool {
    let count = value.chars().count();
    (1..=max_chars).contains(&count) && value.chars().all(allowed)
}

fn record_json(record: &SessionRecord) -> Value {
    json!({
        "id": record.id,
        "harness": record.harness,
        "worktree": record.worktree,
        "state": "registered",
    })
}

fn ok(value: Value) -> (u16, String) {
    (200, value.to_string())
}

fn error(status: u16, message: &str) -> (u16, String) {
    (status, json!({ "error": message }).to_string())
}

#[cfg(test)]
#[path = "agent_node_test.rs"]
mod agent_node_test;

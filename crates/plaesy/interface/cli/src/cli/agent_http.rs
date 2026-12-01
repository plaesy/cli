//! HTTP routes for the in-house agent protocol, as pure functions over the relay store.
//!
//! The socket layer is separate, so each route can be tested without a network. Routes:
//!
//! - `POST /message:send` with `{"id","from","to","text"}`, or with `"parts"` instead of `text`,
//!   opens a task and queues the message.
//! - `GET /tasks/{from}/{id}` returns the task state.
//! - `POST /tasks/{from}/{id}:cancel` moves the task to `canceled` when the state allows it.
//! - `POST /tasks/{from}/{id}:input` with `{"text"}` answers a task that is `input-required`.
//! - `GET /.well-known/agent.json` returns the Agent Card: name, description, version, capabilities, skills.
//! - `POST /claims:next`, `GET /claims/{from}/{id}`, and `POST /claims/{from}/{id}:complete|:release|:request-input`
//!   let the addressee of a message claim it and settle it. They exist only for an authenticated
//!   caller (see [`Caller`]); in open mode they answer `404`.
//!
//! The caller decides who may act: a [`Caller::Label`] may send only as its own label, and may read,
//! cancel, or answer only the tasks it sent. Anything else answers `404` (or `403` for a send), so an
//! identity that is not the caller's is never revealed.
//!
//! Replies are `(status, json body)`. Nothing here reads files or environment variables; the card's
//! version comes from the build-time `CARGO_PKG_VERSION`.

use plaesy_adapter_relay::relay::{MessageError, MessageStore, TaskView};
use plaesy_adapter_relay::task::TaskState;
use serde_json::{json, Value};

/// Largest accepted request body, in bytes.
pub const MAX_BODY_BYTES: usize = 64 * 1024;
/// Most parts one message may carry.
pub const MAX_PARTS: usize = 16;

/// Label of the single client that `PLAESY_AGENT_TOKEN` authenticates.
pub const ENV_TOKEN_LABEL: &str = "default";

/// Who is calling, decided by the server before routing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Caller {
    /// No token is configured. Identities are declared by the caller, as before, and the claim
    /// routes are not offered.
    Open,
    /// An authenticated client. The label is its identity: it sends as `from = label`, and it
    /// claims the messages addressed to `label`.
    Label(String),
}

/// Whether `caller` may act as the sender `from`: read, cancel, or answer that sender's tasks.
pub fn may_act_as(caller: &Caller, from: &str) -> bool {
    match caller {
        Caller::Open => true,
        Caller::Label(label) => label == from,
    }
}

/// Routes one request from an unauthenticated caller. Equivalent to [`route_as`] with `Open`.
pub fn route(store: &mut MessageStore, method: &str, path: &str, body: &[u8]) -> (u16, String) {
    route_as(store, &Caller::Open, method, path, body)
}

/// Routes one request for `caller`. Returns the HTTP status and a JSON body; `204` has no body.
pub fn route_as(
    store: &mut MessageStore,
    caller: &Caller,
    method: &str,
    path: &str,
    body: &[u8],
) -> (u16, String) {
    if body.len() > MAX_BODY_BYTES {
        return coded(413, "body_too_large", "request body is too large");
    }
    if let Some(rest) = path.strip_prefix("/claims") {
        return match caller {
            Caller::Open => not_found(),
            Caller::Label(label) => claim_route(store, label, method, rest, body),
        };
    }
    match (method, path) {
        ("POST", "/message:send") => send_message(store, caller, body),
        ("GET", "/.well-known/agent.json") => agent_card(),
        ("GET", _) => match parse_task_path(path) {
            Some((sender, id)) if may_act_as(caller, &sender) => get_task(store, &sender, &id),
            _ => not_found(),
        },
        ("POST", _) => {
            if let Some((sender, id)) = parse_action_path(path, ":cancel") {
                if may_act_as(caller, &sender) {
                    cancel_task(store, &sender, &id)
                } else {
                    not_found()
                }
            } else if let Some((sender, id)) = parse_action_path(path, ":input") {
                if may_act_as(caller, &sender) {
                    answer_task(store, &sender, &id, body)
                } else {
                    not_found()
                }
            } else {
                not_found()
            }
        }
        _ => error(405, "method not allowed"),
    }
}

/// `/claims` routes for an authenticated `label`. `rest` is the path after `/claims`: `:next`,
/// or `/{from}/{id}` with an optional settling action.
fn claim_route(
    store: &mut MessageStore,
    label: &str,
    method: &str,
    rest: &str,
    body: &[u8],
) -> (u16, String) {
    if rest == ":next" {
        return match method {
            "POST" => claim_next(store, label, body),
            _ => error(405, "method not allowed"),
        };
    }
    let Some(path) = rest.strip_prefix('/') else {
        return not_found();
    };
    match (method, settle_action(path)) {
        ("GET", None) => match parse_pair(path) {
            Some((from, id)) => claim_view(store, label, &from, &id),
            None => not_found(),
        },
        ("POST", Some((action, core))) => match parse_pair(core) {
            Some((from, id)) => match action {
                Settle::Complete => complete_claim(store, label, &from, &id, body),
                Settle::Release => release_claim(store, label, &from, &id, body),
                Settle::RequestInput => request_input(store, label, &from, &id, body),
            },
            None => not_found(),
        },
        _ => error(405, "method not allowed"),
    }
}

#[derive(Clone, Copy)]
enum Settle {
    Complete,
    Release,
    RequestInput,
}

/// Splits `{core}:{action}` for the three settling actions.
fn settle_action(path: &str) -> Option<(Settle, &str)> {
    [
        (":complete", Settle::Complete),
        (":release", Settle::Release),
        (":request-input", Settle::RequestInput),
    ]
    .into_iter()
    .find_map(|(suffix, action)| path.strip_suffix(suffix).map(|core| (action, core)))
}

/// `{from}/{id}` with two non-empty segments.
fn parse_pair(path: &str) -> Option<(String, String)> {
    let (from, id) = path.split_once('/')?;
    (!from.is_empty() && !id.is_empty() && !id.contains('/'))
        .then(|| (from.to_owned(), id.to_owned()))
}

/// The Agent Card. Static except for the version. It names only what the protocol does today, and
/// it never includes the bearer token, the database path, or the repository path.
fn agent_card() -> (u16, String) {
    let card = json!({
        "name": "plaesy",
        "description": "Agent-to-agent task protocol of a local Plaesy repository. Messages are queued in a local relay.",
        "version": env!("CARGO_PKG_VERSION"),
        "capabilities": {
            "streaming": true,
            "cancel": true,
            "idempotentSend": true,
            "pushNotifications": false,
            "inputRequired": true,
            "artifacts": false
        },
        "skills": [
            {
                "id": "message.send",
                "name": "Send message",
                "description": "Open a task and queue a text message for another agent. POST /message:send.",
                "inputModes": ["text", "data"],
                "outputModes": ["text"]
            },
            {
                "id": "task.status",
                "name": "Read task state",
                "description": "Read a task's state, or stream state changes as SSE. GET /tasks/{from}/{id} and /tasks/{from}/{id}/events.",
                "inputModes": [],
                "outputModes": ["application/json", "text/event-stream"]
            },
            {
                "id": "task.cancel",
                "name": "Cancel task",
                "description": "Move a task to canceled when its state allows it. POST /tasks/{from}/{id}:cancel.",
                "inputModes": [],
                "outputModes": ["application/json"]
            },
            {
                "id": "task.input",
                "name": "Answer input request",
                "description": "Answer a task that is input-required, which resumes it. POST /tasks/{from}/{id}:input with {\"text\"}.",
                "inputModes": ["text"],
                "outputModes": ["application/json"]
            }
        ]
    });
    (200, card.to_string())
}

fn send_message(store: &mut MessageStore, caller: &Caller, body: &[u8]) -> (u16, String) {
    let Ok(value) = serde_json::from_slice::<Value>(body) else {
        return error(400, "body must be JSON");
    };
    let field = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    let (Some(id), Some(from), Some(to)) = (field("id"), field("from"), field("to")) else {
        return error(400, "id, from, and to are required strings");
    };
    let body_json = match message_body(&value) {
        Ok(body_json) => body_json,
        Err(reason) => return error(400, &reason),
    };
    if !may_act_as(caller, &from) {
        return coded(403, "forbidden", "from must be the label of this client");
    }
    // One transaction opens the task and queues the message. A repeat with the same content returns
    // the task's current state, not an error.
    match store.send_task(&id, &from, &to, &body_json) {
        Ok(state) => (
            201,
            json!({ "id": id, "from": from, "to": to, "state": state.as_str() }).to_string(),
        ),
        Err(err) => map_error(err),
    }
}

/// The stored envelope for a send. A `text` send stores exactly the bytes it always has, so an
/// idempotent resend across an upgrade still matches. A `parts` send stores the joined text under
/// `text` as well, so readers that only know the envelope still see the message.
fn message_body(value: &Value) -> Result<String, String> {
    match (value.get("text"), value.get("parts")) {
        (Some(_), Some(_)) => Err("send either text or parts, not both".to_owned()),
        (Some(text), None) => {
            let text = text
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .ok_or_else(|| "text must be a non-empty string".to_owned())?;
            Ok(json!({ "depth": 0, "text": text }).to_string())
        }
        (None, Some(parts)) => {
            let (text, parts) = parse_parts(parts)?;
            Ok(json!({ "depth": 0, "text": text, "parts": parts }).to_string())
        }
        (None, None) => Err("either text or parts is required".to_owned()),
    }
}

/// Validates `parts` and returns the joined text of its text parts, plus the parts in canonical
/// form. Each part is `{"kind":"text","text":"..."}` or `{"kind":"data","data":{...}}`. A message
/// needs at least one non-blank text part, so every reader can show it.
fn parse_parts(parts: &Value) -> Result<(String, Value), String> {
    let items = parts
        .as_array()
        .filter(|items| !items.is_empty())
        .ok_or_else(|| "parts must be a non-empty array".to_owned())?;
    if items.len() > MAX_PARTS {
        return Err(format!("parts may hold at most {MAX_PARTS} items"));
    }
    let mut texts = Vec::new();
    let mut canonical = Vec::with_capacity(items.len());
    for item in items {
        match item.get("kind").and_then(Value::as_str) {
            Some("text") => {
                let text = item
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "a text part needs a string text".to_owned())?;
                texts.push(text);
                canonical.push(json!({ "kind": "text", "text": text }));
            }
            Some("data") => {
                let data = item
                    .get("data")
                    .filter(|data| data.is_object())
                    .ok_or_else(|| "a data part needs an object data".to_owned())?;
                canonical.push(json!({ "kind": "data", "data": canonical_json(data) }));
            }
            _ => return Err("part kind must be text or data".to_owned()),
        }
    }
    let text = texts.join("\n");
    if text.trim().is_empty() {
        return Err("parts need at least one non-empty text part".to_owned());
    }
    Ok((text, Value::Array(canonical)))
}

/// Sorts object keys at every depth. The relay compares stored bodies to detect a changed resend,
/// and this keeps a resend with the same data in a different key order from looking changed.
fn canonical_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            Value::Object(
                entries
                    .into_iter()
                    .map(|(key, item)| (key.clone(), canonical_json(item)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical_json).collect()),
        other => other.clone(),
    }
}

fn get_task(store: &MessageStore, sender: &str, id: &str) -> (u16, String) {
    match store.task_view(sender, id) {
        Ok(Some(view)) => (200, task_json(id, sender, &view).to_string()),
        Ok(None) => error(404, "no such task"),
        Err(err) => map_error(err),
    }
}

/// Task JSON shared by `GET` and the SSE events. `prompt` appears only while the task is
/// `input-required`, so the sender can read the question.
pub fn task_json(id: &str, sender: &str, view: &TaskView) -> Value {
    let mut value = json!({ "id": id, "from": sender, "state": view.state.as_str() });
    if let Some(prompt) = &view.prompt {
        value["prompt"] = json!(prompt);
    }
    value
}

fn cancel_task(store: &mut MessageStore, sender: &str, id: &str) -> (u16, String) {
    match store.set_task_state(sender, id, TaskState::Canceled) {
        Ok(state) => (
            200,
            json!({ "id": id, "from": sender, "state": state.as_str() }).to_string(),
        ),
        Err(err) => map_error(err),
    }
}

/// `:input` with `{"text"}`. Only a task in `input-required` accepts it; any other state is a 409.
fn answer_task(store: &mut MessageStore, sender: &str, id: &str, body: &[u8]) -> (u16, String) {
    let Ok(value) = serde_json::from_slice::<Value>(body) else {
        return error(400, "body must be JSON");
    };
    let Some(text) = value.get("text").and_then(Value::as_str) else {
        return error(400, "text is required");
    };
    if text.trim().is_empty() {
        return error(400, "text must not be empty");
    }
    match store.provide_input(sender, id, text) {
        Ok(state) => (
            200,
            json!({ "id": id, "from": sender, "state": state.as_str() }).to_string(),
        ),
        Err(err) => map_error(err),
    }
}

/// `/tasks/{from}/{id}` with exactly two non-empty segments.
fn parse_task_path(path: &str) -> Option<(String, String)> {
    let rest = path.strip_prefix("/tasks/")?;
    let (sender, id) = rest.split_once('/')?;
    (!sender.is_empty() && !id.is_empty() && !id.contains('/'))
        .then(|| (sender.to_owned(), id.to_owned()))
}

/// `/tasks/{from}/{id}{action}`, for an action such as `:cancel` or `:input`.
fn parse_action_path(path: &str, action: &str) -> Option<(String, String)> {
    let trimmed = path.strip_suffix(action)?;
    parse_task_path(trimmed)
}

fn map_error(err: MessageError) -> (u16, String) {
    match err {
        MessageError::TaskNotFound(_) => coded(404, "not_found", "no such task"),
        MessageError::TaskTransition(message) => coded(409, "task_transition", &message),
        MessageError::IdempotencyConflict => coded(
            409,
            "idempotency_conflict",
            "id already used with different content",
        ),
        MessageError::LeaseConflict => {
            coded(409, "lease_conflict", "message is not leased by this owner")
        }
        MessageError::InvalidLease => {
            coded(400, "invalid_lease", "lease_seconds must be 1..=86400")
        }
        MessageError::Invalid(reason) => coded(400, "invalid_body", reason),
        _ => coded(500, "storage_error", "storage error"),
    }
}

/// Error reply with the code that matches the status, for routes that need no finer code.
fn error(status: u16, message: &str) -> (u16, String) {
    let code = match status {
        400 => "invalid_body",
        404 => "not_found",
        405 => "method_not_allowed",
        409 => "conflict",
        413 => "body_too_large",
        _ => "error",
    };
    coded(status, code, message)
}

/// Error reply with a stable, machine-readable `code` next to the human `error` text.
fn coded(status: u16, code: &str, message: &str) -> (u16, String) {
    (
        status,
        json!({ "error": message, "code": code }).to_string(),
    )
}

/// The same answer for every resource that is missing or not addressed to this caller, so the
/// reply never reveals whether an ID exists for someone else.
fn not_found() -> (u16, String) {
    coded(404, "not_found", "not found")
}

/// Text of a message body. Bodies written by `POST /message:send` are JSON with `text`; any other
/// body is returned raw, with `body_format` telling the two apart.
fn body_text(body: &str) -> (String, &'static str) {
    match serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| value.get("text").and_then(Value::as_str).map(str::to_owned))
    {
        Some(text) => (text, "text"),
        None => (body.to_owned(), "raw"),
    }
}

/// The `lease` field of a settling request. Its absence is a malformed request.
fn lease_field(value: &Value) -> Option<&str> {
    value
        .get("lease")
        .and_then(Value::as_str)
        .filter(|lease| !lease.is_empty())
}

fn parse_json_object(body: &[u8]) -> Result<Value, (u16, String)> {
    if body.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice::<Value>(body).map_err(|_| error(400, "body must be JSON"))
}

/// `POST /claims:next`: claims the oldest message for `label`. `204` when none is waiting.
fn claim_next(store: &mut MessageStore, label: &str, body: &[u8]) -> (u16, String) {
    let value = match parse_json_object(body) {
        Ok(value) => value,
        Err(reply) => return reply,
    };
    let lease_seconds = match value.get("lease_seconds") {
        None => 300,
        Some(raw) => match raw.as_u64() {
            Some(seconds) => seconds,
            None => return coded(400, "invalid_lease", "lease_seconds must be 1..=86400"),
        },
    };
    match store.claim_next(label, lease_seconds) {
        Ok(None) => (204, String::new()),
        Ok(Some(message)) => {
            let state = store
                .task_state(&message.sender, &message.id)
                .ok()
                .flatten()
                .map(|state| state.as_str());
            let (text, body_format) = body_text(&message.body);
            let input_reply = message.input_reply.clone();
            let mut reply = json!({
                "id": message.id,
                "from": message.sender,
                "text": text,
                "body_format": body_format,
                "attempts": message.attempts,
                "lease": {
                    "token": message.lease_owner,
                    "expires_at_epoch_ms": message.lease_expiry_epoch_ms,
                },
                "state": state,
            });
            if let Some(reply_text) = input_reply {
                reply["input_reply"] = json!(reply_text);
            }
            (200, reply.to_string())
        }
        Err(err) => map_error(err),
    }
}

/// `GET /claims/{from}/{id}`: state of a message addressed to `label`. Carries no lease token.
fn claim_view(store: &MessageStore, label: &str, from: &str, id: &str) -> (u16, String) {
    let message = match store.find_for_recipient(label, from, id) {
        Ok(Some(message)) => message,
        Ok(None) => return not_found(),
        Err(err) => return map_error(err),
    };
    let state = store
        .task_state(from, id)
        .ok()
        .flatten()
        .map(|state| state.as_str());
    let status = serde_json::to_value(message.status).unwrap_or(Value::Null);
    (
        200,
        json!({ "id": id, "from": from, "state": state, "status": status }).to_string(),
    )
}

/// Shared checks for the three settling routes: the message must be addressed to `label`, and the
/// `lease` field must be present. A missing message is `404` before any lease is inspected.
fn settle_request(
    store: &MessageStore,
    label: &str,
    from: &str,
    id: &str,
    body: &[u8],
) -> Result<(String, Value), (u16, String)> {
    let value = parse_json_object(body)?;
    let Some(token) = lease_field(&value) else {
        return Err(coded(400, "invalid_body", "lease is required"));
    };
    match store.find_for_recipient(label, from, id) {
        Ok(Some(_)) => Ok((token.to_owned(), value)),
        Ok(None) => Err(not_found()),
        Err(err) => Err(map_error(err)),
    }
}

fn state_of(store: &MessageStore, from: &str, id: &str) -> Option<&'static str> {
    store
        .task_state(from, id)
        .ok()
        .flatten()
        .map(|state| state.as_str())
}

/// `POST /claims/{from}/{id}:complete`.
fn complete_claim(
    store: &mut MessageStore,
    label: &str,
    from: &str,
    id: &str,
    body: &[u8],
) -> (u16, String) {
    let token = match settle_request(store, label, from, id, body) {
        Ok((token, _)) => token,
        Err(reply) => return reply,
    };
    match store.acknowledge_claim(from, id, label, &token) {
        Ok(true) => (
            200,
            json!({ "id": id, "from": from, "state": state_of(store, from, id) }).to_string(),
        ),
        Ok(false) => coded(409, "lease_conflict", "message is not leased by this owner"),
        Err(err) => map_error(err),
    }
}

/// `POST /claims/{from}/{id}:release` with an optional `error`.
fn release_claim(
    store: &mut MessageStore,
    label: &str,
    from: &str,
    id: &str,
    body: &[u8],
) -> (u16, String) {
    let (token, value) = match settle_request(store, label, from, id, body) {
        Ok(parts) => parts,
        Err(reply) => return reply,
    };
    let error_text = value.get("error").and_then(Value::as_str).unwrap_or("");
    match store.release_claim(from, id, label, &token, error_text) {
        Ok(Some(status)) => {
            let status = serde_json::to_value(status).unwrap_or(Value::Null);
            (
                200,
                json!({
                    "id": id,
                    "status": status,
                    "state": state_of(store, from, id),
                })
                .to_string(),
            )
        }
        Ok(None) => coded(409, "lease_conflict", "message is not leased by this owner"),
        Err(err) => map_error(err),
    }
}

/// `POST /claims/{from}/{id}:request-input` with a `question`. Gives up the lease.
fn request_input(
    store: &mut MessageStore,
    label: &str,
    from: &str,
    id: &str,
    body: &[u8],
) -> (u16, String) {
    let (token, value) = match settle_request(store, label, from, id, body) {
        Ok(parts) => parts,
        Err(reply) => return reply,
    };
    let Some(question) = value.get("question").and_then(Value::as_str) else {
        return coded(400, "invalid_question", "question is required");
    };
    match store.request_input(from, id, label, &token, question) {
        Ok(()) => (
            200,
            json!({ "id": id, "from": from, "state": "input-required" }).to_string(),
        ),
        Err(err) => map_error(err),
    }
}

#[cfg(test)]
#[path = "agent_http_test.rs"]
mod agent_http_test;

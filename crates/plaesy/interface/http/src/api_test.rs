use super::*;
use crate::auth::Verifier;
use crate::ws::log::Limits;
use crate::ws::WsApp;
use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use axum::Router;
use jsonwebtoken::{encode, Algorithm, DecodingKey, EncodingKey, Header};
use serde_json::{json, Value};
use std::sync::Arc;
use tower::ServiceExt;

// Kunci uji (lihat testdata/auth/README.txt). Bukan rahasia produksi.
const PRIVATE_PEM: &[u8] = include_bytes!("testdata/auth/private.pem");
const PUBLIC_PEM: &[u8] = include_bytes!("testdata/auth/public.pem");

const ISSUER: &str = "https://auth.example.test/realms/plaesy";
const AUDIENCE: &str = "plaesy-api";
const ORIGIN: &str = "https://app.example.test";

struct FakeTasks(Result<Vec<TaskSummary>, String>);

impl TaskSource for FakeTasks {
    fn list(&self) -> Result<Vec<TaskSummary>, String> {
        self.0.clone()
    }
}

fn state_with(tasks: Result<Vec<TaskSummary>, String>, limits: Limits) -> ApiState {
    let key = DecodingKey::from_rsa_pem(PUBLIC_PEM).expect("public key");
    let verifier = Verifier::new(
        ISSUER,
        AUDIENCE,
        [("kid-1".to_owned(), Algorithm::RS256, key)],
    );
    let ws = WsApp::new(Arc::new(verifier), vec![ORIGIN.to_owned()]).with_buffer_limits(limits);
    ApiState::new(ws, Arc::new(FakeTasks(tasks)), "0.0.0-test")
}

fn state(tasks: Result<Vec<TaskSummary>, String>) -> ApiState {
    state_with(tasks, Limits::default())
}

fn valid_token() -> String {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("kid-1".to_owned());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    let claims = json!({
        "iss": ISSUER,
        "aud": AUDIENCE,
        "sub": "user-1",
        "exp": now + 3600,
    });
    let key = EncodingKey::from_rsa_pem(PRIVATE_PEM).expect("private key");
    encode(&header, &claims, &key).expect("token")
}

fn sample_task() -> TaskSummary {
    TaskSummary {
        spec: "plaesy-agent-platform".to_owned(),
        topic: "plaesy-agent-platform".to_owned(),
        status: "doing".to_owned(),
        name: "high_feature-rest".to_owned(),
        title: "REST /v1".to_owned(),
        phase: "P1".to_owned(),
    }
}

/// Mengirim GET ke `app`. `token` `None` berarti header Authorization tidak dikirim.
async fn get(
    app: Router,
    uri: &str,
    token: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let mut builder = Request::builder().method("GET").uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let response = app
        .oneshot(builder.body(Body::empty()).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, headers, body)
}

fn publish_delta(state: &ApiState, thread: &str, word: &str) {
    let limits = state.ws.logs().limits();
    state.ws.logs().with_thread(thread, |log| {
        log.publish(limits, |seq| {
            json!({
                "jsonrpc": "2.0",
                "method": "chat.delta",
                "params": { "thread_id": thread, "seq": seq, "delta": word },
            })
        });
    });
}

#[tokio::test]
async fn rest_routes_reject_missing_or_bad_token_with_challenge() {
    for uri in [
        "/v1/status",
        "/v1/chat/threads",
        "/v1/chat/threads/t1",
        "/v1/tasks",
    ] {
        let app = api_router(state(Ok(vec![])), &[ORIGIN.to_owned()]);
        let (status, headers, _) = get(app.clone(), uri, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri} without token");
        assert_eq!(
            headers
                .get(header::WWW_AUTHENTICATE)
                .map(|v| v.to_str().ok()),
            Some(Some("Bearer")),
            "{uri} challenge"
        );
        let (status, _, _) = get(app, uri, Some("not-a-token")).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri} with bad token");
    }
}

#[tokio::test]
async fn status_reports_version_threads_and_task_availability() {
    let token = valid_token();
    let app = api_router(state(Ok(vec![sample_task()])), &[]);
    let (status, _, body) = get(app, "/v1/status", Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ok"], json!(true));
    assert_eq!(body["version"], json!("0.0.0-test"));
    assert_eq!(body["threads"], json!(0));
    assert_eq!(body["tasks"], json!("ok"));

    let app = api_router(state(Err("vault hilang".to_owned())), &[]);
    let (_, _, body) = get(app, "/v1/status", Some(&token)).await;
    assert_eq!(body["tasks"], json!("unavailable"));
}

#[tokio::test]
async fn tasks_lists_vault_tasks() {
    let token = valid_token();
    let app = api_router(state(Ok(vec![sample_task()])), &[]);
    let (status, _, body) = get(app, "/v1/tasks", Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    let tasks = body["tasks"].as_array().expect("tasks array");
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0]["name"], json!("high_feature-rest"));
    assert_eq!(tasks[0]["status"], json!("doing"));
    assert_eq!(tasks[0]["title"], json!("REST /v1"));
}

#[tokio::test]
async fn tasks_unavailable_returns_503_without_leaking_the_error() {
    let token = valid_token();
    let app = api_router(
        state(Err("tidak bisa membaca C:/rahasia/vault".to_owned())),
        &[],
    );
    let (status, _, body) = get(app, "/v1/tasks", Some(&token)).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(!body.to_string().contains("rahasia"), "{body}");
}

#[tokio::test]
async fn threads_list_and_detail_follow_published_events() {
    let token = valid_token();
    let state = state(Ok(vec![]));
    publish_delta(&state, "t1", "hello");
    publish_delta(&state, "t1", "world");
    let app = api_router(state, &[]);

    let (status, _, body) = get(app.clone(), "/v1/chat/threads", Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["threads"],
        json!([{ "thread_id": "t1", "latest_seq": 2 }])
    );

    let (status, _, body) = get(app, "/v1/chat/threads/t1", Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["latest_seq"], json!(2));
    assert_eq!(body["truncated"], json!(false));
    let events = body["events"].as_array().expect("events");
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["seq"], json!(1));
    assert_eq!(events[1]["message"]["params"]["delta"], json!("world"));
}

#[tokio::test]
async fn unknown_thread_is_404_and_is_not_created() {
    let token = valid_token();
    let app = api_router(state(Ok(vec![])), &[]);
    let (status, _, _) = get(app.clone(), "/v1/chat/threads/nope", Some(&token)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, _, body) = get(app, "/v1/chat/threads", Some(&token)).await;
    assert_eq!(body["threads"], json!([]));
}

#[tokio::test]
async fn thread_detail_marks_truncated_when_buffer_dropped_events() {
    let token = valid_token();
    let limits = Limits {
        max_events: 1,
        max_bytes: 1024 * 1024,
    };
    let state = state_with(Ok(vec![]), limits);
    publish_delta(&state, "t1", "a");
    publish_delta(&state, "t1", "b");
    let app = api_router(state, &[]);
    let (_, _, body) = get(app, "/v1/chat/threads/t1", Some(&token)).await;
    assert_eq!(body["latest_seq"], json!(2));
    assert_eq!(body["truncated"], json!(true));
    assert_eq!(body["events"].as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn cors_allows_only_configured_origin_for_get_with_authorization() {
    let app = api_router(state(Ok(vec![])), &[ORIGIN.to_owned()]);
    let preflight = |origin: &'static str| {
        Request::builder()
            .method("OPTIONS")
            .uri("/v1/tasks")
            .header("origin", origin)
            .header("access-control-request-method", "GET")
            .header("access-control-request-headers", "authorization")
            .body(Body::empty())
            .expect("request")
    };
    let allowed = app
        .clone()
        .oneshot(preflight(ORIGIN))
        .await
        .expect("response");
    assert_eq!(
        allowed
            .headers()
            .get("access-control-allow-origin")
            .and_then(|v| v.to_str().ok()),
        Some(ORIGIN)
    );
    let denied = app
        .oneshot(preflight("https://evil.example.test"))
        .await
        .expect("response");
    assert!(denied
        .headers()
        .get("access-control-allow-origin")
        .is_none());
}

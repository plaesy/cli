use super::*;
use axum::body::{to_bytes, Body};
use axum::http::Request;
use plaesy_adapter_runstore::DevelopmentRunExecutor;
use serde_json::json;
use tower::ServiceExt;

async fn send(app: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn submit_request() -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/v1/runs")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "project_id": "project-1",
                "task_id": "task-1",
                "run_id": "run-1",
                "session_id": "session-1",
                "idempotency_key": "request:run-1",
                "owner": "alice",
                "max_attempts": 3,
                "payload": {"kind": "local"}
            })
            .to_string(),
        ))
        .unwrap()
}

#[tokio::test]
async fn runs_http_round_trip_execute_read_and_enforce_owner() {
    let directory = tempfile::tempdir().unwrap();
    let executor: SharedRunExecutor = Arc::new(DevelopmentRunExecutor::open(
        directory.path().join("runs.log"),
    ));
    let app = run_router(executor);

    let (status, queued) = send(&app, submit_request()).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(queued["state"], "queued");

    let missing_owner = Request::builder()
        .method("GET")
        .uri("/v1/runs/task-1/run-1")
        .body(Body::empty())
        .unwrap();
    let (status, _) = send(&app, missing_owner).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let execute = Request::builder()
        .method("POST")
        .uri("/v1/runs/task-1/run-1/execute")
        .header("x-plaesy-owner", "alice")
        .body(Body::empty())
        .unwrap();
    let (status, completed) = send(&app, execute).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(completed["state"], "succeeded");
    assert!(completed["evidence"]
        .as_str()
        .unwrap()
        .starts_with("sha256:"));

    let read = Request::builder()
        .method("GET")
        .uri("/v1/runs/task-1/run-1")
        .header("x-plaesy-owner", "alice")
        .body(Body::empty())
        .unwrap();
    let (status, persisted) = send(&app, read).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(persisted, completed);

    let forbidden = Request::builder()
        .method("GET")
        .uri("/v1/runs/task-1/run-1")
        .header("x-plaesy-owner", "bob")
        .body(Body::empty())
        .unwrap();
    let (status, _) = send(&app, forbidden).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

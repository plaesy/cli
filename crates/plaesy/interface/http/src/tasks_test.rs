use super::tasks_router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use std::fs;
use tower::ServiceExt;

async fn get_json(dir: std::path::PathBuf) -> (StatusCode, serde_json::Value) {
    let response = tasks_router(dir)
        .oneshot(Request::get("/v1/tasks").body(Body::empty()).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
    (status, serde_json::from_slice(&bytes).expect("json"))
}

#[tokio::test]
async fn missing_tasks_dir_lists_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (status, body) = get_json(dir.path().join("absent")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, serde_json::json!({ "tasks": [] }));
}

#[tokio::test]
async fn lists_task_folders_with_status() {
    let dir = tempfile::tempdir().expect("tempdir");
    let task = dir.path().join("doing").join("high_feature-chat-ws");
    fs::create_dir_all(&task).expect("mkdir");
    fs::write(task.join("task.md"), "# Chat ke WebSocket\n").expect("write");

    let (status, body) = get_json(dir.path().to_path_buf()).await;
    assert_eq!(status, StatusCode::OK);
    let tasks = body["tasks"].as_array().expect("tasks array");
    assert_eq!(tasks.len(), 1, "{body}");
    assert_eq!(tasks[0]["status"], "doing");
    assert_eq!(tasks[0]["name"], "high_feature-chat-ws");
}

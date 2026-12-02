//! `GET /v1/tasks`: daftar task proyek dari folder tasks (`<tasks_dir>/<status>/<nama>/task.md`).
//! Hanya membaca; tidak mengubah status atau berkas task.

use axum::{extract::State, http::StatusCode, response::IntoResponse, routing::get, Json, Router};
use plaesy_tasks::tasks::{list_all_tasks, TaskRef};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

/// Router daftar task. `tasks_dir` boleh belum ada: daftarnya kosong.
pub fn tasks_router(tasks_dir: PathBuf) -> Router {
    Router::new()
        .route("/v1/tasks", get(list_tasks))
        .with_state(Arc::new(tasks_dir))
}

async fn list_tasks(State(tasks_dir): State<Arc<PathBuf>>) -> impl IntoResponse {
    match list_all_tasks(&tasks_dir) {
        Ok(refs) => (StatusCode::OK, Json(json!({ "tasks": refs.iter().map(task_json).collect::<Vec<Value>>() }))),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "tasks_unavailable", "detail": error.to_string() })),
        ),
    }
}

fn task_json(task: &TaskRef) -> Value {
    json!({
        "spec": task.spec,
        "status": task.status.as_str(),
        "name": task.name,
        "title": task.title,
        "phase": task.phase,
    })
}

#[cfg(test)]
#[path = "tasks_test.rs"]
mod tasks_test;

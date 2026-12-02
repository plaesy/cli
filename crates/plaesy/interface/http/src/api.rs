//! REST `/v1` untuk klien realtime: status server, daftar dan isi thread chat, dan daftar task dari
//! vault.
//!
//! Rute:
//! - `GET /v1/status` versi, jumlah thread, dan apakah daftar task bisa dibaca
//! - `GET /v1/chat/threads` daftar thread dengan seq terakhir
//! - `GET /v1/chat/threads/{id}` event yang masih ada di buffer, `404` untuk thread yang tidak dikenal
//! - `GET /v1/tasks` daftar task dari vault (`503` bila vault tidak bisa dibaca)
//!
//! Semua rute di sini memerlukan `Authorization: Bearer`, diperiksa dengan verifier yang sama dengan
//! WebSocket. `/v1/health` tetap terbuka (lihat `lib.rs`). Pembacaan task dilakukan lewat
//! [`TaskSource`], sehingga crate ini tidak bergantung pada `plaesy-tasks`.

use crate::ws::{check_bearer, WsApp};
use crate::{timeout_middleware, ws::log::Event};
use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, Method, StatusCode},
    middleware,
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Arc;
use tower_http::cors::CorsLayer;

/// Sumber daftar task. Implementasinya ada di luar crate ini (lapisan CLI yang membaca vault).
pub trait TaskSource: Send + Sync {
    /// Semua task dari vault. `Err` berarti vault tidak bisa dibaca; detailnya tidak dikirim ke klien.
    ///
    /// # Errors
    ///
    /// Vault tidak ditemukan atau tidak bisa dibaca.
    fn list(&self) -> Result<Vec<TaskSummary>, String>;
}

/// Satu task untuk daftar REST. Bentuknya sama dengan kolom papan task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskSummary {
    pub spec: String,
    pub status: String,
    pub name: String,
    pub title: String,
    pub phase: String,
}

/// Keadaan bersama rute REST.
#[derive(Clone)]
pub struct ApiState {
    ws: WsApp,
    tasks: Arc<dyn TaskSource>,
    version: Arc<str>,
}

impl ApiState {
    /// `ws` menyediakan verifier dan log thread yang sama dengan endpoint WebSocket.
    #[must_use]
    pub fn new(ws: WsApp, tasks: Arc<dyn TaskSource>, version: impl Into<Arc<str>>) -> Self {
        Self {
            ws,
            tasks,
            version: version.into(),
        }
    }
}

/// Router REST `/v1`. `origins` adalah daftar origin browser yang boleh memanggil (CORS, exact match).
pub fn api_router(state: ApiState, origins: &[String]) -> Router {
    let allowed_origins: Vec<axum::http::HeaderValue> = origins
        .iter()
        .filter_map(|origin| axum::http::HeaderValue::from_str(origin).ok())
        .collect();
    Router::new()
        .route("/v1/status", get(status))
        .route("/v1/chat/threads", get(list_threads))
        .route("/v1/chat/threads/{id}", get(get_thread))
        .route("/v1/tasks", get(list_tasks))
        .with_state(state)
        .layer(middleware::from_fn(timeout_middleware))
        .layer(
            CorsLayer::new()
                .allow_origin(allowed_origins)
                .allow_methods([Method::GET])
                .allow_headers([header::AUTHORIZATION]),
        )
}

async fn status(State(state): State<ApiState>, headers: HeaderMap) -> Response {
    if let Err(response) = check_bearer(state.ws.verifier(), &headers) {
        return *response;
    }
    let tasks = Arc::clone(&state.tasks);
    let tasks_state = if run_blocking(move || tasks.list()).await.is_ok() {
        "ok"
    } else {
        "unavailable"
    };
    Json(json!({
        "ok": true,
        "version": &*state.version,
        "threads": state.ws.logs().summaries().len(),
        "tasks": tasks_state,
    }))
    .into_response()
}

async fn list_threads(State(state): State<ApiState>, headers: HeaderMap) -> Response {
    if let Err(response) = check_bearer(state.ws.verifier(), &headers) {
        return *response;
    }
    let threads: Vec<Value> = state
        .ws
        .logs()
        .summaries()
        .into_iter()
        .map(|(thread_id, latest_seq)| json!({ "thread_id": thread_id, "latest_seq": latest_seq }))
        .collect();
    Json(json!({ "threads": threads })).into_response()
}

async fn get_thread(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(response) = check_bearer(state.ws.verifier(), &headers) {
        return *response;
    }
    let Some(snapshot) = state.ws.logs().snapshot(&id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "thread tidak ditemukan" })),
        )
            .into_response();
    };
    let events: Vec<Value> = snapshot.events.iter().map(event_json).collect();
    Json(json!({
        "thread_id": id,
        "latest_seq": snapshot.latest,
        "truncated": snapshot.truncated,
        "events": events,
    }))
    .into_response()
}

async fn list_tasks(State(state): State<ApiState>, headers: HeaderMap) -> Response {
    if let Err(response) = check_bearer(state.ws.verifier(), &headers) {
        return *response;
    }
    let tasks = Arc::clone(&state.tasks);
    match run_blocking(move || tasks.list()).await {
        Ok(tasks) => Json(json!({ "tasks": tasks })).into_response(),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "vault tugas tidak tersedia" })),
        )
            .into_response(),
    }
}

/// Satu event sebagai JSON: `seq` dan notification lengkapnya. Baris yang tidak valid dikirim apa adanya
/// sebagai string, supaya tidak ada event yang hilang dari daftar.
fn event_json(event: &Event) -> Value {
    let message = serde_json::from_str::<Value>(&event.line)
        .unwrap_or_else(|_| Value::String(event.line.to_string()));
    json!({ "seq": event.seq, "message": message })
}

/// Menjalankan pembacaan task (sinkron, menyentuh disk) di luar runtime async.
async fn run_blocking(
    read: impl FnOnce() -> Result<Vec<TaskSummary>, String> + Send + 'static,
) -> Result<Vec<TaskSummary>, String> {
    tokio::task::spawn_blocking(read)
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
#[path = "api_test.rs"]
mod api_test;

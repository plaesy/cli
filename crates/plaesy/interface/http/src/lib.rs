//! Antarmuka HTTP untuk dokumen (ADR 0003: interface/http). Hanya memanggil port
//! `DocumentStore`; tidak mengenal SQLite atau berkas.
//!
//! Rute:
//! - `GET /v1/health`
//! - `GET /v1/ready` kesiapan store
//! - `GET /v1/documents/{kind}` daftar id untuk satu kind
//! - `GET|PUT|DELETE /v1/documents/{kind}/{id}`
//! - `POST /v1/validate`, `POST /v1/openapi`, `POST /v1/codegen/flow/{lang}`
//! - `POST /v1/runs`, `GET|POST /v1/runs/{task}/{run}[/{execute|cancel}]`
//! - `GET /v1/ws` realtime JSON-RPC (router terpisah, lihat [`ws::ws_router`])
//! - `GET /v1/status`, `GET /v1/chat/threads[/{id}]`, `GET /v1/tasks` (router terpisah, lihat
//!   [`api::api_router`]); semua memerlukan bearer token
//!
//! `kind` dikirim sebagai satu segmen dengan `/` di-encode (`flow-ir%2F1`).
//!
//! Setiap panggilan `DocumentStore` (sinkron) dijalankan di `spawn_blocking`
//! agar tidak menstall event-loop async. Middleware melindungi dari body yang
//! terlalu besar (`413`) dan permintaan yang terlalu lama (`503`), serta
//! menambahkan header `X-Request-ID` ke setiap respons.

use axum::{
    body::{to_bytes, Body},
    extract::{DefaultBodyLimit, Path, Request, State},
    http::{header, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use plaesy_service::port::{DocumentStore, StoreError};
use plaesy_service::validate::validate_document;
use plaesy_service::ValidationReport;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::timeout;
use tower_http::cors::CorsLayer;
use uuid::Uuid;

pub mod api;
pub mod auth;
pub mod bff;
pub mod tenancy;
pub mod ws;

pub mod runs;

/// Maksimum body permintaan yang diterima (64 KiB).
const MAX_BODY_BYTES: u64 = 64 * 1024;
/// Waktu tunggu maksimum per permintaan.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Nama header untuk ID permintaan.
const REQUEST_ID_HEADER: &str = "x-request-id";

pub type SharedStore = Arc<dyn DocumentStore + Send + Sync>;
pub type SharedRunExecutor = Arc<dyn plaesy_service::RunExecutionPort + Send + Sync>;

pub use runs::{run_router, run_router_with_cors};

pub fn router(store: SharedStore) -> Router {
    router_with_cors(store, &[])
}

/// Builds the document API router with a strict cross-origin allowlist.
///
/// Only the configured exact origins may use browser CORS. The allowed methods match
/// the document API and validation routes used by the web editor.
pub fn router_with_cors(store: SharedStore, origins: &[String]) -> Router {
    let allowed_origins: Vec<HeaderValue> = origins
        .iter()
        .filter_map(|origin| HeaderValue::from_str(origin).ok())
        .collect();
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/ready", get(ready))
        .route("/v1/documents/{kind}", get(list_documents))
        .route(
            "/v1/documents/{kind}/{id}",
            get(get_document).put(put_document).delete(delete_document),
        )
        .route("/v1/validate", post(validate_ir))
        .route("/v1/openapi", post(openapi))
        .route("/v1/codegen/flow/{lang}", post(codegen_flow))
        .with_state(store)
        // Batas yang membaca body sebenarnya (termasuk chunked, tanpa Content-Length).
        // Extractor `Json` menolaknya dengan 413 saat batas terlampaui.
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES as usize))
        .layer(
            CorsLayer::new()
                .allow_origin(allowed_origins)
                .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
                .allow_headers([
                    header::CONTENT_TYPE,
                    header::HeaderName::from_static("x-plaesy-owner"),
                ]),
        )
        // Layer terakhir adalah yang terluar: request_id paling luar (keluar pertama, kembali
        // terakhir), lalu timeout, lalu body limit. Urutan ini menjaga X-Request-ID di respons 413.
        .layer(middleware::from_fn(body_limit_middleware))
        .layer(middleware::from_fn(timeout_middleware))
        .layer(middleware::from_fn(request_id_middleware))
}

/// Menyiapkan tugas pemblokir (sinkron) di luar runtime async agar panggilan
/// `DocumentStore` yang panjang tidak menstall event-loop.
async fn run_blocking<F, T>(f: F) -> Result<T, StoreError>
where
    F: FnOnce() -> Result<T, StoreError> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| StoreError::Backend(format!("tugas pemblokir ditutup: {e}")))?
}

/// Middleware: menambah/mengisi header `X-Request-ID` pada setiap respons.
async fn request_id_middleware(request: Request, next: Next) -> Response {
    let request_id = request
        .headers()
        .get(REQUEST_ID_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(|s| s.to_owned())
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let mut response = next.run(request).await;
    if let Ok(value) = HeaderValue::from_str(&request_id) {
        response.headers_mut().insert(REQUEST_ID_HEADER, value);
    }
    response
}

/// Middleware: menolak body permintaan yang melebihi batas dengan `413`.
async fn body_limit_middleware(request: Request, next: Next) -> Response {
    if request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .is_some_and(|length| length > MAX_BODY_BYTES)
    {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({ "error": "body permintaan terlalu besar" })),
        )
            .into_response();
    }

    let (parts, body) = request.into_parts();
    let body = match to_bytes(body, MAX_BODY_BYTES as usize).await {
        Ok(body) => body,
        Err(_) => {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(json!({ "error": "body permintaan terlalu besar" })),
            )
                .into_response();
        }
    };

    next.run(Request::from_parts(parts, Body::from(body))).await
}

/// Middleware: membatalkan permintaan yang melebihi timeout dengan `503`.
pub(crate) async fn timeout_middleware(request: Request, next: Next) -> Response {
    match timeout(REQUEST_TIMEOUT, next.run(request)).await {
        Ok(response) => response,
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "waktu tunggu permintaan habis" })),
        )
            .into_response(),
    }
}

async fn health() -> Response {
    Json(json!({ "ok": true })).into_response()
}

/// Memeriksa kesiapan store dengan operasi baca ringan.
async fn ready(State(store): State<SharedStore>) -> Response {
    let store = Arc::clone(&store);
    match run_blocking(move || store.list("__readiness__")).await {
        Ok(_) => Json(json!({ "ok": true })).into_response(),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false })),
        )
            .into_response(),
    }
}

async fn list_documents(State(store): State<SharedStore>, Path(kind): Path<String>) -> Response {
    let store = Arc::clone(&store);
    let kind_for_response = kind.clone();
    match run_blocking(move || store.list(&kind)).await {
        Ok(ids) => Json(json!({ "kind": kind_for_response, "ids": ids })).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn get_document(
    State(store): State<SharedStore>,
    Path((kind, id)): Path<(String, String)>,
) -> Response {
    let store = Arc::clone(&store);
    match run_blocking(move || store.get(&kind, &id)).await {
        Ok(Some(document)) => Json(document).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "tidak ditemukan" })),
        )
            .into_response(),
        Err(error) => error_response(&error),
    }
}

async fn put_document(
    State(store): State<SharedStore>,
    Path((kind, id)): Path<(String, String)>,
    Json(document): Json<Value>,
) -> Response {
    let store = Arc::clone(&store);
    match run_blocking(move || store.put(&kind, &id, &document)).await {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn delete_document(
    State(store): State<SharedStore>,
    Path((kind, id)): Path<(String, String)>,
) -> Response {
    let store = Arc::clone(&store);
    match run_blocking(move || store.delete(&kind, &id)).await {
        Ok(existed) => Json(json!({ "deleted": existed })).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn validate_ir(Json(doc): Json<Value>) -> Response {
    let report: ValidationReport = validate_document(&doc);
    let valid = report.errors.is_empty();
    let errors: Vec<String> = report.errors.iter().map(ToString::to_string).collect();
    Json(json!({ "ir": report.ir, "valid": valid, "errors": errors })).into_response()
}

async fn openapi(Json(doc): Json<Value>) -> Response {
    match plaesy_domain_api::openapi::to_openapi(&doc) {
        Ok(spec) => Json(spec).into_response(),
        Err(errors) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "errors": errors })),
        )
            .into_response(),
    }
}

async fn codegen_flow(Path(lang): Path<String>, Json(doc): Json<Value>) -> Response {
    macro_rules! report_json {
        ($report:expr) => {
            json!({
                "mapped": $report.mapped.iter().map(|m| json!({ "module": m.module, "kind": m.kind })).collect::<Vec<_>>(),
                "lost": $report.lost.iter().map(|l| json!({ "module": l.module, "kind": l.kind, "reason": l.reason })).collect::<Vec<_>>(),
            })
        };
    }
    let generated: Result<(String, Value), String> = match lang.as_str() {
        "js" => plaesy_adapter_codegen_js::generate(&doc)
            .map(|g| (g.source, report_json!(g.report)))
            .map_err(|error| error.to_string()),
        "go" => plaesy_adapter_codegen_go::generate(&doc)
            .map(|g| (g.source, report_json!(g.report)))
            .map_err(|error| error.to_string()),
        other => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("bahasa {other:?} tidak didukung") })),
            )
                .into_response();
        }
    };
    match generated {
        Ok((source, report)) => Json(json!({ "source": source, "report": report })).into_response(),
        Err(error) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "errors": [error] })),
        )
            .into_response(),
    }
}

/// Memetakan galat port ke status HTTP. Kunci tidak valid menjadi 400, sisanya 500.
fn error_response(error: &StoreError) -> Response {
    let status = match error {
        StoreError::InvalidKey(_) => StatusCode::BAD_REQUEST,
        StoreError::Backend(_) | StoreError::UnsupportedSchema { .. } => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    (status, Json(json!({ "error": error.to_string() }))).into_response()
}

#[cfg(test)]
#[path = "http_test.rs"]
mod http_test;

#[cfg(test)]
#[path = "runs_test.rs"]
mod runs_test;

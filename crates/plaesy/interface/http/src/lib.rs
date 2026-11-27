//! Antarmuka HTTP untuk dokumen (ADR 0003: interface/http). Hanya memanggil port
//! `DocumentStore`; tidak mengenal SQLite atau berkas.
//!
//! Rute:
//! - `GET /v1/health` dan `GET /v1/ready` (ready memeriksa penyimpanan bisa dibaca)
//! - `GET /v1/documents/{kind}` daftar id untuk satu kind
//! - `GET|PUT|DELETE /v1/documents/{kind}/{id}`
//! - `POST /v1/validate`, `POST /v1/openapi`, `POST /v1/codegen/flow/{lang}`
//!
//! `kind` dikirim sebagai satu segmen dengan `/` di-encode (`flow-ir%2F1`).
//!
//! Setiap permintaan punya `x-request-id` (dipakai ulang bila valid, dibuat bila tidak).
//! Pemanggilan penyimpanan dan validasi berjalan di pool blocking, bukan di worker async.
//! Body dibatasi [`MAX_BODY_BYTES`] dan permintaan dibatasi [`REQUEST_TIMEOUT`].

use axum::{
    extract::{DefaultBodyLimit, Path, Request, State},
    http::{HeaderName, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use plaesy_service::port::{DocumentStore, StoreError};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Penyimpanan yang dipakai router. `Arc` agar bisa dibagikan ke setiap permintaan.
pub type SharedStore = Arc<dyn DocumentStore + Send + Sync>;

/// Ukuran body terbesar yang diterima (1 MiB). Lebih dari itu dijawab 413.
pub const MAX_BODY_BYTES: usize = 1024 * 1024;
/// Batas waktu satu permintaan. Lebih dari itu dijawab 408.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Nama header korelasi permintaan.
pub const REQUEST_ID_HEADER: &str = "x-request-id";
/// Kind yang dipakai `/v1/ready` untuk memeriksa bahwa penyimpanan bisa dibaca.
const READY_PROBE_KIND: &str = "ready-probe/1";

/// Membangun router untuk `store`, dengan batas body, timeout, dan request id.
pub fn router(store: SharedStore) -> Router {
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
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn_with_state(
            REQUEST_TIMEOUT,
            enforce_timeout,
        ))
        .layer(middleware::from_fn(attach_request_id))
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true }))
}

async fn ready(State(store): State<SharedStore>) -> Response {
    match store_call(store, |s| s.list(READY_PROBE_KIND)).await {
        Ok(_) => Json(json!({ "ok": true })).into_response(),
        Err(error) => {
            log_store_error(&error);
            error_json(StatusCode::SERVICE_UNAVAILABLE, "penyimpanan belum siap")
        }
    }
}

async fn list_documents(State(store): State<SharedStore>, Path(kind): Path<String>) -> Response {
    let echo = kind.clone();
    match store_call(store, move |s| s.list(&kind)).await {
        Ok(ids) => Json(json!({ "kind": echo, "ids": ids })).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn get_document(
    State(store): State<SharedStore>,
    Path((kind, id)): Path<(String, String)>,
) -> Response {
    match store_call(store, move |s| s.get(&kind, &id)).await {
        Ok(Some(document)) => Json(document).into_response(),
        Ok(None) => error_json(StatusCode::NOT_FOUND, "tidak ditemukan"),
        Err(error) => error_response(&error),
    }
}

async fn put_document(
    State(store): State<SharedStore>,
    Path((kind, id)): Path<(String, String)>,
    Json(document): Json<Value>,
) -> Response {
    match store_call(store, move |s| s.put(&kind, &id, &document)).await {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn delete_document(
    State(store): State<SharedStore>,
    Path((kind, id)): Path<(String, String)>,
) -> Response {
    match store_call(store, move |s| s.delete(&kind, &id)).await {
        Ok(existed) => Json(json!({ "deleted": existed })).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn validate_ir(Json(doc): Json<Value>) -> Response {
    let report = match tokio::task::spawn_blocking(move || {
        plaesy_service::validate::validate_document(&doc)
    })
    .await
    {
        Ok(report) => report,
        Err(_) => return internal_error(),
    };
    let valid = report.errors.is_empty();
    let errors: Vec<String> = report.errors.iter().map(ToString::to_string).collect();
    Json(json!({ "ir": report.ir, "valid": valid, "errors": errors })).into_response()
}

async fn openapi(Json(doc): Json<Value>) -> Response {
    let outcome =
        match tokio::task::spawn_blocking(move || plaesy_domain_api::openapi::to_openapi(&doc))
            .await
        {
            Ok(outcome) => outcome,
            Err(_) => return internal_error(),
        };
    match outcome {
        Ok(spec) => Json(spec).into_response(),
        Err(errors) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "errors": errors })),
        )
            .into_response(),
    }
}

async fn codegen_flow(Path(lang): Path<String>, Json(doc): Json<Value>) -> Response {
    let language = lang.clone();
    let outcome = match tokio::task::spawn_blocking(move || generate_flow(&language, &doc)).await {
        Ok(outcome) => outcome,
        Err(_) => return internal_error(),
    };
    match outcome {
        None => error_json(
            StatusCode::NOT_FOUND,
            &format!("bahasa {lang:?} tidak didukung"),
        ),
        Some(Ok((source, report))) => {
            Json(json!({ "source": source, "report": report })).into_response()
        }
        Some(Err(error)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "errors": [error] })),
        )
            .into_response(),
    }
}

/// Menghasilkan kode untuk satu bahasa. `None` berarti bahasa tidak didukung.
fn generate_flow(lang: &str, doc: &Value) -> Option<Result<(String, Value), String>> {
    // Setiap bahasa punya tipe Report sendiri, jadi laporan diubah ke JSON per arm.
    macro_rules! report_json {
        ($report:expr) => {
            json!({
                "mapped": $report.mapped.iter().map(|m| json!({ "module": m.module, "kind": m.kind })).collect::<Vec<_>>(),
                "lost": $report.lost.iter().map(|l| json!({ "module": l.module, "kind": l.kind, "reason": l.reason })).collect::<Vec<_>>(),
            })
        };
    }
    match lang {
        "js" => Some(
            plaesy_adapter_codegen_js::generate(doc)
                .map(|g| (g.source, report_json!(g.report)))
                .map_err(|error| error.to_string()),
        ),
        "go" => Some(
            plaesy_adapter_codegen_go::generate(doc)
                .map(|g| (g.source, report_json!(g.report)))
                .map_err(|error| error.to_string()),
        ),
        _ => None,
    }
}

/// Menjalankan satu panggilan `DocumentStore` di pool blocking. Panik atau pembatalan tugas
/// menjadi galat backend, bukan membuat worker async ikut berhenti.
async fn store_call<T, F>(store: SharedStore, work: F) -> Result<T, StoreError>
where
    T: Send + 'static,
    F: FnOnce(&(dyn DocumentStore + Send + Sync)) -> Result<T, StoreError> + Send + 'static,
{
    match tokio::task::spawn_blocking(move || work(&*store)).await {
        Ok(result) => result,
        Err(_) => Err(StoreError::Backend("tugas penyimpanan gagal".to_owned())),
    }
}

/// Memberi batas waktu satu permintaan. Melewati `limit` dijawab 408.
async fn enforce_timeout(
    axum::extract::State(limit): axum::extract::State<Duration>,
    request: Request,
    next: Next,
) -> Response {
    match tokio::time::timeout(limit, next.run(request)).await {
        Ok(response) => response,
        Err(_) => error_json(
            StatusCode::REQUEST_TIMEOUT,
            "permintaan melewati batas waktu",
        ),
    }
}

/// Memakai `x-request-id` dari klien bila formatnya aman, dan membuat yang baru bila tidak.
/// Id dikembalikan di header respons, termasuk untuk galat.
async fn attach_request_id(request: Request, next: Next) -> Response {
    let id = incoming_request_id(&request).unwrap_or_else(new_request_id);
    let mut response = next.run(request).await;
    let value = HeaderValue::from_str(&id).unwrap_or_else(|_| HeaderValue::from_static("invalid"));
    response
        .headers_mut()
        .insert(HeaderName::from_static(REQUEST_ID_HEADER), value);
    response
}

static REQUEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn incoming_request_id(request: &Request) -> Option<String> {
    let value = request.headers().get(REQUEST_ID_HEADER)?.to_str().ok()?;
    let safe = !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    safe.then(|| value.to_owned())
}

fn new_request_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let sequence = REQUEST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("{nanos:x}-{sequence:x}")
}

/// Memetakan galat port ke status HTTP. Kunci tidak valid menjadi 400. Galat penyimpanan
/// dicatat di stderr dan dijawab generik, supaya path atau detail DB tidak bocor ke klien.
fn error_response(error: &StoreError) -> Response {
    match error {
        StoreError::InvalidKey(_) => error_json(StatusCode::BAD_REQUEST, &error.to_string()),
        StoreError::Backend(_) | StoreError::UnsupportedSchema { .. } => {
            log_store_error(error);
            internal_error()
        }
    }
}

fn internal_error() -> Response {
    error_json(StatusCode::INTERNAL_SERVER_ERROR, "kesalahan internal")
}

fn error_json(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn log_store_error(error: &StoreError) {
    eprintln!(
        "{}",
        json!({ "level": "error", "event": "store_error", "detail": error.to_string() })
    );
}

#[cfg(test)]
#[path = "http_test.rs"]
mod http_test;

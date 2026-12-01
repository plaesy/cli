//! Endpoint WebSocket realtime (prototipe): `GET /v1/ws`, protokol JSON-RPC 2.0 di atas
//! WebSocket. Spesifikasi protokol ada di `docs/platform/realtime-ws-rpc.md`.
//!
//! Handshake ditolak sebelum upgrade: token `Authorization: Bearer` diverifikasi lewat
//! [`Verifier`] yang sama dengan API tenancy (`401`), lalu header `Origin` harus ada dan cocok
//! dengan daftar izin (`403`). Router ini tidak memakai middleware timeout HTTP karena koneksi
//! WebSocket hidup lama.
//!
//! Balasan dummy: `chat.send` mengembalikan kata-kata dari `text` satu per satu sebagai
//! notification `chat.delta`, lalu response akhir. Model tidak dipanggil.

use crate::auth::Verifier;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

/// Batas ukuran satu pesan WebSocket, sama dengan batas body HTTP (64 KiB).
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;

/// Kapasitas antrean keluaran per koneksi.
const OUTBOUND_CAPACITY: usize = 64;

/// Jeda default antara dua delta `chat.delta`.
const DEFAULT_CHUNK_DELAY: Duration = Duration::from_millis(30);

/// JSON-RPC 2.0: `-32700` parse error.
pub const ERR_PARSE: i64 = -32700;
/// JSON-RPC 2.0: `-32600` invalid request.
pub const ERR_INVALID_REQUEST: i64 = -32600;
/// JSON-RPC 2.0: `-32601` method not found.
pub const ERR_METHOD_NOT_FOUND: i64 = -32601;
/// JSON-RPC 2.0: `-32602` invalid params.
pub const ERR_INVALID_PARAMS: i64 = -32602;
/// Galat server (rentang -32000..-32099): thread sudah punya aliran aktif.
pub const ERR_THREAD_BUSY: i64 = -32000;
/// Permintaan dibatalkan lewat `chat.cancel` (konvensi LSP).
pub const ERR_CANCELLED: i64 = -32800;

/// Keadaan bersama endpoint WebSocket.
#[derive(Clone)]
pub struct WsApp {
    verifier: Arc<Verifier>,
    allowed_origins: Arc<[String]>,
    chunk_delay: Duration,
}

impl WsApp {
    /// Membuat keadaan endpoint. `allowed_origins` dicocokkan persis (tanpa normalisasi).
    /// Daftar kosong berarti semua origin ditolak.
    #[must_use]
    pub fn new(verifier: Arc<Verifier>, allowed_origins: Vec<String>) -> Self {
        Self {
            verifier,
            allowed_origins: allowed_origins.into(),
            chunk_delay: DEFAULT_CHUNK_DELAY,
        }
    }

    /// Mengganti jeda antar delta. Dipakai tes agar aliran cukup cepat.
    #[must_use]
    pub fn with_chunk_delay(mut self, delay: Duration) -> Self {
        self.chunk_delay = delay;
        self
    }
}

/// Router endpoint WebSocket. Gabungkan ke router utama dengan `Router::merge`.
pub fn ws_router(app: WsApp) -> Router {
    Router::new()
        .route("/v1/ws", get(ws_handler))
        .with_state(app)
}

async fn ws_handler(
    State(app): State<WsApp>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if let Err(response) = authorize(&app, &headers) {
        return *response;
    }
    upgrade
        .max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| session(socket, app))
}

/// Memeriksa token dan origin. Dipanggil sebelum upgrade, sehingga penolakan berupa respons HTTP biasa.
fn authorize(app: &WsApp, headers: &HeaderMap) -> Result<(), Box<Response>> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or("");
    if app.verifier.verify(token).is_err() {
        return Err(Box::new(
            (
                StatusCode::UNAUTHORIZED,
                [(header::WWW_AUTHENTICATE, "Bearer")],
                Json(json!({ "error": "unauthorized" })),
            )
                .into_response(),
        ));
    }

    let origin = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok());
    match origin {
        Some(origin) if app.allowed_origins.iter().any(|allowed| allowed == origin) => Ok(()),
        _ => Err(Box::new(
            (
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "origin not allowed" })),
            )
                .into_response(),
        )),
    }
}

/// Aliran `chat.send` yang sedang berjalan. Pengirim `_cancel` tidak pernah dikirim lewat; cukup
/// dijatuhkan (saat dihapus dari peta) untuk membatalkan aliran, karena penerimanya lalu gagal.
struct ActiveStream {
    request_id: Value,
    _cancel: oneshot::Sender<()>,
}

/// Aliran aktif per koneksi, dikunci per `thread_id`.
type Active = Arc<Mutex<HashMap<String, ActiveStream>>>;

fn lock(active: &Active) -> MutexGuard<'_, HashMap<String, ActiveStream>> {
    active.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn session(socket: WebSocket, app: WsApp) {
    let (mut sink, mut stream) = socket.split();
    let (out_tx, mut out_rx) = mpsc::channel::<String>(OUTBOUND_CAPACITY);
    tokio::spawn(async move {
        while let Some(line) = out_rx.recv().await {
            if sink.send(Message::Text(line.into())).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });

    let active: Active = Arc::default();
    let _ = out_tx
        .send(notification(
            "notification",
            json!({ "message": "connected" }),
        ))
        .await;

    while let Some(incoming) = stream.next().await {
        match incoming {
            Ok(Message::Text(text)) => handle_text(text.as_str(), &app, &out_tx, &active).await,
            Ok(Message::Binary(_)) => {
                let _ = out_tx
                    .send(error_line(
                        Value::Null,
                        ERR_INVALID_REQUEST,
                        "binary messages are not supported",
                    ))
                    .await;
            }
            Ok(Message::Close(_)) | Err(_) => break,
            Ok(Message::Ping(_) | Message::Pong(_)) => {}
        }
    }

    // Koneksi selesai: menjatuhkan pengirim membatalkan semua aliran yang masih berjalan.
    lock(&active).clear();
    drop(out_tx);
}

/// Menangani satu pesan teks masuk: parse, validasi envelope JSON-RPC, lalu dispatch.
async fn handle_text(text: &str, app: &WsApp, out: &mpsc::Sender<String>, active: &Active) {
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => {
            let _ = out
                .send(error_line(Value::Null, ERR_PARSE, "parse error"))
                .await;
            return;
        }
    };
    let Value::Object(object) = value else {
        let _ = out
            .send(error_line(
                Value::Null,
                ERR_INVALID_REQUEST,
                "request must be a single JSON object (batches are not supported)",
            ))
            .await;
        return;
    };

    // Pesan tanpa `id` adalah notification: server tidak membalas dan tidak menjalankannya.
    let Some(id) = object.get("id").cloned() else {
        return;
    };
    if !matches!(id, Value::String(_) | Value::Number(_)) {
        let _ = out
            .send(error_line(
                Value::Null,
                ERR_INVALID_REQUEST,
                "id must be a string or a number",
            ))
            .await;
        return;
    }
    if object.get("jsonrpc") != Some(&json!("2.0")) {
        let _ = out
            .send(error_line(
                id,
                ERR_INVALID_REQUEST,
                "jsonrpc must be \"2.0\"",
            ))
            .await;
        return;
    }
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        let _ = out
            .send(error_line(
                id,
                ERR_INVALID_REQUEST,
                "method must be a string",
            ))
            .await;
        return;
    };
    let params = object.get("params").cloned().unwrap_or(Value::Null);

    match method {
        "chat.send" => start_send(id, &params, app, out, active).await,
        "chat.cancel" => cancel(id, &params, out, active).await,
        _ => {
            let _ = out
                .send(error_line(id, ERR_METHOD_NOT_FOUND, "method not found"))
                .await;
        }
    }
}

async fn start_send(
    id: Value,
    params: &Value,
    app: &WsApp,
    out: &mpsc::Sender<String>,
    active: &Active,
) {
    let Some(thread_id) = params
        .get("thread_id")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
    else {
        let _ = out
            .send(error_line(
                id,
                ERR_INVALID_PARAMS,
                "thread_id must be a non-empty string",
            ))
            .await;
        return;
    };
    let Some(text) = params
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        let _ = out
            .send(error_line(id, ERR_INVALID_PARAMS, "text must be a string"))
            .await;
        return;
    };

    let (cancel_tx, cancel_rx) = oneshot::channel();
    let busy = {
        let mut map = lock(active);
        if map.contains_key(&thread_id) {
            true
        } else {
            map.insert(
                thread_id.clone(),
                ActiveStream {
                    request_id: id.clone(),
                    _cancel: cancel_tx,
                },
            );
            false
        }
    };
    if busy {
        let _ = out
            .send(error_line(
                id,
                ERR_THREAD_BUSY,
                "thread already has an active stream",
            ))
            .await;
        return;
    }

    tokio::spawn(stream_reply(StreamJob {
        id,
        thread_id,
        text,
        delay: app.chunk_delay,
        out: out.clone(),
        active: Arc::clone(active),
        cancel: cancel_rx,
    }));
}

/// Argumen tugas streaming, dikelompokkan agar tanda tangan fungsinya tetap pendek.
struct StreamJob {
    id: Value,
    thread_id: String,
    text: String,
    delay: Duration,
    out: mpsc::Sender<String>,
    active: Active,
    cancel: oneshot::Receiver<()>,
}

/// Mengirim delta per kata, lalu response akhir. Pembatalan (atau koneksi tertutup) menggantinya
/// dengan galat `-32800`.
async fn stream_reply(job: StreamJob) {
    let StreamJob {
        id,
        thread_id,
        text,
        delay,
        out,
        active,
        mut cancel,
    } = job;

    let words: Vec<&str> = text.split_whitespace().collect();
    for (index, word) in words.iter().enumerate() {
        tokio::select! {
            // Pengirim dijatuhkan (chat.cancel atau koneksi tutup): Err juga berarti batal.
            _ = &mut cancel => {
                let _ = out.send(error_line(id, ERR_CANCELLED, "request cancelled")).await;
                return;
            }
            () = tokio::time::sleep(delay) => {}
        }
        let delta = if index == 0 {
            (*word).to_owned()
        } else {
            format!(" {word}")
        };
        let line = notification(
            "chat.delta",
            json!({ "request_id": id, "thread_id": thread_id, "delta": delta }),
        );
        if out.send(line).await.is_err() {
            remove_if_same(&active, &thread_id, &id);
            return;
        }
    }

    remove_if_same(&active, &thread_id, &id);
    let _ = out
        .send(result_line(
            id,
            json!({ "thread_id": thread_id, "text": words.join(" ") }),
        ))
        .await;
}

fn remove_if_same(active: &Active, thread_id: &str, id: &Value) {
    let mut map = lock(active);
    if map
        .get(thread_id)
        .is_some_and(|stream| &stream.request_id == id)
    {
        map.remove(thread_id);
    }
}

async fn cancel(id: Value, params: &Value, out: &mpsc::Sender<String>, active: &Active) {
    let Some(thread_id) = params
        .get("thread_id")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
    else {
        let _ = out
            .send(error_line(
                id,
                ERR_INVALID_PARAMS,
                "thread_id must be a non-empty string",
            ))
            .await;
        return;
    };
    // Menghapus entri menjatuhkan pengirim `cancel`, sehingga aliran berhenti.
    let cancelled = lock(active).remove(thread_id).is_some();
    let _ = out
        .send(result_line(
            id,
            json!({ "thread_id": thread_id, "cancelled": cancelled }),
        ))
        .await;
}

fn result_line(id: Value, result: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
}

fn error_line(id: Value, code: i64, message: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
    .to_string()
}

fn notification(method: &str, params: Value) -> String {
    json!({ "jsonrpc": "2.0", "method": method, "params": params }).to_string()
}

#[cfg(test)]
#[path = "ws_test.rs"]
mod ws_test;

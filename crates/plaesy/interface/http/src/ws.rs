//! Endpoint WebSocket realtime (prototipe): `GET /v1/ws`, protokol JSON-RPC 2.0 di atas
//! WebSocket. Spesifikasi protokol ada di `docs/platform/realtime-ws-rpc.md`.
//!
//! Handshake ditolak sebelum upgrade: token `Authorization: Bearer` diverifikasi lewat
//! [`Verifier`] yang sama dengan API tenancy (`401`), lalu header `Origin` harus ada dan cocok
//! dengan daftar izin (`403`). Router ini tidak memakai middleware timeout HTTP karena koneksi
//! WebSocket hidup lama.
//!
//! Event per thread (`chat.delta`, `chat.done`, `chat.cancelled`) diberi `seq` naik dan disimpan
//! di [`log`]. Klien yang putus bisa menyambung lagi lalu meminta `session.resume`. Stream
//! `chat.send` tetap berjalan walaupun koneksinya putus. `client_msg_id` membuat pengiriman
//! ulang tidak diproses dua kali.
//!
//! Balasan dummy: `chat.send` mengembalikan kata-kata dari `text` satu per satu. Model tidak
//! dipanggil.

pub mod log;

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
use log::{Event, Limits, Logs, Outcome, Pending};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::{interval_at, Instant};

/// Batas ukuran satu pesan WebSocket, sama dengan batas body HTTP (64 KiB).
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;

/// Kapasitas antrean keluaran per koneksi.
const OUTBOUND_CAPACITY: usize = 64;

/// Jeda default antara dua delta `chat.delta`.
const DEFAULT_CHUNK_DELAY: Duration = Duration::from_millis(30);

/// Jarak heartbeat ping. Koneksi yang belum membalas pong sampai tik berikutnya ditutup.
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(20);

/// Panjang maksimum `client_msg_id` dalam byte.
const MAX_CLIENT_MSG_ID_BYTES: usize = 128;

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

/// Galat ketika sumber balasan (model) gagal. Pesan detail tidak dikirim ke klien.
pub const ERR_MODEL_REPLY: i64 = -32003;

/// Sumber balasan chat. Mode lokal memasang implementasi yang memanggil model sesuai pengaturan.
/// Tanpa sumber, chat menggemakan pesan (hanya dipakai tes).
/// Pilihan per pesan dari composer: model dan mode berpikir. `None` memakai pengaturan tersimpan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplyOptions {
    pub model: Option<String>,
    pub thinking: Option<Thinking>,
}

/// Tingkat penalaran per pesan. `Off` mematikan penalaran; tiap tingkat lain memberi budget yang lebih besar
/// (pemetaan ke token ada di CLI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thinking {
    Off,
    Low,
    Medium,
    High,
}

impl Thinking {
    /// Teks dari klien: `off`, `low`, `medium` (atau `med`), `high`. Tidak peka huruf besar.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "low" => Some(Self::Low),
            "medium" | "med" => Some(Self::Medium),
            "high" => Some(Self::High),
            _ => None,
        }
    }

    /// Nilai `thinking: true/false` dari klien lama: `true` berarti sedang, `false` berarti mati.
    #[must_use]
    pub fn from_flag(enabled: bool) -> Self {
        if enabled {
            Self::Medium
        } else {
            Self::Off
        }
    }
}

pub trait ChatReply: Send + Sync {
    /// Balasan untuk satu pesan pengguna. Dipanggil di thread blocking.
    ///
    /// # Errors
    ///
    /// Model tidak bisa dihubungi, pengaturan kurang, atau balasan kosong.
    fn reply(&self, prompt: &str) -> Result<String, String>;

    /// Balasan dengan langkah yang bisa diamati (tool, hasil tool). `emit` menerbitkan event
    /// `chat.*` tambahan dengan nama dan payload. Default: tanpa langkah, sama dengan `reply`.
    ///
    /// # Errors
    ///
    /// Sama dengan [`ChatReply::reply`].
    fn reply_with_events(
        &self,
        prompt: &str,
        options: &ReplyOptions,
        emit: &mut dyn FnMut(&str, serde_json::Value),
        approve: &mut dyn FnMut(serde_json::Value) -> bool,
    ) -> Result<String, String> {
        // Sumber sederhana tanpa pilihan per pesan mengabaikan `options`.
        let _ = (options, emit, approve);
        self.reply(prompt)
    }
}

/// Batas tunggu keputusan pengguna. Habis waktunya, tool ditolak.
pub const APPROVAL_TIMEOUT: Duration = Duration::from_secs(300);

/// Keadaan bersama endpoint WebSocket.
#[derive(Clone)]
pub struct WsApp {
    /// `None` only in the loopback-only local mode (`plaesy web start`), where access is limited by
    /// the bind address and the Host/Origin checks, not by a token.
    verifier: Option<Arc<Verifier>>,
    allowed_origins: Arc<[String]>,
    chunk_delay: Duration,
    heartbeat: Duration,
    logs: Arc<Logs>,
    /// Sumber balasan model. `None` berarti pesan digemakan.
    reply: Option<Arc<dyn ChatReply>>,
    /// Riwayat thread. `None` berarti thread tidak disimpan di server.
    threads: Option<Arc<dyn ThreadBook>>,
}

/// Penyimpanan riwayat thread (lihat `plaesy_interface_cli::chat_threads`). Opsional: tanpa ini thread
/// hanya hidup di browser. Nilai balik memakai JSON supaya crate ini tidak bergantung pada tipe penyimpanan.
pub trait ThreadBook: Send + Sync {
    /// Mencatat satu pesan (`user` atau `assistant`). Pemanggil mengabaikan galat: chat tetap berjalan.
    fn record(&self, thread_id: &str, role: &str, text: &str) -> Result<(), String>;
    /// Daftar thread terbaru dulu, paling banyak `limit`.
    fn list(&self, limit: usize) -> Result<Value, String>;
    /// Satu thread beserta pesannya.
    fn get(&self, thread_id: &str) -> Result<Value, String>;
    /// Thread yang punya pesan berisi `query`.
    fn search(&self, query: &str, limit: usize) -> Result<Value, String>;
    /// Menghapus satu thread. Hasil berisi `deleted`.
    fn delete(&self, thread_id: &str) -> Result<Value, String>;
    /// Menyimpan frame event terurut untuk pemulihan transcript setelah restart.
    fn record_event(&self, _thread_id: &str, _event: &str) -> Result<(), String> {
        Ok(())
    }
    /// Mengambil frame event terurut untuk satu thread.
    fn events(&self, _thread_id: &str) -> Result<Value, String> {
        Ok(json!({ "events": [] }))
    }
}

impl WsApp {
    /// Membuat keadaan endpoint. `allowed_origins` dicocokkan persis (tanpa normalisasi).
    /// Daftar kosong berarti semua origin ditolak.
    #[must_use]
    pub fn new(verifier: Arc<Verifier>, allowed_origins: Vec<String>) -> Self {
        Self::with_access(Some(verifier), allowed_origins)
    }

    /// Keadaan untuk mode lokal tanpa token. Hanya boleh dipasang di bind loopback; pemanggil
    /// bertanggung jawab atas itu.
    #[must_use]
    pub fn loopback(allowed_origins: Vec<String>) -> Self {
        Self::with_access(None, allowed_origins)
    }

    fn with_access(verifier: Option<Arc<Verifier>>, allowed_origins: Vec<String>) -> Self {
        Self {
            verifier,
            allowed_origins: allowed_origins.into(),
            chunk_delay: DEFAULT_CHUNK_DELAY,
            heartbeat: HEARTBEAT_INTERVAL,
            logs: Arc::new(Logs::new(Limits::default())),
            reply: None,
            threads: None,
        }
    }

    /// Memasang sumber balasan model. Chat berikutnya memakai balasannya, bukan gema pesan.
    #[must_use]
    pub fn with_reply(mut self, reply: Arc<dyn ChatReply>) -> Self {
        self.reply = Some(reply);
        self
    }

    /// Memasang riwayat thread. Pesan chat dicatat, dan `chat.threads.list`, `chat.thread.get`,
    /// `chat.thread.delete`, serta `chat.search` menjawab dari penyimpanan ini.
    #[must_use]
    pub fn with_threads(mut self, threads: Arc<dyn ThreadBook>) -> Self {
        self.threads = Some(threads);
        self
    }

    /// Mengganti jeda antar delta. Dipakai tes agar aliran cukup cepat.
    #[must_use]
    pub fn with_chunk_delay(mut self, delay: Duration) -> Self {
        self.chunk_delay = delay;
        self
    }

    /// Mengganti jarak heartbeat. Dipakai tes.
    #[must_use]
    pub fn with_heartbeat(mut self, interval: Duration) -> Self {
        self.heartbeat = interval;
        self
    }

    /// Mengganti batas buffer replay per thread. Membuat log baru yang kosong.
    #[must_use]
    pub fn with_buffer_limits(mut self, limits: Limits) -> Self {
        self.logs = Arc::new(Logs::new(limits));
        self
    }

    /// Memeriksa token untuk rute REST dan WebSocket. Mode lokal tanpa verifier menerima semua
    /// permintaan; bind loopback menjadi batasnya.
    pub(crate) fn check_access(&self, headers: &HeaderMap) -> Result<(), Box<Response>> {
        match &self.verifier {
            Some(verifier) => check_bearer(verifier, headers),
            None => Ok(()),
        }
    }

    /// Log thread yang dibagi dengan koneksi WebSocket.
    pub(crate) fn logs(&self) -> &Logs {
        &self.logs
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
    app.check_access(headers)?;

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

/// Memeriksa `Authorization: Bearer <token>` dengan verifier yang sama dengan rute tenancy. Dipakai
/// juga oleh rute REST `/v1` di [`crate::api`]. Penolakan berupa `401` dengan `WWW-Authenticate`.
pub(crate) fn check_bearer(verifier: &Verifier, headers: &HeaderMap) -> Result<(), Box<Response>> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or("");
    if verifier.verify(token).is_err() {
        return Err(Box::new(
            (
                StatusCode::UNAUTHORIZED,
                [(header::WWW_AUTHENTICATE, "Bearer")],
                Json(json!({ "error": "unauthorized" })),
            )
                .into_response(),
        ));
    }
    Ok(())
}

/// Keluaran ke writer: teks JSON atau ping heartbeat.
enum Outbound {
    Text(String),
    Ping,
}

/// Satu koneksi: pengirim keluaran dan langganan thread (satu forwarder per thread).
struct Connection {
    app: WsApp,
    out: mpsc::Sender<Outbound>,
    subs: HashMap<String, JoinHandle<()>>,
}

async fn session(socket: WebSocket, app: WsApp) {
    let (mut sink, mut stream) = socket.split();
    let (out_tx, mut out_rx) = mpsc::channel::<Outbound>(OUTBOUND_CAPACITY);
    tokio::spawn(async move {
        while let Some(item) = out_rx.recv().await {
            let message = match item {
                Outbound::Text(text) => Message::Text(text.into()),
                Outbound::Ping => Message::Ping(Vec::new().into()),
            };
            if sink.send(message).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });

    let heartbeat = app.heartbeat;
    let mut conn = Connection {
        app,
        out: out_tx,
        subs: HashMap::new(),
    };
    conn.send(notification(
        "notification",
        json!({ "message": "connected" }),
    ))
    .await;

    let mut ticker = interval_at(Instant::now() + heartbeat, heartbeat);
    let mut awaiting_pong = false;
    loop {
        tokio::select! {
            _ = ticker.tick() => {
                // Ping dari tik sebelumnya belum dibalas: koneksi dianggap mati.
                if awaiting_pong {
                    break;
                }
                awaiting_pong = true;
                if conn.out.send(Outbound::Ping).await.is_err() {
                    break;
                }
            }
            incoming = stream.next() => match incoming {
                Some(Ok(Message::Text(text))) => conn.handle_text(text.as_str()).await,
                Some(Ok(Message::Binary(_))) => {
                    conn.send(error_line(
                        Value::Null,
                        ERR_INVALID_REQUEST,
                        "binary messages are not supported",
                    ))
                    .await;
                }
                Some(Ok(Message::Pong(_))) => awaiting_pong = false,
                Some(Ok(Message::Ping(_))) => {}
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
            }
        }
    }

    // Langganan dihentikan, tetapi aliran `chat.send` yang berjalan tidak dibatalkan:
    // klien bisa menyambung lagi dan mengambil sisanya lewat `session.resume`.
    for (_, handle) in conn.subs.drain() {
        handle.abort();
    }
}

impl Connection {
    async fn send(&self, line: String) {
        let _ = self.out.send(Outbound::Text(line)).await;
    }

    async fn handle_text(&mut self, text: &str) {
        let value: Value = match serde_json::from_str(text) {
            Ok(value) => value,
            Err(_) => {
                self.send(error_line(Value::Null, ERR_PARSE, "parse error"))
                    .await;
                return;
            }
        };
        let Value::Object(object) = value else {
            self.send(error_line(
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
            self.send(error_line(
                Value::Null,
                ERR_INVALID_REQUEST,
                "id must be a string or a number",
            ))
            .await;
            return;
        }
        if object.get("jsonrpc") != Some(&json!("2.0")) {
            self.send(error_line(
                id,
                ERR_INVALID_REQUEST,
                "jsonrpc must be \"2.0\"",
            ))
            .await;
            return;
        }
        let Some(method) = object.get("method").and_then(Value::as_str) else {
            self.send(error_line(
                id,
                ERR_INVALID_REQUEST,
                "method must be a string",
            ))
            .await;
            return;
        };
        let params = object.get("params").cloned().unwrap_or(Value::Null);

        match method {
            "chat.send" => self.start_send(id, &params).await,
            "chat.cancel" => self.cancel(id, &params).await,
            "chat.approve" => self.approve(id, &params).await,
            "session.resume" => self.resume(id, &params).await,
            "chat.threads.list" | "chat.thread.get" | "chat.thread.delete" | "chat.search" => {
                self.thread_call(id, method, &params).await;
            }
            _ => {
                self.send(error_line(id, ERR_METHOD_NOT_FOUND, "method not found"))
                    .await;
            }
        }
    }

    /// Riwayat thread. Tanpa penyimpanan, daftar dan pencarian kosong, sedangkan ambil dan hapus menolak.
    async fn thread_call(&mut self, id: Value, method: &str, params: &Value) {
        let Some(book) = self.app.threads.clone() else {
            let line = match method {
                "chat.threads.list" | "chat.search" => result_line(id, json!({ "threads": [] })),
                _ => error_line(
                    id,
                    ERR_INVALID_REQUEST,
                    "riwayat thread tidak aktif di server ini",
                ),
            };
            self.send(line).await;
            return;
        };
        let limit = params
            .get("limit")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(50);
        let outcome = match method {
            "chat.threads.list" => book.list(limit),
            "chat.search" => match params.get("query").and_then(Value::as_str) {
                Some(query) => book.search(query, limit),
                None => Err("query harus berupa string".to_owned()),
            },
            "chat.thread.get" => match thread_id_param(params) {
                Some(thread_id) => book.get(&thread_id),
                None => Err("thread_id harus berupa string tidak kosong".to_owned()),
            },
            _ => match thread_id_param(params) {
                Some(thread_id) => book.delete(&thread_id),
                None => Err("thread_id harus berupa string tidak kosong".to_owned()),
            },
        };
        let line = match outcome {
            Ok(value) => result_line(id, value),
            Err(message) => error_line(id, ERR_INVALID_PARAMS, &message),
        };
        self.send(line).await;
    }

    /// Memulai `chat.send`, atau menyambungkan permintaan duplikat ke hasil yang sudah ada.
    async fn start_send(&mut self, id: Value, params: &Value) {
        let (Some(thread_id), Some(client_msg_id), Some(text)) = (
            thread_id_param(params),
            client_msg_id_param(params),
            params
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_owned),
        ) else {
            self.send(error_line(
                id,
                ERR_INVALID_PARAMS,
                "params must include thread_id, client_msg_id (non-empty strings) and text (string)",
            ))
            .await;
            return;
        };

        let options = match parse_reply_options(params) {
            Ok(options) => options,
            Err(message) => {
                self.send(error_line(id, ERR_INVALID_PARAMS, message)).await;
                return;
            }
        };

        self.ensure_subscribed(&thread_id);

        let (watch_tx, watch_rx) = watch::channel(None);
        let (cancel_tx, cancel_rx) = oneshot::channel();
        let slot_rx = watch_rx.clone();
        let cid = client_msg_id.clone();
        let decision = self.app.logs.with_thread(&thread_id, move |log| {
            if let Some(pending) = log.pending(&cid) {
                return Start::Attach(pending);
            }
            if log.start(&cid, cancel_tx, slot_rx) {
                Start::New
            } else {
                Start::Busy
            }
        });

        match decision {
            Start::Attach(pending) => {
                spawn_reply(&self.out, id, pending, thread_id, client_msg_id, true);
            }
            Start::Busy => {
                self.send(error_line(
                    id,
                    ERR_THREAD_BUSY,
                    "thread already has an active stream",
                ))
                .await;
            }
            Start::New => {
                let job = StreamJob {
                    thread_id: thread_id.clone(),
                    client_msg_id: client_msg_id.clone(),
                    text,
                    delay: self.app.chunk_delay,
                    cancel: cancel_rx,
                    done: watch_tx,
                    reply: self.app.reply.clone(),
                    options,
                    threads: self.app.threads.clone(),
                };
                tokio::spawn(run_stream(Arc::clone(&self.app.logs), job));
                spawn_reply(&self.out, id, watch_rx, thread_id, client_msg_id, false);
            }
        }
    }

    /// `chat.approve`: keputusan pengguna untuk satu permintaan persetujuan tool.
    async fn approve(&mut self, id: Value, params: &Value) {
        let (Some(thread_id), Some(approval_id), Some(approved)) = (
            thread_id_param(params),
            params
                .get("approval_id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            params.get("approved").and_then(Value::as_bool),
        ) else {
            self.send(error_line(
                id,
                ERR_INVALID_PARAMS,
                "params must include thread_id, approval_id (string), and approved (boolean)",
            ))
            .await;
            return;
        };
        let decided = self
            .app
            .logs
            .decide_approval(&thread_id, &approval_id, approved);
        self.send(result_line(id, json!({ "decided": decided })))
            .await;
    }

    async fn cancel(&mut self, id: Value, params: &Value) {
        let Some(thread_id) = thread_id_param(params) else {
            self.send(error_line(
                id,
                ERR_INVALID_PARAMS,
                "thread_id must be a non-empty string",
            ))
            .await;
            return;
        };
        // Mengambil pengirim pembatal dan menjatuhkannya akan menghentikan aliran aktif.
        let cancelled = self
            .app
            .logs
            .with_thread(&thread_id, |log| log.cancel_active());
        self.send(result_line(
            id,
            json!({ "thread_id": thread_id, "cancelled": cancelled }),
        ))
        .await;
    }

    /// `session.resume`: mengirim ulang event dengan seq > `last_seq` dari buffer, lalu melanjutkan
    /// live. Bila `last_seq` di luar buffer, server mengirim `session.resync_required`.
    async fn resume(&mut self, id: Value, params: &Value) {
        let (Some(thread_id), Some(last_seq)) = (
            thread_id_param(params),
            params.get("last_seq").and_then(Value::as_u64),
        ) else {
            self.send(error_line(
                id,
                ERR_INVALID_PARAMS,
                "params must include thread_id (non-empty string) and last_seq (unsigned integer)",
            ))
            .await;
            return;
        };

        if let Some(handle) = self.subs.remove(&thread_id) {
            handle.abort();
        }
        // Replay dan langganan diambil dalam satu kunci: tidak ada celah dan tidak ada duplikat.
        let (live, latest, replay) = self.app.logs.with_thread(&thread_id, |log| {
            (log.subscribe(), log.latest(), log.replay_after(last_seq))
        });

        let resync_required = replay.is_none();
        let mut replayed = 0_usize;
        match replay {
            Some(events) => {
                for event in events {
                    replayed += 1;
                    self.send(event.line.to_string()).await;
                }
            }
            None => {
                self.send(notification(
                    "session.resync_required",
                    json!({ "thread_id": thread_id, "last_seq": latest }),
                ))
                .await;
            }
        }

        let handle = spawn_forwarder(
            live,
            self.out.clone(),
            Arc::clone(&self.app.logs),
            thread_id.clone(),
        );
        self.subs.insert(thread_id.clone(), handle);

        self.send(result_line(
            id,
            json!({
                "thread_id": thread_id,
                "last_seq": latest,
                "replayed": replayed,
                "resync_required": resync_required,
            }),
        ))
        .await;
    }

    /// Berlangganan thread dari seq terbaru bila koneksi ini belum berlangganan.
    fn ensure_subscribed(&mut self, thread_id: &str) {
        if self
            .subs
            .get(thread_id)
            .is_some_and(|handle| !handle.is_finished())
        {
            return;
        }
        let live = self.app.logs.with_thread(thread_id, |log| log.subscribe());
        let handle = spawn_forwarder(
            live,
            self.out.clone(),
            Arc::clone(&self.app.logs),
            thread_id.to_owned(),
        );
        self.subs.insert(thread_id.to_owned(), handle);
    }
}

/// Keputusan untuk `chat.send` di bawah kunci thread.
enum Start {
    /// Permintaan dengan `client_msg_id` ini sudah ada: tunggu hasilnya.
    Attach(Pending),
    /// Permintaan baru dimulai.
    New,
    /// Thread sudah punya aliran lain yang berjalan.
    Busy,
}

/// Meneruskan event dari siaran thread ke koneksi. Bila tertinggal sampai siaran terlewati,
/// klien diberi `session.resync_required` dan langganan dihentikan.
fn spawn_forwarder(
    mut live: broadcast::Receiver<Event>,
    out: mpsc::Sender<Outbound>,
    logs: Arc<Logs>,
    thread_id: String,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            match live.recv().await {
                Ok(event) => {
                    if out
                        .send(Outbound::Text(event.line.to_string()))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return,
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let latest = logs.with_thread(&thread_id, |log| log.latest());
                    let _ = out
                        .send(Outbound::Text(notification(
                            "session.resync_required",
                            json!({ "thread_id": thread_id, "last_seq": latest }),
                        )))
                        .await;
                    return;
                }
            }
        }
    })
}

/// Menunggu hasil `pending` lalu mengirim response JSON-RPC untuk `id`.
fn spawn_reply(
    out: &mpsc::Sender<Outbound>,
    id: Value,
    mut pending: Pending,
    thread_id: String,
    client_msg_id: String,
    duplicate: bool,
) {
    let out = out.clone();
    tokio::spawn(async move {
        // Guard `watch::Ref` tidak boleh hidup melewati await: salin hasilnya lebih dulu.
        let outcome: Option<Outcome> = match pending.wait_for(Option::is_some).await {
            Ok(guard) => guard.clone(),
            Err(_) => return,
        };
        let line = match outcome {
            Some(Outcome::Done(text)) => result_line(
                id,
                json!({
                    "thread_id": thread_id,
                    "client_msg_id": client_msg_id,
                    "text": text,
                    "duplicate": duplicate,
                }),
            ),
            Some(Outcome::Failed(code, message)) => error_line(id, code, message),
            None => return,
        };
        let _ = out.send(Outbound::Text(line)).await;
    });
}

/// Argumen tugas streaming.
/// Membaca `model` (teks 1–128 karakter tanpa kontrol) dan `thinking` (boolean) dari `chat.send`.
/// Keduanya opsional; nilai yang salah ditolak sebelum pesan dikirim ke model.
fn parse_reply_options(params: &Value) -> Result<ReplyOptions, &'static str> {
    const MODEL_ERR: &str = "model must be a 1-128 character string without control characters";
    const THINKING_ERR: &str = "thinking must be a boolean or one of off, low, medium, high";
    let model = match params.get("model") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty()
                || trimmed.chars().count() > 128
                || trimmed.chars().any(char::is_control)
            {
                return Err(MODEL_ERR);
            }
            Some(trimmed.to_owned())
        }
        Some(_) => return Err(MODEL_ERR),
    };
    let thinking = match params.get("thinking") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(flag)) => Some(Thinking::from_flag(*flag)),
        Some(Value::String(text)) => Some(Thinking::parse(text).ok_or(THINKING_ERR)?),
        Some(_) => return Err(THINKING_ERR),
    };
    Ok(ReplyOptions { model, thinking })
}

struct StreamJob {
    thread_id: String,
    client_msg_id: String,
    text: String,
    delay: Duration,
    cancel: oneshot::Receiver<()>,
    done: watch::Sender<Option<Outcome>>,
    reply: Option<Arc<dyn ChatReply>>,
    options: ReplyOptions,
    threads: Option<Arc<dyn ThreadBook>>,
}

/// Menerbitkan `chat.delta` per kata, lalu `chat.done` (atau `chat.cancelled`). Berjalan
/// independen dari koneksi: hasilnya tetap tercatat walaupun klien sudah putus.
async fn run_stream(logs: Arc<Logs>, job: StreamJob) {
    let StreamJob {
        thread_id,
        client_msg_id,
        text,
        delay,
        mut cancel,
        done,
        reply,
        options,
        threads,
    } = job;
    let limits = logs.limits();
    // The prompt is recorded as soon as the turn starts. Storage errors never stop the chat.
    if let Some(book) = &threads {
        let _ = book.record(&thread_id, "user", &text);
    }
    // With a reply source the streamed words are the model's answer. A failure ends the turn with a
    // fixed message, so provider details never reach the client.
    let text = match reply {
        None => text,
        Some(source) => {
            let prompt = text;
            let events_logs = logs.clone();
            let events_threads = threads.clone();
            let options = options.clone();
            let (events_thread, events_msg) = (thread_id.clone(), client_msg_id.clone());
            let result = tokio::task::spawn_blocking(move || {
                let publish = |kind: &str, data: serde_json::Value| {
                    events_logs.with_thread(&events_thread, |log| {
                        log.publish(limits, |seq| {
                            let mut payload = data.clone();
                            payload["thread_id"] = json!(events_thread);
                            payload["seq"] = json!(seq);
                            payload["client_msg_id"] = json!(events_msg);
                            let frame = event(kind, payload);
                            if let Some(book) = &events_threads {
                                let _ = book.record_event(&events_thread, &frame.to_string());
                            }
                            frame
                        })
                    });
                };
                let mut emit = |kind: &str, data: serde_json::Value| publish(kind, data);
                // Blocks this worker thread until the user decides or the wait times out.
                let mut approve = |mut request: serde_json::Value| -> bool {
                    let (approval_id, decision) = events_logs.open_approval(&events_thread);
                    request["approval_id"] = json!(approval_id);
                    publish("chat.approval_request", request);
                    let answer = decision.recv_timeout(APPROVAL_TIMEOUT).unwrap_or(false);
                    events_logs.close_approval(&approval_id);
                    answer
                };
                source.reply_with_events(&prompt, &options, &mut emit, &mut approve)
            })
            .await;
            match result {
                Ok(Ok(answer)) if !answer.trim().is_empty() => answer,
                _ => {
                    logs.with_thread(&thread_id, |log| log.finish(&client_msg_id));
                    done.send_replace(Some(Outcome::Failed(
                        ERR_MODEL_REPLY,
                        "balasan model gagal; periksa pengaturan chat",
                    )));
                    return;
                }
            }
        }
    };
    let words: Vec<String> = text.split_whitespace().map(str::to_owned).collect();

    let mut cancelled = false;
    for (index, word) in words.iter().enumerate() {
        tokio::select! {
            // Pengirim dijatuhkan oleh chat.cancel: Err juga berarti batal.
            _ = &mut cancel => {
                cancelled = true;
                break;
            }
            () = tokio::time::sleep(delay) => {}
        }
        let delta = if index == 0 {
            word.clone()
        } else {
            format!(" {word}")
        };
        logs.with_thread(&thread_id, |log| {
            log.publish(limits, |seq| {
                event(
                    "chat.delta",
                    json!({
                        "thread_id": thread_id,
                        "seq": seq,
                        "client_msg_id": client_msg_id,
                        "delta": delta,
                    }),
                )
            });
        });
    }

    let outcome = logs.with_thread(&thread_id, |log| {
        let outcome = if cancelled {
            log.publish(limits, |seq| {
                event(
                    "chat.cancelled",
                    json!({
                        "thread_id": thread_id,
                        "seq": seq,
                        "client_msg_id": client_msg_id,
                    }),
                )
            });
            Outcome::Failed(ERR_CANCELLED, "request cancelled")
        } else {
            let full = words.join(" ");
            if let Some(book) = &threads {
                let _ = book.record(&thread_id, "assistant", &full);
            }
            log.publish(limits, |seq| {
                event(
                    "chat.done",
                    json!({
                        "thread_id": thread_id,
                        "seq": seq,
                        "client_msg_id": client_msg_id,
                        "text": full.clone(),
                    }),
                )
            });
            Outcome::Done(full)
        };
        log.finish(&client_msg_id);
        outcome
    });
    done.send_replace(Some(outcome));
}

/// Menghitung jeda sebelum percobaan reconnect ke-`attempt` (mulai dari 0) untuk klien.
///
/// Eksponensial `base * 2^attempt` dibatasi `max`, lalu dikalikan faktor dalam rentang
/// `[0.5, 1.0]` yang diturunkan dari `jitter` (dibatasi ke `0.0..=1.0`). Klien sungguhan
/// mengisi `jitter` dari generator acak. Tes memakai nilai tetap.
#[must_use]
pub fn reconnect_delay(attempt: u32, base: Duration, max: Duration, jitter: f64) -> Duration {
    let exponential = base
        .checked_mul(2_u32.saturating_pow(attempt.min(31)))
        .unwrap_or(max)
        .min(max);
    // NaN dianggap 0 agar `mul_f64` tidak panik.
    let jitter = if jitter.is_nan() {
        0.0
    } else {
        jitter.clamp(0.0, 1.0)
    };
    exponential.mul_f64(0.5 + 0.5 * jitter)
}

fn thread_id_param(params: &Value) -> Option<String> {
    params
        .get("thread_id")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn client_msg_id_param(params: &Value) -> Option<String> {
    params
        .get("client_msg_id")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty() && value.len() <= MAX_CLIENT_MSG_ID_BYTES)
        .map(str::to_owned)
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
    event(method, params).to_string()
}

fn event(method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

#[cfg(test)]
#[path = "ws_test.rs"]
mod ws_test;

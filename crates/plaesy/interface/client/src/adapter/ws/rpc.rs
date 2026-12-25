//! Protokol JSON-RPC 2.0 sisi klien untuk `GET /v1/ws`. Spesifikasi server:
//! `docs/platform/realtime-ws-rpc.md`.
//!
//! Murni: membangun baris JSON permintaan dan menerjemahkan pesan masuk. Tidak ada I/O dan tidak
//! ada tipe platform, sehingga bisa diuji tanpa WebSocket. Protokol lama di [`super::protocol`]
//! (`last_seq`, `gap`, `topic`) tidak dipakai di sini.

use serde_json::{json, Value};
use std::fmt;
use std::time::Duration;

/// Panjang maksimum `client_msg_id` dalam byte.
pub const MAX_CLIENT_MSG_ID_BYTES: usize = 128;
/// Ukuran maksimum satu pesan WebSocket dalam byte (sama dengan batas HTTP).
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;
/// Galat server: thread sudah punya aliran aktif dengan `client_msg_id` lain.
pub const ERR_THREAD_BUSY: i64 = -32000;
/// Galat server: permintaan dibatalkan dengan `chat.cancel`. Bukan kegagalan.
pub const ERR_CANCELLED: i64 = -32800;

/// Galat validasi `client_msg_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientMsgIdError {
    Empty,
    TooLong { bytes: usize },
}

/// `client_msg_id` harus tidak kosong dan paling banyak 128 byte. Panjang dihitung dalam byte UTF-8.
///
/// # Errors
///
/// [`ClientMsgIdError::Empty`] bila kosong, [`ClientMsgIdError::TooLong`] bila melebihi batas.
pub fn validate_client_msg_id(id: &str) -> Result<(), ClientMsgIdError> {
    if id.is_empty() {
        return Err(ClientMsgIdError::Empty);
    }
    if id.len() > MAX_CLIENT_MSG_ID_BYTES {
        return Err(ClientMsgIdError::TooLong { bytes: id.len() });
    }
    Ok(())
}

/// Satu permintaan JSON-RPC dalam bentuk teks.
#[must_use]
pub fn request(id: u64, method: &str, params: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string()
}

/// `chat.send`. `client_msg_id` harus sama saat dikirim ulang.
#[must_use]
pub fn chat_send(id: u64, thread_id: &str, client_msg_id: &str, text: &str) -> String {
    chat_send_with(id, thread_id, client_msg_id, text, None, None)
}

/// `chat.send` dengan pilihan composer. `model` dan `thinking` opsional; `None` memakai pengaturan
/// tersimpan di server.
#[must_use]
pub fn chat_send_with(
    id: u64,
    thread_id: &str,
    client_msg_id: &str,
    text: &str,
    model: Option<&str>,
    thinking: Option<&str>,
) -> String {
    let mut params =
        json!({ "thread_id": thread_id, "client_msg_id": client_msg_id, "text": text });
    if let Some(model) = model {
        params["model"] = json!(model);
    }
    if let Some(thinking) = thinking {
        params["thinking"] = json!(thinking);
    }
    request(id, "chat.send", params)
}

/// `chat.cancel` untuk satu thread.
#[must_use]
pub fn chat_cancel(id: u64, thread_id: &str) -> String {
    request(id, "chat.cancel", json!({ "thread_id": thread_id }))
}

/// `chat.approve`: keputusan pengguna untuk satu permintaan persetujuan tool.
#[must_use]
pub fn chat_approve(id: u64, thread_id: &str, approval_id: &str, approved: bool) -> String {
    request(
        id,
        "chat.approve",
        json!({ "thread_id": thread_id, "approval_id": approval_id, "approved": approved }),
    )
}

/// `session.resume` dengan `last_seq` terakhir yang sudah diproses (`0` bila belum ada).
#[must_use]
pub fn session_resume(id: u64, thread_id: &str, last_seq: u64) -> String {
    request(
        id,
        "session.resume",
        json!({ "thread_id": thread_id, "last_seq": last_seq }),
    )
}

/// Satu item rencana atau antrean: teks dan status (`pending`, `in_progress`, `done`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistItem {
    pub text: String,
    pub status: String,
}

/// Pemakaian token satu panggilan model. `input_tokens` adalah ukuran konteks saat ini.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextUsage {
    pub input_tokens: u64,
    pub output_tokens: Option<u64>,
}

/// Satu file dalam checkpoint: path relatif dan apakah file sudah ada sebelum balasan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointFile {
    pub path: String,
    pub existed: bool,
}

/// Checkpoint satu balasan: isi file sebelum balasan itu mengubahnya tersimpan di server dengan id ini.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnCheckpoint {
    pub id: String,
    pub files: Vec<CheckpointFile>,
}

/// Isi satu event aliran sebuah pesan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEvent {
    /// Checkpoint balasan (`chat.checkpoint`), dikirim setelah balasan yang menulis file.
    Checkpoint(TurnCheckpoint),
    /// Pemakaian token model (`chat.context`). Menggantikan nilai sebelumnya.
    Context(ContextUsage),
    /// File yang dibaca agen dalam balasan ini (`chat.sources`). Daftar lengkap.
    Sources { items: Vec<String> },
    /// File yang berhasil ditulis agen dalam balasan ini (`chat.file_changes`). Daftar lengkap.
    FileChanges { items: Vec<String> },
    /// Rencana langkah yang diperbarui agen (`chat.plan`). Daftar lengkap, menggantikan yang lama.
    Plan { items: Vec<ChecklistItem> },
    /// Antrean pekerjaan yang diperbarui agen (`chat.queue`). Daftar lengkap, menggantikan yang lama.
    Queue { items: Vec<ChecklistItem> },
    /// Potongan teks (`chat.delta`).
    Delta(String),
    /// Penutup normal dengan teks lengkap (`chat.done`).
    Done(String),
    /// Penutup karena dibatalkan (`chat.cancelled`).
    Cancelled,
    /// Penalaran model (`chat.reasoning`), potongan teks.
    Reasoning { text: String },
    /// Tool yang mengubah keadaan menunggu persetujuan pengguna (`chat.approval_request`).
    ApprovalRequest {
        approval_id: String,
        call_id: String,
        name: String,
        input: serde_json::Value,
        summary: String,
    },
    /// Satu baris keluaran terminal yang sedang berjalan (`chat.terminal_output`).
    TerminalOutput { call_id: String, line: String },
    /// Model memanggil tool (`chat.tool_call`).
    ToolCall {
        call_id: String,
        name: String,
        input: serde_json::Value,
    },
    /// Hasil tool (`chat.tool_result`). `ok` false berarti tool menolak atau gagal.
    ToolResult {
        call_id: String,
        ok: bool,
        output: String,
    },
}

/// Event per thread yang membawa `seq`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub thread_id: String,
    pub seq: u64,
    pub client_msg_id: String,
    pub kind: StreamEvent,
}

/// Objek `error` JSON-RPC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

/// Pesan masuk yang sudah diterjemahkan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    /// Event thread dengan `seq`.
    Event(Event),
    /// `session.resync_required`: buffer tidak memuat `last_seq` klien, atau langganan live dihentikan.
    ResyncRequired { thread_id: String, last_seq: u64 },
    /// Balasan permintaan. `id` `None` bila server mengirim `null` (galat parse atau bentuk).
    Response {
        id: Option<u64>,
        outcome: Result<Value, RpcError>,
    },
    /// Notification lain, misalnya `notification` (terhubung). Diabaikan oleh state.
    Notification { method: String },
}

/// Pesan yang bentuknya tidak sesuai spesifikasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    NotJson,
    NotObject,
    /// Nama field yang hilang atau salah tipe.
    Malformed(&'static str),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson => write!(f, "pesan bukan JSON"),
            Self::NotObject => write!(f, "pesan bukan objek JSON"),
            Self::Malformed(field) => write!(f, "field tidak valid: {field}"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Menerjemahkan satu frame teks dari server.
///
/// # Errors
///
/// Teks bukan JSON, bukan objek, atau event thread kehilangan field wajib.
pub fn parse(text: &str) -> Result<Incoming, ParseError> {
    let value: Value = serde_json::from_str(text).map_err(|_| ParseError::NotJson)?;
    let object = value.as_object().ok_or(ParseError::NotObject)?;

    // Notification dari server tidak punya `id`. Dicek dulu agar `method` tidak tertukar dengan balasan.
    if let Some(method) = object.get("method").and_then(Value::as_str) {
        let params = object.get("params").unwrap_or(&Value::Null);
        return parse_notification(method, params);
    }

    let id = object.get("id").and_then(Value::as_u64);
    if let Some(result) = object.get("result") {
        return Ok(Incoming::Response {
            id,
            outcome: Ok(result.clone()),
        });
    }
    if let Some(error) = object.get("error") {
        let code = error
            .get("code")
            .and_then(Value::as_i64)
            .ok_or(ParseError::Malformed("error.code"))?;
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        return Ok(Incoming::Response {
            id,
            outcome: Err(RpcError { code, message }),
        });
    }
    Err(ParseError::Malformed("result atau error"))
}

fn parse_notification(method: &str, params: &Value) -> Result<Incoming, ParseError> {
    match method {
        "chat.delta" => event(params, |p| Ok(StreamEvent::Delta(str_field(p, "delta")?))),
        "chat.done" => event(params, |p| Ok(StreamEvent::Done(str_field(p, "text")?))),
        "chat.cancelled" => event(params, |_| Ok(StreamEvent::Cancelled)),
        "chat.context" => event(params, |p| {
            Ok(StreamEvent::Context(ContextUsage {
                input_tokens: p["input_tokens"]
                    .as_u64()
                    .ok_or(ParseError::Malformed("input_tokens"))?,
                output_tokens: p["output_tokens"].as_u64(),
            }))
        }),
        "chat.checkpoint" => event(params, |p| {
            Ok(StreamEvent::Checkpoint(TurnCheckpoint {
                id: str_field(p, "id")?,
                files: checkpoint_files(p)?,
            }))
        }),
        "chat.sources" => event(params, |p| {
            Ok(StreamEvent::Sources {
                items: path_items(p)?,
            })
        }),
        "chat.file_changes" => event(params, |p| {
            Ok(StreamEvent::FileChanges {
                items: path_items(p)?,
            })
        }),
        "chat.plan" => event(params, |p| {
            Ok(StreamEvent::Plan {
                items: checklist_items(p)?,
            })
        }),
        "chat.queue" => event(params, |p| {
            Ok(StreamEvent::Queue {
                items: checklist_items(p)?,
            })
        }),
        "chat.reasoning" => event(params, |p| {
            Ok(StreamEvent::Reasoning {
                text: str_field(p, "text")?,
            })
        }),
        "chat.terminal_output" => event(params, |p| {
            Ok(StreamEvent::TerminalOutput {
                call_id: str_field(p, "call_id")?,
                line: str_field(p, "line")?,
            })
        }),
        "chat.approval_request" => event(params, |p| {
            Ok(StreamEvent::ApprovalRequest {
                approval_id: str_field(p, "approval_id")?,
                call_id: str_field(p, "call_id")?,
                name: str_field(p, "name")?,
                input: p.get("input").cloned().unwrap_or(Value::Null),
                summary: str_field(p, "summary")?,
            })
        }),
        "chat.tool_call" => event(params, |p| {
            Ok(StreamEvent::ToolCall {
                call_id: str_field(p, "call_id")?,
                name: str_field(p, "name")?,
                input: p.get("input").cloned().unwrap_or(Value::Null),
            })
        }),
        "chat.tool_result" => event(params, |p| {
            Ok(StreamEvent::ToolResult {
                call_id: str_field(p, "call_id")?,
                ok: p["ok"].as_bool().unwrap_or(false),
                output: str_field(p, "output")?,
            })
        }),
        "session.resync_required" => Ok(Incoming::ResyncRequired {
            thread_id: str_field(params, "thread_id")?,
            last_seq: uint_field(params, "last_seq")?,
        }),
        other => Ok(Incoming::Notification {
            method: other.to_owned(),
        }),
    }
}

fn event(
    params: &Value,
    kind: impl FnOnce(&Value) -> Result<StreamEvent, ParseError>,
) -> Result<Incoming, ParseError> {
    Ok(Incoming::Event(Event {
        thread_id: str_field(params, "thread_id")?,
        seq: uint_field(params, "seq")?,
        client_msg_id: str_field(params, "client_msg_id")?,
        kind: kind(params)?,
    }))
}

/// Daftar file dari `chat.checkpoint`. Satu entri rusak membuat event dibuang.
fn checkpoint_files(value: &Value) -> Result<Vec<CheckpointFile>, ParseError> {
    value["files"]
        .as_array()
        .ok_or(ParseError::Malformed("files"))?
        .iter()
        .map(|file| {
            Ok(CheckpointFile {
                path: str_field(file, "path")?,
                existed: file["existed"]
                    .as_bool()
                    .ok_or(ParseError::Malformed("existed"))?,
            })
        })
        .collect()
}

/// Daftar path dari `chat.sources` atau `chat.file_changes`. Satu entri rusak membuat event dibuang.
fn path_items(value: &Value) -> Result<Vec<String>, ParseError> {
    value["items"]
        .as_array()
        .ok_or(ParseError::Malformed("items"))?
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or(ParseError::Malformed("items"))
        })
        .collect()
}

/// Item `items` dari `chat.plan` atau `chat.queue`. Satu item rusak membuat seluruh event dibuang.
fn checklist_items(value: &Value) -> Result<Vec<ChecklistItem>, ParseError> {
    let items = value["items"]
        .as_array()
        .ok_or(ParseError::Malformed("items"))?;
    items
        .iter()
        .map(|item| {
            Ok(ChecklistItem {
                text: str_field(item, "text")?,
                status: str_field(item, "status")?,
            })
        })
        .collect()
}

fn str_field(value: &Value, name: &'static str) -> Result<String, ParseError> {
    value
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or(ParseError::Malformed(name))
}

fn uint_field(value: &Value, name: &'static str) -> Result<u64, ParseError> {
    value
        .get(name)
        .and_then(Value::as_u64)
        .ok_or(ParseError::Malformed(name))
}

/// Hasil `chat.send`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendResult {
    pub thread_id: String,
    pub client_msg_id: String,
    pub text: String,
    /// `true` bila server mengembalikan hasil yang sudah ada untuk `client_msg_id` ini.
    pub duplicate: bool,
}

/// Menguraikan `result` dari `chat.send`. `None` bila field wajib hilang.
#[must_use]
pub fn parse_send_result(value: &Value) -> Option<SendResult> {
    Some(SendResult {
        thread_id: value.get("thread_id")?.as_str()?.to_owned(),
        client_msg_id: value.get("client_msg_id")?.as_str()?.to_owned(),
        text: value.get("text")?.as_str()?.to_owned(),
        duplicate: value.get("duplicate")?.as_bool()?,
    })
}

/// Hasil `session.resume`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeResult {
    pub thread_id: String,
    /// `seq` terbaru thread di server.
    pub last_seq: u64,
    pub replayed: u64,
    pub resync_required: bool,
}

/// Menguraikan `result` dari `session.resume`.
#[must_use]
pub fn parse_resume_result(value: &Value) -> Option<ResumeResult> {
    Some(ResumeResult {
        thread_id: value.get("thread_id")?.as_str()?.to_owned(),
        last_seq: value.get("last_seq")?.as_u64()?,
        replayed: value.get("replayed")?.as_u64()?,
        resync_required: value.get("resync_required")?.as_bool()?,
    })
}

/// Hasil `chat.cancel`. `cancelled` `false` berarti tidak ada aliran aktif.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CancelResult {
    pub thread_id: String,
    pub cancelled: bool,
}

/// Menguraikan `result` dari `chat.cancel`.
#[must_use]
pub fn parse_cancel_result(value: &Value) -> Option<CancelResult> {
    Some(CancelResult {
        thread_id: value.get("thread_id")?.as_str()?.to_owned(),
        cancelled: value.get("cancelled")?.as_bool()?,
    })
}

/// Jeda sebelum percobaan reconnect ke-`attempt` (mulai dari 0). Sama dengan `reconnect_delay`
/// di server: `base * 2^attempt` dibatasi `max`, lalu dikali faktor `[0.5, 1.0]` dari `jitter`.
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

#[cfg(test)]
#[path = "rpc_test.rs"]
mod rpc_test;

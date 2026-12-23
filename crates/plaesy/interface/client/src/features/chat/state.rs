//! Keadaan chat sisi klien di atas protokol JSON-RPC ([`crate::adapter::ws::rpc`]).
//!
//! Murni: [`ChatState`] menerima pesan masuk dan perintah pengguna, lalu mengembalikan [`Outbound`]
//! yang harus dikirim adapter. Tidak ada I/O. Aturan utama:
//!
//! - Selesai hanya dari `chat.done` atau `chat.cancelled`. Balasan `chat.send` bisa datang lebih
//!   dulu atau lebih belakangan, jadi balasan hanya menandai pesan sudah diakui.
//! - Event dengan `seq` tidak lebih besar dari `last_seq` dibuang. Celah `seq` tidak diterapkan,
//!   lalu thread di-`session.resume` agar event yang hilang diambil ulang dari buffer server.
//! - Setiap (sambung ulang) koneksi: `session.resume` untuk tiap thread dulu, baru `chat.send` yang
//!   belum diakui dikirim ulang dengan `client_msg_id` yang sama.
//! - `session.resync_required` berarti state penuh harus dimuat lewat REST ([`Outbound::LoadSnapshot`]).

use crate::adapter::ws::rpc::{
    self, parse_resume_result, ClientMsgIdError, Event, Incoming, RpcError, StreamEvent,
    ERR_CANCELLED, ERR_THREAD_BUSY,
};
use crate::adapter::ws::rpc::{ChecklistItem, ContextUsage, TurnCheckpoint};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

/// Status satu pesan dari sisi klien.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Sudah dikirim, belum ada delta.
    Sending,
    /// Ada delta yang diterima.
    Streaming,
    /// `chat.done` diterima.
    Done,
    /// Dibatalkan (`chat.cancelled` atau galat `-32800`).
    Cancelled,
    /// Ditolak server; pesan berisi alasan yang bisa ditampilkan.
    Failed(String),
}

/// Satu pesan pengguna beserta balasan yang sedang atau sudah di-stream.
/// Pilihan model dan mode berpikir untuk satu pesan. `None` memakai pengaturan tersimpan di server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplyChoice {
    pub model: Option<String>,
    /// `off`, `low`, `medium`, atau `high`. `None` memakai pengaturan tersimpan di server.
    pub thinking: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub client_msg_id: String,
    pub user_text: String,
    /// Pilihan composer saat pesan dikirim. Dipakai lagi bila pesan dikirim ulang setelah sambung ulang.
    pub choice: ReplyChoice,
    pub reply: String,
    pub status: Status,
    /// Balasan `chat.send` sudah diterima. Pesan yang belum diakui dikirim ulang saat tersambung.
    pub acknowledged: bool,
    /// Langkah tool yang dijalankan agen. `awaiting_approval` berisi id permintaan saat menunggu.
    pub steps: Vec<Step>,
    /// Penalaran model yang di-stream, digabung dari semua `chat.reasoning`.
    pub reasoning: String,
    /// Rencana langkah dari `chat.plan`. Daftar lengkap yang terakhir, kosong bila belum ada.
    pub plan: Vec<ChecklistItem>,
    /// Antrean pekerjaan dari `chat.queue`. Daftar lengkap yang terakhir, kosong bila belum ada.
    pub queue: Vec<ChecklistItem>,
    /// Pemakaian token panggilan model terakhir dari `chat.context`.
    pub context: Option<ContextUsage>,
    /// File yang dibaca dari `chat.sources`. Daftar lengkap yang terakhir.
    pub sources: Vec<String>,
    /// File yang ditulis dari `chat.file_changes`. Daftar lengkap yang terakhir.
    pub file_changes: Vec<String>,
    /// Checkpoint balasan dari `chat.checkpoint`, bila balasan menulis file.
    pub checkpoint: Option<TurnCheckpoint>,
}

/// Satu pemanggilan tool dan hasilnya bila sudah ada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub call_id: String,
    pub name: String,
    pub input: serde_json::Value,
    /// `None` selama tool masih berjalan.
    pub result: Option<StepResult>,
    /// Id permintaan persetujuan yang sedang menunggu keputusan pengguna.
    pub awaiting_approval: Option<String>,
    /// Baris keluaran terminal yang sudah diterima selama tool berjalan.
    pub live_output: Vec<String>,
    /// Ringkasan yang dibaca user sebelum memutuskan, mis. "Jalankan perintah: cargo test".
    pub approval_text: Option<String>,
}

/// Hasil satu tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepResult {
    pub ok: bool,
    pub output: String,
}

/// Tool yang hanya memperbarui rencana atau antrean. Tidak ditampilkan sebagai langkah tool.
fn is_checklist_tool(name: &str) -> bool {
    matches!(name, "update_plan" | "update_queue")
}

/// Judul thread di daftar: potongan pesan pengguna pertama. Thread tanpa pesan memakai nama tetap.
#[must_use]
pub fn title(messages: &[Message]) -> String {
    messages
        .first()
        .map(|message| message.user_text.trim())
        .filter(|text| !text.is_empty())
        .map(|text| {
            let cut: String = text.lines().next().unwrap_or("").chars().take(48).collect();
            if text.chars().count() > 48 {
                format!("{cut}…")
            } else {
                cut
            }
        })
        .unwrap_or_else(|| "Thread baru".to_owned())
}

impl Message {
    /// Pesan yang sudah selesai, dimuat dari riwayat. Tidak perlu dikirim ulang.
    #[must_use]
    pub fn stored(client_msg_id: String, user_text: String, reply: String) -> Self {
        Self {
            client_msg_id,
            user_text,
            choice: ReplyChoice::default(),
            reply,
            status: Status::Done,
            acknowledged: true,
            steps: Vec::new(),
            reasoning: String::new(),
            plan: Vec::new(),
            queue: Vec::new(),
            context: None,
            sources: Vec::new(),
            file_changes: Vec::new(),
            checkpoint: None,
        }
    }

    /// Aliran pesan masih berjalan di server dari sudut pandang klien.
    #[must_use]
    pub fn is_active(&self) -> bool {
        matches!(self.status, Status::Sending | Status::Streaming)
    }
}

/// Keadaan pemuatan ulang state thread lewat REST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reload {
    None,
    /// `session.resync_required` diterima; snapshot diminta.
    Needed,
    /// Snapshot gagal dimuat. Pesannya dari pemanggil REST.
    Failed(String),
}

/// Satu thread chat dan posisi `seq`-nya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    pub id: String,
    pub messages: Vec<Message>,
    /// `seq` terakhir yang sudah diterapkan.
    pub last_seq: u64,
    pub reload: Reload,
    resume_pending: bool,
    /// Dimuat dari riwayat server. Tidak punya buffer event di server, jadi tidak di-`session.resume`.
    persisted: bool,
}

impl Thread {
    /// Ada pesan yang masih berjalan. Pengiriman baru ditolak sampai selesai.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.messages.iter().any(Message::is_active)
    }
}

/// Pesan keluar yang harus dijalankan adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outbound {
    /// Baris JSON untuk dikirim lewat WebSocket.
    Send(String),
    /// State penuh thread harus dimuat lewat REST. Hasilnya dilaporkan dengan
    /// [`ChatState::snapshot_failed`] bila gagal.
    LoadSnapshot { thread_id: String },
}

/// Permintaan yang menunggu balasan pada koneksi aktif.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Pending {
    Send {
        thread_id: String,
        client_msg_id: String,
    },
    Cancel,
    /// Balasan `chat.approve` (keputusan pengguna) tidak mengubah state; hasil tool datang lewat event.
    Approve,
    Resume {
        thread_id: String,
    },
    /// Daftar riwayat (`chat.threads.list`).
    History,
    /// Hasil pencarian (`chat.search`).
    Search,
    /// Satu thread dari riwayat (`chat.thread.get`).
    Open {
        thread_id: String,
    },
    /// Penghapusan thread (`chat.thread.delete`).
    Delete {
        thread_id: String,
    },
}

/// Ringkasan thread dari riwayat server untuk daftar dan hasil pencarian.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryItem {
    pub id: String,
    pub title: String,
    pub updated_at: i64,
    pub message_count: i64,
}

/// Alasan penolakan [`ChatState::send`] sebelum dikirim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendError {
    UnknownThread(String),
    /// Teks kosong atau hanya spasi.
    EmptyText,
    InvalidClientMsgId(ClientMsgIdError),
    /// `client_msg_id` sudah ada di thread ini. Buat id baru untuk pesan baru.
    DuplicateClientMsgId(String),
    /// Thread masih punya aliran aktif. Server akan menolak dengan `-32000`.
    Busy,
    /// Baris `chat.send` melebihi 64 KiB.
    TooLarge {
        bytes: usize,
    },
}

/// Keadaan chat untuk satu klien.
#[derive(Debug, Clone)]
pub struct ChatState {
    threads: BTreeMap<String, Thread>,
    pending: HashMap<u64, Pending>,
    history: Vec<HistoryItem>,
    search_hits: Vec<HistoryItem>,
    next_id: u64,
    connected: bool,
}

impl Default for ChatState {
    fn default() -> Self {
        Self::new()
    }
}

impl ChatState {
    /// Keadaan kosong, belum tersambung.
    #[must_use]
    pub fn new() -> Self {
        Self {
            threads: BTreeMap::new(),
            pending: HashMap::new(),
            history: Vec::new(),
            search_hits: Vec::new(),
            next_id: 1,
            connected: false,
        }
    }

    #[must_use]
    pub fn connected(&self) -> bool {
        self.connected
    }

    /// Thread dalam urutan id.
    pub fn threads(&self) -> impl Iterator<Item = &Thread> {
        self.threads.values()
    }

    #[must_use]
    pub fn thread(&self, id: &str) -> Option<&Thread> {
        self.threads.get(id)
    }

    /// Menambahkan thread kosong. Thread yang sudah ada tidak diubah.
    pub fn create_thread(&mut self, id: &str) {
        self.threads.entry(id.to_owned()).or_insert_with(|| Thread {
            id: id.to_owned(),
            messages: Vec::new(),
            last_seq: 0,
            reload: Reload::None,
            resume_pending: false,
            persisted: false,
        });
    }

    /// Menerima pesan pengguna. Bila tersambung, mengembalikan `chat.send`. Bila belum, pesan
    /// disimpan dan dikirim saat tersambung.
    ///
    /// # Errors
    ///
    /// Lihat [`SendError`]. Tidak ada perubahan state bila galat.
    pub fn send(
        &mut self,
        thread_id: &str,
        client_msg_id: &str,
        text: &str,
    ) -> Result<Vec<Outbound>, SendError> {
        self.send_with(thread_id, client_msg_id, text, ReplyChoice::default())
    }

    /// Seperti [`ChatState::send`], dengan pilihan model dan mode berpikir untuk pesan ini.
    ///
    /// # Errors
    ///
    /// Lihat [`SendError`]. Tidak ada perubahan state bila galat.
    pub fn send_with(
        &mut self,
        thread_id: &str,
        client_msg_id: &str,
        text: &str,
        choice: ReplyChoice,
    ) -> Result<Vec<Outbound>, SendError> {
        let Some(thread) = self.threads.get_mut(thread_id) else {
            return Err(SendError::UnknownThread(thread_id.to_owned()));
        };
        if text.trim().is_empty() {
            return Err(SendError::EmptyText);
        }
        rpc::validate_client_msg_id(client_msg_id).map_err(SendError::InvalidClientMsgId)?;
        if thread
            .messages
            .iter()
            .any(|m| m.client_msg_id == client_msg_id)
        {
            return Err(SendError::DuplicateClientMsgId(client_msg_id.to_owned()));
        }
        if thread.busy() {
            return Err(SendError::Busy);
        }

        let id = self.next_id;
        let line = rpc::chat_send_with(
            id,
            thread_id,
            client_msg_id,
            text,
            choice.model.as_deref(),
            choice.thinking.as_deref(),
        );
        if line.len() > rpc::MAX_MESSAGE_BYTES {
            return Err(SendError::TooLarge { bytes: line.len() });
        }
        self.next_id += 1;
        thread.messages.push(Message {
            client_msg_id: client_msg_id.to_owned(),
            user_text: text.to_owned(),
            choice: choice.clone(),
            reply: String::new(),
            status: Status::Sending,
            acknowledged: false,
            steps: Vec::new(),
            reasoning: String::new(),
            plan: Vec::new(),
            queue: Vec::new(),
            context: None,
            sources: Vec::new(),
            file_changes: Vec::new(),
            checkpoint: None,
        });
        if !self.connected {
            return Ok(Vec::new());
        }
        self.pending.insert(
            id,
            Pending::Send {
                thread_id: thread_id.to_owned(),
                client_msg_id: client_msg_id.to_owned(),
            },
        );
        Ok(vec![Outbound::Send(line)])
    }

    /// Meminta pembatalan aliran aktif di thread. Tidak mengubah status lokal; status berubah
    /// saat `chat.cancelled` atau balasan `-32800` datang.
    pub fn cancel(&mut self, thread_id: &str) -> Vec<Outbound> {
        if !self.connected || !self.threads.contains_key(thread_id) {
            return Vec::new();
        }
        let id = self.next_id;
        self.next_id += 1;
        self.pending.insert(id, Pending::Cancel);
        vec![Outbound::Send(rpc::chat_cancel(id, thread_id))]
    }

    /// Keputusan pengguna atas satu permintaan persetujuan tool.
    pub fn approve(&mut self, thread_id: &str, approval_id: &str, approved: bool) -> Vec<Outbound> {
        if !self.connected || !self.threads.contains_key(thread_id) {
            return Vec::new();
        }
        let id = self.next_id;
        self.next_id += 1;
        self.pending.insert(id, Pending::Approve);
        vec![Outbound::Send(rpc::chat_approve(
            id,
            thread_id,
            approval_id,
            approved,
        ))]
    }

    /// Koneksi terbentuk. Mengembalikan `session.resume` untuk tiap thread, lalu `chat.send` ulang
    /// untuk pesan yang belum diakui.
    /// Daftar riwayat dari server, terbaru dulu.
    #[must_use]
    pub fn history(&self) -> &[HistoryItem] {
        &self.history
    }

    /// Hasil pencarian terakhir.
    #[must_use]
    pub fn search_hits(&self) -> &[HistoryItem] {
        &self.search_hits
    }

    /// Meminta daftar riwayat. Tanpa koneksi, permintaan dikirim saat tersambung.
    pub fn request_history(&mut self) -> Vec<Outbound> {
        if !self.connected {
            return Vec::new();
        }
        let id = self.next_request_id();
        self.pending.insert(id, Pending::History);
        vec![Outbound::Send(rpc::request(
            id,
            "chat.threads.list",
            json!({}),
        ))]
    }

    /// Mencari riwayat. Query kosong membersihkan hasil tanpa mengirim apa pun.
    pub fn search(&mut self, query: &str) -> Vec<Outbound> {
        let needle = query.trim();
        if needle.is_empty() {
            self.search_hits.clear();
            return Vec::new();
        }
        if !self.connected {
            return Vec::new();
        }
        let id = self.next_request_id();
        self.pending.insert(id, Pending::Search);
        vec![Outbound::Send(rpc::request(
            id,
            "chat.search",
            json!({ "query": needle }),
        ))]
    }

    /// Membuka thread dari riwayat. Thread yang sudah ada di memori tidak diambil ulang.
    pub fn open_thread(&mut self, thread_id: &str) -> Vec<Outbound> {
        if !self.connected || self.threads.contains_key(thread_id) {
            return Vec::new();
        }
        let id = self.next_request_id();
        self.pending.insert(
            id,
            Pending::Open {
                thread_id: thread_id.to_owned(),
            },
        );
        vec![Outbound::Send(rpc::request(
            id,
            "chat.thread.get",
            json!({ "thread_id": thread_id }),
        ))]
    }

    /// Menghapus thread dari server. Thread yang masih berjalan tidak dihapus.
    pub fn delete_thread(&mut self, thread_id: &str) -> Vec<Outbound> {
        if !self.connected || self.threads.get(thread_id).is_some_and(Thread::busy) {
            return Vec::new();
        }
        let id = self.next_request_id();
        self.pending.insert(
            id,
            Pending::Delete {
                thread_id: thread_id.to_owned(),
            },
        );
        vec![Outbound::Send(rpc::request(
            id,
            "chat.thread.delete",
            json!({ "thread_id": thread_id }),
        ))]
    }

    fn next_request_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn on_connected(&mut self) -> Vec<Outbound> {
        self.connected = true;
        self.pending.clear();
        let mut out = Vec::new();
        for thread in self.threads.values_mut() {
            if thread.persisted {
                continue;
            }
            out.push(issue_resume(&mut self.next_id, &mut self.pending, thread));
        }
        for thread in self.threads.values_mut() {
            for message in &thread.messages {
                if message.acknowledged {
                    continue;
                }
                let id = self.next_id;
                self.next_id += 1;
                self.pending.insert(
                    id,
                    Pending::Send {
                        thread_id: thread.id.clone(),
                        client_msg_id: message.client_msg_id.clone(),
                    },
                );
                out.push(Outbound::Send(rpc::chat_send_with(
                    id,
                    &thread.id,
                    &message.client_msg_id,
                    &message.user_text,
                    message.choice.model.as_deref(),
                    message.choice.thinking.as_deref(),
                )));
            }
        }
        out
    }

    /// Koneksi putus. Permintaan yang menunggu dibuang; balasannya tidak akan datang lagi.
    pub fn on_disconnected(&mut self) {
        self.connected = false;
        self.pending.clear();
        for thread in self.threads.values_mut() {
            thread.resume_pending = false;
        }
    }

    /// Pemuatan snapshot lewat REST gagal. Thread tetap di status [`Reload::Failed`].
    pub fn snapshot_failed(&mut self, thread_id: &str, message: &str) {
        if let Some(thread) = self.threads.get_mut(thread_id) {
            thread.reload = Reload::Failed(message.to_owned());
        }
    }

    /// Memulihkan transcript terstruktur dari snapshot REST setelah buffer WebSocket tidak lagi tersedia.
    pub fn restore_snapshot(&mut self, thread_id: &str, value: &Value) {
        let events = value
            .get("events")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let event_message_ids = events
            .iter()
            .filter_map(|event| event.get("params")?.get("client_msg_id")?.as_str())
            .fold(Vec::<String>::new(), |mut ids, id| {
                if !ids.iter().any(|known| known == id) {
                    ids.push(id.to_owned());
                }
                ids
            });
        if let Some(thread) = self.threads.get_mut(thread_id) {
            thread.messages = parse_stored_messages(value);
            for (message, id) in thread.messages.iter_mut().zip(event_message_ids) {
                message.client_msg_id = id;
            }
            thread.last_seq = 0;
            thread.reload = Reload::None;
        } else {
            return;
        }
        for event in events {
            if let Ok(Incoming::Event(event)) = rpc::parse(&event.to_string()) {
                let _ = self.on_event(event);
            }
        }
    }

    /// Menerapkan satu frame masuk dari server.
    pub fn on_frame(&mut self, frame: Incoming) -> Vec<Outbound> {
        match frame {
            Incoming::Event(event) => self.on_event(event),
            Incoming::ResyncRequired {
                thread_id,
                last_seq,
            } => self.on_resync_notice(&thread_id, last_seq),
            Incoming::Response { id, outcome } => self.on_response(id, outcome),
            Incoming::Notification { .. } => Vec::new(),
        }
    }

    fn on_event(&mut self, event: Event) -> Vec<Outbound> {
        let Some(thread) = self.threads.get_mut(&event.thread_id) else {
            return Vec::new();
        };
        if event.seq <= thread.last_seq {
            return Vec::new();
        }
        if event.seq > thread.last_seq + 1 {
            // Ada celah. Event ini tidak diterapkan; resume mengambil ulang yang hilang.
            if thread.resume_pending || !self.connected {
                return Vec::new();
            }
            return vec![issue_resume(&mut self.next_id, &mut self.pending, thread)];
        }
        thread.last_seq = event.seq;

        let Some(message) = thread
            .messages
            .iter_mut()
            .find(|m| m.client_msg_id == event.client_msg_id)
        else {
            return Vec::new();
        };
        match event.kind {
            StreamEvent::Delta(delta) => {
                message.reply.push_str(&delta);
                if message.status == Status::Sending {
                    message.status = Status::Streaming;
                }
            }
            StreamEvent::Done(text) => {
                message.reply = text;
                message.status = Status::Done;
            }
            StreamEvent::Cancelled => message.status = Status::Cancelled,
            StreamEvent::Reasoning { text } => {
                message.reasoning.push_str(&text);
                if message.status == Status::Sending {
                    message.status = Status::Streaming;
                }
            }
            StreamEvent::Context(usage) => message.context = Some(usage),
            StreamEvent::Checkpoint(checkpoint) => message.checkpoint = Some(checkpoint),
            StreamEvent::Sources { items } => message.sources = items,
            StreamEvent::FileChanges { items } => message.file_changes = items,
            StreamEvent::Plan { items } => message.plan = items,
            StreamEvent::Queue { items } => message.queue = items,
            // Pembaruan rencana dan antrean tampil sebagai Plan dan Queue, bukan sebagai kartu tool.
            StreamEvent::ToolCall { name, .. } if is_checklist_tool(&name) => {}
            StreamEvent::ToolCall {
                call_id,
                name,
                input,
            } => {
                message.steps.push(Step {
                    call_id,
                    name,
                    input,
                    result: None,
                    awaiting_approval: None,
                    live_output: Vec::new(),
                    approval_text: None,
                });
                if message.status == Status::Sending {
                    message.status = Status::Streaming;
                }
            }
            StreamEvent::ToolResult {
                call_id,
                ok,
                output,
            } => {
                // Hasil tanpa panggilan yang dikenal diabaikan. Urutan event tetap dijaga `seq`.
                if let Some(step) = message.steps.iter_mut().find(|s| s.call_id == call_id) {
                    step.result = Some(StepResult { ok, output });
                    step.awaiting_approval = None;
                    step.approval_text = None;
                }
            }
            StreamEvent::TerminalOutput { call_id, line } => {
                if let Some(step) = message.steps.iter_mut().find(|s| s.call_id == call_id) {
                    step.live_output.push(line);
                }
            }
            StreamEvent::ApprovalRequest {
                approval_id,
                call_id,
                name,
                input,
                summary,
            } => {
                // Permintaan datang setelah `chat.tool_call`. Bila langkahnya belum ada, dibuat di sini.
                match message.steps.iter_mut().find(|s| s.call_id == call_id) {
                    Some(step) => {
                        step.awaiting_approval = Some(approval_id);
                        step.approval_text = Some(summary);
                    }
                    None => message.steps.push(Step {
                        call_id,
                        name,
                        input,
                        result: None,
                        awaiting_approval: Some(approval_id),
                        live_output: Vec::new(),
                        approval_text: Some(summary.clone()),
                    }),
                }
            }
        }
        Vec::new()
    }

    fn on_resync_notice(&mut self, thread_id: &str, last_seq: u64) -> Vec<Outbound> {
        let Some(thread) = self.threads.get_mut(thread_id) else {
            return Vec::new();
        };
        if thread.resume_pending {
            // Dikirim sebagai bagian dari session.resume. Balasan resume (resync_required) menyusul.
            thread.last_seq = last_seq;
            return request_reload(thread);
        }
        // Langganan live dihentikan karena klien terlalu lambat. Sambung ulang dari seq yang diterapkan.
        if !self.connected {
            return Vec::new();
        }
        vec![issue_resume(&mut self.next_id, &mut self.pending, thread)]
    }

    fn on_response(&mut self, id: Option<u64>, outcome: Result<Value, RpcError>) -> Vec<Outbound> {
        let Some(pending) = id.and_then(|id| self.pending.remove(&id)) else {
            return Vec::new();
        };
        match pending {
            Pending::Send {
                thread_id,
                client_msg_id,
            } => {
                self.on_send_response(&thread_id, &client_msg_id, outcome);
                Vec::new()
            }
            // Hasil `cancelled` tidak mengubah state. Status pesan datang dari event atau -32800.
            Pending::Cancel | Pending::Approve => Vec::new(),
            Pending::Resume { thread_id } => self.on_resume_response(&thread_id, outcome),
            Pending::History => {
                if let Ok(value) = outcome {
                    self.history = parse_history(&value);
                }
                Vec::new()
            }
            Pending::Search => {
                if let Ok(value) = outcome {
                    self.search_hits = parse_history(&value);
                }
                Vec::new()
            }
            Pending::Open { thread_id } => {
                if let Ok(value) = outcome {
                    self.restore_thread(&thread_id, &value);
                }
                Vec::new()
            }
            Pending::Delete { thread_id } => {
                if let Ok(value) = outcome {
                    if value.get("deleted").and_then(Value::as_bool) == Some(true) {
                        self.forget_thread(&thread_id);
                    }
                }
                Vec::new()
            }
        }
    }

    fn on_send_response(
        &mut self,
        thread_id: &str,
        client_msg_id: &str,
        outcome: Result<Value, RpcError>,
    ) {
        let Some(message) = self.threads.get_mut(thread_id).and_then(|t| {
            t.messages
                .iter_mut()
                .find(|m| m.client_msg_id == client_msg_id)
        }) else {
            return;
        };
        // Server sudah menjawab, jadi pesan tidak perlu dikirim ulang. Selesai hanya dari event.
        message.acknowledged = true;
        match outcome {
            // `duplicate` dan `text` hanya informasi. Hasil lengkap datang lewat chat.done.
            Ok(_) => {}
            Err(error) if error.code == ERR_CANCELLED => message.status = Status::Cancelled,
            Err(error) if error.code == ERR_THREAD_BUSY => {
                message.status = Status::Failed("thread sedang dipakai aliran lain".to_owned());
            }
            Err(error) => message.status = Status::Failed(error.message),
        }
    }

    fn on_resume_response(
        &mut self,
        thread_id: &str,
        outcome: Result<Value, RpcError>,
    ) -> Vec<Outbound> {
        let Some(thread) = self.threads.get_mut(thread_id) else {
            return Vec::new();
        };
        thread.resume_pending = false;
        match outcome {
            Ok(value) => match parse_resume_result(&value) {
                Some(result) if result.resync_required => {
                    thread.last_seq = result.last_seq;
                    request_reload(thread)
                }
                _ => Vec::new(),
            },
            Err(error) => {
                thread.reload = Reload::Failed(error.message);
                Vec::new()
            }
        }
    }
}

impl ChatState {
    /// Memasukkan thread dari riwayat ke memori. Hanya dipanggil saat thread belum ada.
    fn restore_thread(&mut self, thread_id: &str, value: &Value) {
        if self.threads.contains_key(thread_id) {
            return;
        }
        self.threads.insert(
            thread_id.to_owned(),
            Thread {
                id: thread_id.to_owned(),
                messages: parse_stored_messages(value),
                last_seq: 0,
                reload: Reload::None,
                resume_pending: false,
                persisted: true,
            },
        );
        self.restore_snapshot(thread_id, value);
    }

    /// Menghapus thread dari daftar dan dari memori. Thread yang sedang berjalan tidak pernah dihapus.
    fn forget_thread(&mut self, thread_id: &str) {
        self.history.retain(|item| item.id != thread_id);
        self.search_hits.retain(|item| item.id != thread_id);
        if self
            .threads
            .get(thread_id)
            .is_some_and(|thread| !thread.busy())
        {
            self.threads.remove(thread_id);
        }
    }
}

/// Daftar `threads` dari `chat.threads.list` atau `chat.search`. Entri tanpa `id` dibuang.
fn parse_history(value: &Value) -> Vec<HistoryItem> {
    value
        .get("threads")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let id = item.get("id")?.as_str()?.to_owned();
                    Some(HistoryItem {
                        id,
                        title: item
                            .get("title")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned(),
                        updated_at: item.get("updated_at").and_then(Value::as_i64).unwrap_or(0),
                        message_count: item
                            .get("message_count")
                            .and_then(Value::as_i64)
                            .unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Pesan dari `chat.thread.get`: setiap pesan `user` menjadi satu [`Message`], dan balasan `assistant`
/// yang mengikutinya menjadi isinya. Balasan tanpa pesan pengguna sebelumnya dibuang.
/// Pesan tanpa balasan ditandai gagal: thread dari riwayat tidak sedang berjalan, jadi balasannya
/// tidak pernah tersimpan.
fn parse_stored_messages(value: &Value) -> Vec<Message> {
    let mut out: Vec<Message> = Vec::new();
    let items = value
        .get("messages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    for (index, item) in items.enumerate() {
        let text = item
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        match item.get("role").and_then(Value::as_str) {
            Some("user") => out.push(Message::stored(
                format!("stored-{index}"),
                text,
                String::new(),
            )),
            Some("assistant") => {
                if let Some(last) = out.last_mut() {
                    last.reply = text;
                }
            }
            _ => {}
        }
    }
    for message in &mut out {
        if message.reply.is_empty() {
            message.status = Status::Failed(NO_STORED_REPLY.to_owned());
        }
    }
    out
}

/// Alasan yang ditampilkan untuk pesan dari riwayat yang balasannya tidak tersimpan.
pub const NO_STORED_REPLY: &str = "balasan tidak tersimpan";

fn issue_resume(
    next_id: &mut u64,
    pending: &mut HashMap<u64, Pending>,
    thread: &mut Thread,
) -> Outbound {
    thread.resume_pending = true;
    let id = *next_id;
    *next_id += 1;
    pending.insert(
        id,
        Pending::Resume {
            thread_id: thread.id.clone(),
        },
    );
    Outbound::Send(rpc::session_resume(id, &thread.id, thread.last_seq))
}

fn request_reload(thread: &mut Thread) -> Vec<Outbound> {
    if thread.reload == Reload::Needed {
        return Vec::new();
    }
    thread.reload = Reload::Needed;
    vec![Outbound::LoadSnapshot {
        thread_id: thread.id.clone(),
    }]
}

#[cfg(test)]
#[path = "state_test.rs"]
mod state_test;

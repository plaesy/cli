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
use serde_json::Value;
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub client_msg_id: String,
    pub user_text: String,
    pub reply: String,
    pub status: Status,
    /// Balasan `chat.send` sudah diterima. Pesan yang belum diakui dikirim ulang saat tersambung.
    pub acknowledged: bool,
}

impl Message {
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
    Resume {
        thread_id: String,
    },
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
        let line = rpc::chat_send(id, thread_id, client_msg_id, text);
        if line.len() > rpc::MAX_MESSAGE_BYTES {
            return Err(SendError::TooLarge { bytes: line.len() });
        }
        self.next_id += 1;
        thread.messages.push(Message {
            client_msg_id: client_msg_id.to_owned(),
            user_text: text.to_owned(),
            reply: String::new(),
            status: Status::Sending,
            acknowledged: false,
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

    /// Koneksi terbentuk. Mengembalikan `session.resume` untuk tiap thread, lalu `chat.send` ulang
    /// untuk pesan yang belum diakui.
    pub fn on_connected(&mut self) -> Vec<Outbound> {
        self.connected = true;
        self.pending.clear();
        let mut out = Vec::new();
        for thread in self.threads.values_mut() {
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
                out.push(Outbound::Send(rpc::chat_send(
                    id,
                    &thread.id,
                    &message.client_msg_id,
                    &message.user_text,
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
            Pending::Cancel => Vec::new(),
            Pending::Resume { thread_id } => self.on_resume_response(&thread_id, outcome),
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

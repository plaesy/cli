//! Log event per thread untuk endpoint WebSocket: nomor urut (`seq`), buffer replay yang
//! dibatasi jumlah dan ukuran, serta catatan `client_msg_id` untuk idempotensi `chat.send`.
//!
//! Semua state berada di memori proses. Restart server menghapusnya, dan klien lalu menerima
//! `resync_required` karena `seq` mulai lagi dari 1.

use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::{broadcast, oneshot, watch};

/// Jumlah event maksimum yang disimpan per thread untuk replay.
pub const DEFAULT_MAX_EVENTS: usize = 500;
/// Ukuran maksimum buffer replay per thread, dalam byte JSON.
pub const DEFAULT_MAX_BYTES: usize = 1024 * 1024;
/// Kapasitas siaran live per thread. Penerima yang tertinggal lebih dari ini diberi `resync_required`.
const LIVE_CAPACITY: usize = 1024;
/// Jumlah permintaan `chat.send` yang selesai dan masih diingat untuk idempotensi.
const MAX_REMEMBERED_REQUESTS: usize = 1000;

/// Batas buffer replay.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_events: usize,
    pub max_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_events: DEFAULT_MAX_EVENTS,
            max_bytes: DEFAULT_MAX_BYTES,
        }
    }
}

/// Satu event yang sudah diberi `seq`. `line` adalah JSON notification lengkap.
#[derive(Debug, Clone)]
pub struct Event {
    pub seq: u64,
    pub line: Arc<str>,
}

/// Keadaan thread untuk `GET /v1/chat/threads/{id}`.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// Seq event terakhir. `0` bila belum ada event.
    pub latest: u64,
    /// Event yang masih ada di buffer, urut seq.
    pub events: Vec<Event>,
    /// `true` bila sebagian event sudah keluar dari buffer, sehingga `events` tidak lengkap.
    pub truncated: bool,
}

/// Hasil akhir sebuah `chat.send`, disimpan untuk idempotensi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Teks akhir yang dikirim.
    Done(String),
    /// Kode dan pesan galat JSON-RPC.
    Failed(i64, &'static str),
}

/// Pengirim pembatal aliran aktif. Menjatuhkannya membatalkan aliran.
pub type Cancel = oneshot::Sender<()>;

/// Penerima hasil satu `client_msg_id`. Nilai `None` berarti masih berjalan.
pub type Pending = watch::Receiver<Option<Outcome>>;

/// Log satu thread.
pub struct ThreadLog {
    next_seq: u64,
    events: VecDeque<Event>,
    bytes: usize,
    live: broadcast::Sender<Event>,
    requests: HashMap<String, Pending>,
    done_order: VecDeque<String>,
    active: Option<(String, Cancel)>,
}

impl ThreadLog {
    fn new() -> Self {
        let (live, _) = broadcast::channel(LIVE_CAPACITY);
        Self {
            next_seq: 1,
            events: VecDeque::new(),
            bytes: 0,
            live,
            requests: HashMap::new(),
            done_order: VecDeque::new(),
            active: None,
        }
    }

    /// Seq event terakhir. `0` bila belum ada event.
    #[must_use]
    pub fn latest(&self) -> u64 {
        self.next_seq - 1
    }

    /// Menerbitkan satu event. `build` menerima seq dan mengembalikan JSON notification.
    pub fn publish(&mut self, limits: Limits, build: impl FnOnce(u64) -> Value) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        let line: Arc<str> = build(seq).to_string().into();
        self.bytes += line.len();
        let event = Event { seq, line };
        self.events.push_back(event.clone());
        while self.events.len() > limits.max_events || self.bytes > limits.max_bytes {
            let Some(old) = self.events.pop_front() else {
                break;
            };
            self.bytes -= old.line.len();
        }
        // Tidak ada penerima aktif bukan galat: event tetap ada di buffer.
        let _ = self.live.send(event);
        seq
    }

    /// Event dengan seq > `last_seq` dari buffer. `None` bila `last_seq` sudah keluar dari buffer
    /// atau melampaui `latest` (misalnya setelah restart), sehingga klien harus memuat state penuh.
    #[must_use]
    pub fn replay_after(&self, last_seq: u64) -> Option<Vec<Event>> {
        if last_seq > self.latest() {
            return None;
        }
        let oldest = self.events.front().map_or(self.next_seq, |event| event.seq);
        if last_seq.saturating_add(1) < oldest {
            return None;
        }
        Some(
            self.events
                .iter()
                .filter(|event| event.seq > last_seq)
                .cloned()
                .collect(),
        )
    }

    /// Seluruh event yang ada di buffer, urut seq. Tidak menyaring apa pun.
    #[must_use]
    pub fn buffered(&self) -> Vec<Event> {
        self.events.iter().cloned().collect()
    }

    /// Berlangganan event baru. Dipanggil di bawah kunci yang sama dengan `replay_after`,
    /// sehingga replay dan langganan tidak tumpang tindih dan tidak ada celah.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.live.subscribe()
    }

    /// Memasang permintaan baru. Mengembalikan `false` bila thread sudah punya aliran aktif.
    pub fn start(&mut self, client_msg_id: &str, cancel: Cancel, pending: Pending) -> bool {
        if self.active.is_some() {
            return false;
        }
        self.requests.insert(client_msg_id.to_owned(), pending);
        self.active = Some((client_msg_id.to_owned(), cancel));
        true
    }

    /// Pending untuk `client_msg_id` yang sudah pernah dikirim (berjalan atau selesai).
    #[must_use]
    pub fn pending(&self, client_msg_id: &str) -> Option<Pending> {
        self.requests.get(client_msg_id).cloned()
    }

    /// Mengambil aliran aktif dan membatalkannya. Mengembalikan `true` bila ada.
    pub fn cancel_active(&mut self) -> bool {
        self.active.take().is_some()
    }

    /// Menandai permintaan selesai dan mengosongkan slot aktif bila masih milik `client_msg_id`.
    pub fn finish(&mut self, client_msg_id: &str) {
        if self
            .active
            .as_ref()
            .is_some_and(|(id, _)| id == client_msg_id)
        {
            self.active = None;
        }
        self.done_order.push_back(client_msg_id.to_owned());
        while self.done_order.len() > MAX_REMEMBERED_REQUESTS {
            if let Some(old) = self.done_order.pop_front() {
                self.requests.remove(&old);
            }
        }
    }
}

/// Semua thread, dibagi antar koneksi agar resume dan idempotensi bertahan setelah reconnect.
pub struct Logs {
    threads: Mutex<HashMap<String, ThreadLog>>,
    limits: Limits,
    /// Permintaan persetujuan yang menunggu keputusan: `approval_id` → (thread, pengirim).
    approvals: Mutex<HashMap<String, (String, std::sync::mpsc::Sender<bool>)>>,
}

/// Nomor urut permintaan persetujuan. Cukup unik per proses.
static APPROVAL_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Logs {
    #[must_use]
    pub fn new(limits: Limits) -> Self {
        Self {
            threads: Mutex::new(HashMap::new()),
            limits,
            approvals: Mutex::new(HashMap::new()),
        }
    }

    /// Membuka permintaan persetujuan untuk `thread_id`. Mengembalikan id dan penerima keputusan.
    pub fn open_approval(&self, thread_id: &str) -> (String, std::sync::mpsc::Receiver<bool>) {
        let approval_id = format!(
            "ap-{}",
            APPROVAL_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let (decision, receiver) = std::sync::mpsc::channel();
        self.approvals
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(approval_id.clone(), (thread_id.to_owned(), decision));
        (approval_id, receiver)
    }

    /// Menutup permintaan yang sudah selesai atau habis waktunya.
    pub fn close_approval(&self, approval_id: &str) {
        self.approvals
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(approval_id);
    }

    /// Mengirim keputusan. Hanya berlaku untuk thread yang sama dengan permintaannya. `false` bila
    /// permintaan tidak ada, sudah diputuskan, atau sudah habis waktunya.
    pub fn decide_approval(&self, thread_id: &str, approval_id: &str, approved: bool) -> bool {
        let mut approvals = self
            .approvals
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let matches = approvals
            .get(approval_id)
            .is_some_and(|(owner, _)| owner == thread_id);
        if !matches {
            return false;
        }
        approvals
            .remove(approval_id)
            .is_some_and(|(_, decision)| decision.send(approved).is_ok())
    }

    #[must_use]
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Menjalankan `f` dengan kunci atas log `thread_id`, membuatnya bila belum ada.
    pub fn with_thread<R>(&self, thread_id: &str, f: impl FnOnce(&mut ThreadLog) -> R) -> R {
        let mut threads = self.lock();
        let log = threads
            .entry(thread_id.to_owned())
            .or_insert_with(ThreadLog::new);
        f(log)
    }

    /// Daftar thread yang sudah dikenal beserta seq terakhirnya, diurutkan menurut id. Membaca
    /// saja: tidak membuat thread baru.
    #[must_use]
    pub fn summaries(&self) -> Vec<(String, u64)> {
        let threads = self.lock();
        let mut summaries: Vec<(String, u64)> = threads
            .iter()
            .map(|(id, log)| (id.clone(), log.latest()))
            .collect();
        summaries.sort();
        summaries
    }

    /// Keadaan satu thread untuk dibaca klien. `None` bila thread belum pernah dipakai. Membaca
    /// saja: tidak membuat thread baru.
    #[must_use]
    pub fn snapshot(&self, thread_id: &str) -> Option<Snapshot> {
        let threads = self.lock();
        threads.get(thread_id).map(|log| Snapshot {
            latest: log.latest(),
            events: log.buffered(),
            truncated: log.replay_after(0).is_none(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, ThreadLog>> {
        self.threads.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

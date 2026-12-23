//! Penyimpanan thread chat web di server (SQLite). Thread bertahan setelah browser ditutup, server
//! restart, atau berpindah perangkat. Waktu diberikan pemanggil (detik Unix), jadi tes tidak bergantung pada jam.

use std::path::Path;

use std::sync::Mutex;

use plaesy_interface_http::ws::ThreadBook;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// Batas karakter satu pesan yang disimpan.
pub const MAX_MESSAGE_CHARS: usize = 100_000;
/// Batas panjang judul otomatis (karakter).
pub const TITLE_CHARS: usize = 60;
/// Batas jumlah hasil daftar atau pencarian.
pub const MAX_LIST: usize = 200;
/// Berkas database thread di folder data server.
pub const DB_FILE: &str = "chat_threads.sqlite";

/// Galat penyimpanan thread. `Invalid` aman ditampilkan ke klien; `Storage` tidak memuat path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreadError {
    Invalid(String),
    Storage(String),
}

impl std::fmt::Display for ThreadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) | Self::Storage(message) => f.write_str(message),
        }
    }
}

impl From<rusqlite::Error> for ThreadError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Storage(error.to_string())
    }
}

/// Ringkasan satu thread untuk daftar riwayat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadSummary {
    pub id: String,
    pub title: String,
    pub updated_at: i64,
    pub message_count: i64,
}

/// Satu pesan tersimpan. `role` hanya `user` atau `assistant`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMessage {
    pub role: String,
    pub text: String,
    pub created_at: i64,
}

/// Penyimpanan thread. Satu koneksi SQLite; pemanggil yang mengatur akses bersamaan.
pub struct ThreadStore {
    connection: Connection,
}

impl ThreadStore {
    /// Membuka (atau membuat) berkas SQLite di `path`, termasuk folder induknya.
    ///
    /// # Errors
    ///
    /// Folder tidak bisa dibuat, berkas tidak bisa dibuka, atau skema gagal dibuat.
    pub fn open(path: &Path) -> Result<Self, ThreadError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ThreadError::Storage(e.to_string()))?;
        }
        let connection = Connection::open(path)?;
        Self::from_connection(connection)
    }

    /// Penyimpanan di memori, untuk tes.
    ///
    /// # Errors
    ///
    /// Skema gagal dibuat.
    pub fn in_memory() -> Result<Self, ThreadError> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(connection: Connection) -> Result<Self, ThreadError> {
        connection.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS threads (
                 id TEXT PRIMARY KEY,
                 title TEXT,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS messages (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
                 role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
                 text TEXT NOT NULL,
                 created_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS messages_by_thread ON messages(thread_id, id);
             CREATE TABLE IF NOT EXISTS thread_events (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 thread_id TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
                 event TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS thread_events_by_thread ON thread_events(thread_id, id);",
        )?;
        Ok(Self { connection })
    }

    /// Menambahkan satu pesan ke thread. Thread dibuat bila belum ada; judul diambil dari pesan
    /// pertama pengguna.
    ///
    /// # Errors
    ///
    /// `thread_id` kosong atau terlalu panjang, `role` tidak dikenal, teks kosong atau terlalu panjang,
    /// atau penyimpanan gagal.
    pub fn append(
        &self,
        thread_id: &str,
        role: &str,
        text: &str,
        now: i64,
    ) -> Result<(), ThreadError> {
        check_thread_id(thread_id)?;
        if role != "user" && role != "assistant" {
            return Err(ThreadError::Invalid(
                "role harus user atau assistant".to_owned(),
            ));
        }
        let text = text.trim();
        if text.is_empty() {
            return Err(ThreadError::Invalid("pesan kosong".to_owned()));
        }
        if text.chars().count() > MAX_MESSAGE_CHARS {
            return Err(ThreadError::Invalid("pesan terlalu panjang".to_owned()));
        }
        let tx = self.connection.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO threads (id, title, updated_at) VALUES (?1, NULL, ?2)
             ON CONFLICT(id) DO UPDATE SET updated_at = excluded.updated_at",
            params![thread_id, now],
        )?;
        if role == "user" {
            let title: String = text.chars().take(TITLE_CHARS).collect();
            tx.execute(
                "UPDATE threads SET title = ?2 WHERE id = ?1 AND title IS NULL",
                params![thread_id, title],
            )?;
        }
        tx.execute(
            "INSERT INTO messages (thread_id, role, text, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![thread_id, role, text, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Daftar thread, terbaru dulu, paling banyak `limit` (dibatasi `MAX_LIST`).
    ///
    /// # Errors
    ///
    /// Penyimpanan gagal.
    pub fn list(&self, limit: usize) -> Result<Vec<ThreadSummary>, ThreadError> {
        let mut statement = self.connection.prepare(
            "SELECT t.id, COALESCE(t.title, ''), t.updated_at,
                    (SELECT COUNT(*) FROM messages m WHERE m.thread_id = t.id)
             FROM threads t ORDER BY t.updated_at DESC, t.id LIMIT ?1",
        )?;
        let rows = statement.query_map(params![clamp_limit(limit)], summary_from_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Semua pesan satu thread, urut dari yang paling lama. Thread tidak ada menghasilkan daftar kosong.
    ///
    /// # Errors
    ///
    /// `thread_id` tidak valid atau penyimpanan gagal.
    pub fn messages(&self, thread_id: &str) -> Result<Vec<StoredMessage>, ThreadError> {
        check_thread_id(thread_id)?;
        let mut statement = self.connection.prepare(
            "SELECT role, text, created_at FROM messages WHERE thread_id = ?1 ORDER BY id",
        )?;
        let rows = statement.query_map(params![thread_id], |row| {
            Ok(StoredMessage {
                role: row.get(0)?,
                text: row.get(1)?,
                created_at: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Menyimpan frame event JSON untuk pemulihan transcript setelah restart.
    pub fn append_event(&self, thread_id: &str, event: &str) -> Result<(), ThreadError> {
        check_thread_id(thread_id)?;
        if event.trim().is_empty() || event.chars().count() > MAX_MESSAGE_CHARS {
            return Err(ThreadError::Invalid("event tidak valid".to_owned()));
        }
        self.connection.execute(
            "INSERT INTO thread_events (thread_id, event) VALUES (?1, ?2)",
            params![thread_id, event],
        )?;
        Ok(())
    }

    /// Mengambil frame event JSON dalam urutan penerbitan.
    pub fn events(&self, thread_id: &str) -> Result<Vec<String>, ThreadError> {
        check_thread_id(thread_id)?;
        let mut statement = self
            .connection
            .prepare("SELECT event FROM thread_events WHERE thread_id = ?1 ORDER BY id")?;
        let rows = statement.query_map(params![thread_id], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Mencari thread yang punya pesan berisi `query` (tanpa peduli huruf besar/kecil ASCII).
    /// Karakter `%` dan `_` di `query` dianggap biasa, bukan wildcard.
    ///
    /// # Errors
    ///
    /// Query kosong, atau penyimpanan gagal.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<ThreadSummary>, ThreadError> {
        let needle = query.trim();
        if needle.is_empty() {
            return Err(ThreadError::Invalid("kata pencarian kosong".to_owned()));
        }
        let pattern = format!("%{}%", escape_like(needle));
        let mut statement = self.connection.prepare(
            "SELECT t.id, COALESCE(t.title, ''), t.updated_at,
                    (SELECT COUNT(*) FROM messages m WHERE m.thread_id = t.id)
             FROM threads t
             WHERE EXISTS (SELECT 1 FROM messages m WHERE m.thread_id = t.id AND m.text LIKE ?1 ESCAPE '\\')
             ORDER BY t.updated_at DESC, t.id LIMIT ?2",
        )?;
        let rows = statement.query_map(params![pattern, clamp_limit(limit)], summary_from_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Menghapus satu thread beserta pesannya. `false` bila thread tidak ada.
    ///
    /// # Errors
    ///
    /// `thread_id` tidak valid atau penyimpanan gagal.
    pub fn delete(&self, thread_id: &str) -> Result<bool, ThreadError> {
        check_thread_id(thread_id)?;
        let removed = self
            .connection
            .execute("DELETE FROM threads WHERE id = ?1", params![thread_id])?;
        Ok(removed > 0)
    }

    /// Menghapus thread yang terakhir diubah sebelum `cutoff` (detik Unix). Mengembalikan jumlah thread yang dihapus.
    /// Dipanggil dengan `cutoff = now - retensi`.
    ///
    /// # Errors
    ///
    /// Penyimpanan gagal.
    pub fn prune_before(&self, cutoff: i64) -> Result<usize, ThreadError> {
        let removed = self
            .connection
            .execute("DELETE FROM threads WHERE updated_at < ?1", params![cutoff])?;
        Ok(removed)
    }

    /// Judul satu thread, bila ada.
    ///
    /// # Errors
    ///
    /// Penyimpanan gagal.
    pub fn title(&self, thread_id: &str) -> Result<Option<String>, ThreadError> {
        check_thread_id(thread_id)?;
        let title = self
            .connection
            .query_row(
                "SELECT title FROM threads WHERE id = ?1",
                params![thread_id],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?;
        Ok(title.flatten())
    }
}

fn summary_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ThreadSummary> {
    Ok(ThreadSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        updated_at: row.get(2)?,
        message_count: row.get(3)?,
    })
}

fn check_thread_id(thread_id: &str) -> Result<(), ThreadError> {
    if thread_id.is_empty() || thread_id.chars().count() > 128 {
        return Err(ThreadError::Invalid(
            "thread_id harus 1–128 karakter".to_owned(),
        ));
    }
    Ok(())
}

fn clamp_limit(limit: usize) -> i64 {
    i64::try_from(limit.clamp(1, MAX_LIST)).unwrap_or(MAX_LIST as i64)
}

/// Escape untuk `LIKE ... ESCAPE '\'`: `\`, `%`, dan `_` dibuat literal.
fn escape_like(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Adaptor `ThreadStore` untuk server: thread dikunci per panggilan dan dikembalikan sebagai JSON.
pub struct SharedThreads {
    store: Mutex<ThreadStore>,
}

impl SharedThreads {
    #[must_use]
    pub fn new(store: ThreadStore) -> Self {
        Self {
            store: Mutex::new(store),
        }
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, ThreadStore>, String> {
        self.store
            .lock()
            .map_err(|_| "penyimpanan thread gagal".to_owned())
    }
}

/// Pesan galat untuk klien. Galat SQLite tidak diteruskan karena bisa memuat path berkas.
fn client_error(error: ThreadError) -> String {
    match error {
        ThreadError::Invalid(message) => message,
        ThreadError::Storage(_) => "penyimpanan thread gagal".to_owned(),
    }
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn summaries_json(rows: &[ThreadSummary]) -> Value {
    let items: Vec<Value> = rows
        .iter()
        .map(|row| {
            json!({
                "id": row.id,
                "title": row.title,
                "updated_at": row.updated_at,
                "message_count": row.message_count,
            })
        })
        .collect();
    json!({ "threads": items })
}

impl ThreadBook for SharedThreads {
    fn record(&self, thread_id: &str, role: &str, text: &str) -> Result<(), String> {
        self.lock()?
            .append(thread_id, role, text, now())
            .map_err(client_error)
    }

    fn list(&self, limit: usize) -> Result<Value, String> {
        let rows = self.lock()?.list(limit).map_err(client_error)?;
        Ok(summaries_json(&rows))
    }

    fn get(&self, thread_id: &str) -> Result<Value, String> {
        let store = self.lock()?;
        let title = store.title(thread_id).map_err(client_error)?;
        let messages = store.messages(thread_id).map_err(client_error)?;
        let events = store.events(thread_id).map_err(client_error)?;
        let items: Vec<Value> = messages
            .iter()
            .map(|m| json!({ "role": m.role, "text": m.text, "created_at": m.created_at }))
            .collect();
        let events = events
            .into_iter()
            .filter_map(|event| serde_json::from_str::<Value>(&event).ok())
            .collect::<Vec<_>>();
        Ok(json!({ "id": thread_id, "title": title, "messages": items, "events": events }))
    }

    fn search(&self, query: &str, limit: usize) -> Result<Value, String> {
        let rows = self.lock()?.search(query, limit).map_err(client_error)?;
        Ok(summaries_json(&rows))
    }

    fn delete(&self, thread_id: &str) -> Result<Value, String> {
        let deleted = self.lock()?.delete(thread_id).map_err(client_error)?;
        Ok(json!({ "deleted": deleted }))
    }

    fn record_event(&self, thread_id: &str, event: &str) -> Result<(), String> {
        self.lock()?
            .append_event(thread_id, event)
            .map_err(client_error)
    }

    fn events(&self, thread_id: &str) -> Result<Value, String> {
        let events = self.lock()?.events(thread_id).map_err(client_error)?;
        let events = events
            .into_iter()
            .filter_map(|event| serde_json::from_str::<Value>(&event).ok())
            .collect::<Vec<_>>();
        Ok(json!({ "events": events }))
    }
}

#[cfg(test)]
#[path = "chat_threads_test.rs"]
mod chat_threads_test;

//! Papan task untuk klien web (baca saja). Datanya dari `GET /v1/tasks`. Modul ini murni: tanpa
//! I/O, sehingga pengelompokan dan decode bisa diuji tanpa browser.

use serde_json::{json, Value};

/// Urutan kolom papan. Sama dengan folder status di vault.
pub const COLUMN_ORDER: [&str; 7] = [
    "backlog", "todo", "doing", "review", "blocked", "done", "archive",
];

/// Satu task seperti yang dikirim server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRow {
    pub spec: String,
    pub topic: String,
    pub status: String,
    pub name: String,
    pub title: String,
    pub phase: String,
}

/// Satu kolom papan: status dan task di dalamnya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub status: String,
    pub tasks: Vec<TaskRow>,
}

/// Mengurai body `{"tasks":[...]}`. Galat berarti bentuk body tidak sesuai kontrak.
///
/// # Errors
///
/// Field `tasks` tidak ada, atau salah satu item tidak punya field string yang diwajibkan.
pub fn decode_tasks(value: &Value) -> Result<Vec<TaskRow>, String> {
    let items = value
        .get("tasks")
        .and_then(Value::as_array)
        .ok_or_else(|| "field `tasks` tidak ada".to_owned())?;
    items
        .iter()
        .map(|item| {
            let field = |key: &str| {
                item.get(key)
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .ok_or_else(|| format!("field `{key}` tidak ada"))
            };
            Ok(TaskRow {
                spec: field("spec")?,
                topic: field("topic")?,
                status: field("status")?,
                name: field("name")?,
                title: field("title")?,
                phase: field("phase")?,
            })
        })
        .collect()
}

/// Mengelompokkan task per status. Kolom tetap ada walau kosong; status yang tidak dikenal
/// ditaruh di belakang, tidak dibuang.
#[must_use]
pub fn board(rows: &[TaskRow]) -> Vec<Column> {
    let mut columns: Vec<Column> = COLUMN_ORDER
        .iter()
        .map(|status| Column {
            status: (*status).to_owned(),
            tasks: Vec::new(),
        })
        .collect();
    for row in rows {
        if let Some(column) = columns.iter_mut().find(|c| c.status == row.status) {
            column.tasks.push(row.clone());
        } else {
            columns.push(Column {
                status: row.status.clone(),
                tasks: vec![row.clone()],
            });
        }
    }
    columns
}

/// Ringkasan satu baris untuk header halaman.
#[must_use]
pub fn summary_line(rows: &[TaskRow]) -> String {
    let count = |status: &str| rows.iter().filter(|row| row.status == status).count();
    format!(
        "{} task · {} berjalan · {} terblokir · {} selesai",
        rows.len(),
        count("doing"),
        count("blocked"),
        count("done")
    )
}

/// Keputusan yang bisa diambil orang dari papan. Nama kawat sama dengan `Action` di server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// `review` → `done`.
    Approve,
    /// `review` → `todo`, kembali ke agen.
    RequestChanges,
    /// `blocked` → `todo`.
    Unblock,
    /// `doing` → `blocked`, dengan alasan.
    Block,
}

impl Decision {
    /// Nama aksi di body `POST /v1/tasks/{name}/action`.
    #[must_use]
    pub fn wire(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::RequestChanges => "request_changes",
            Self::Unblock => "unblock",
            Self::Block => "block",
        }
    }

    /// Label tombol, dalam bahasa Indonesia.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Approve => "Setujui",
            Self::RequestChanges => "Minta revisi",
            Self::Unblock => "Lepas blokir",
            Self::Block => "Blokir",
        }
    }
}

/// Keputusan yang tersedia untuk task di `status`. Status lain tidak punya keputusan.
#[must_use]
pub fn decisions_for(status: &str) -> &'static [Decision] {
    match status {
        "review" => &[Decision::Approve, Decision::RequestChanges],
        "blocked" => &[Decision::Unblock],
        "doing" => &[Decision::Block],
        _ => &[],
    }
}

/// Task yang menunggu keputusan orang: di `review` dahulu, lalu `blocked`. Urutan dalam status
/// mengikuti daftar asal.
#[must_use]
pub fn needs_you(rows: &[TaskRow]) -> Vec<TaskRow> {
    let mut waiting: Vec<TaskRow> = rows
        .iter()
        .filter(|row| row.status == "review")
        .cloned()
        .collect();
    waiting.extend(rows.iter().filter(|row| row.status == "blocked").cloned());
    waiting
}

impl Decision {
    /// `true` bila keputusan ini wajib membawa teks: catatan revisi atau alasan blokir.
    #[must_use]
    pub fn needs_note(self) -> bool {
        matches!(self, Self::RequestChanges | Self::Block)
    }

    /// Label kotak teks dan tombol kirimnya.
    #[must_use]
    pub fn note_prompt(self) -> (&'static str, &'static str) {
        match self {
            Self::Block => ("Alasan blokir", "Kirim alasan"),
            _ => ("Catatan untuk agen", "Kirim revisi"),
        }
    }
}

/// Body `POST /v1/tasks/{name}/action`. Catatan dikirim di `reason` bila keputusan memintanya.
#[must_use]
pub fn decision_body(decision: Decision, note: Option<&str>) -> Value {
    match note {
        Some(note) => json!({ "action": decision.wire(), "reason": note }),
        None => json!({ "action": decision.wire() }),
    }
}

/// Kemajuan satu topic. Task `archive` tidak dihitung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicProgress {
    pub topic: String,
    pub total: usize,
    pub done: usize,
    pub blocked: usize,
    pub percent: u8,
}

/// Kemajuan per topic, dalam urutan topic pertama kali muncul di daftar.
#[must_use]
pub fn topic_progress(rows: &[TaskRow]) -> Vec<TopicProgress> {
    let mut order: Vec<&str> = Vec::new();
    for row in rows {
        if row.status != "archive" && !order.contains(&row.topic.as_str()) {
            order.push(row.topic.as_str());
        }
    }
    order
        .into_iter()
        .map(|topic| {
            let mine: Vec<&TaskRow> = rows
                .iter()
                .filter(|row| row.topic == topic && row.status != "archive")
                .collect();
            let total = mine.len();
            let done = mine.iter().filter(|row| row.status == "done").count();
            let blocked = mine.iter().filter(|row| row.status == "blocked").count();
            let percent = (done * 100)
                .checked_div(total)
                .and_then(|value| u8::try_from(value).ok())
                .unwrap_or(0);
            TopicProgress {
                topic: topic.to_owned(),
                total,
                done,
                blocked,
                percent,
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "tasks_test.rs"]
mod tasks_test;

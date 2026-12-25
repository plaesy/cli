//! Aksi keputusan atas task dari web lokal: setujui, minta revisi, blokir, dan lepas blokir.
//!
//! Setiap aksi memakai fungsi transisi yang sama dengan `plaesy tasks` (`complete_task`,
//! `move_task`, `block_task`, `unblock_task`), sehingga aturan dan kunci graf tidak berbeda dari CLI.
//! Rute hanya menerima permintaan dari origin lokal, karena ini mengubah folder task.

use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use plaesy_tasks::tasks;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

/// Panjang maksimal alasan blokir (karakter).
pub const MAX_REASON_CHARS: usize = 200;
/// Panjang maksimal catatan revisi (karakter).
pub const MAX_NOTE_CHARS: usize = 2000;
/// Panjang maksimal nama task (karakter).
pub const MAX_NAME_CHARS: usize = 120;

/// Aksi keputusan yang boleh dikirim dari web.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// `review` → `done`, keputusan reviewer.
    Approve,
    /// `review` → `todo`, kembali ke agen.
    RequestChanges,
    /// `doing` → `blocked`, dengan alasan.
    Block,
    /// `blocked` → `todo`.
    Unblock,
}

/// Mengurai nama aksi dari body. Nama yang tidak dikenal ditolak.
#[must_use]
pub fn parse_action(name: &str) -> Option<Action> {
    match name {
        "approve" => Some(Action::Approve),
        "request_changes" => Some(Action::RequestChanges),
        "block" => Some(Action::Block),
        "unblock" => Some(Action::Unblock),
        _ => None,
    }
}

/// `true` bila nama task aman dipakai sebagai nama folder: huruf, angka, `-`, `_`, `.`, tanpa `..`.
#[must_use]
pub fn valid_task_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_NAME_CHARS
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Alasan blokir: teks non-kosong, dipangkas, dan tidak lebih dari [`MAX_REASON_CHARS`].
#[must_use]
pub fn clean_reason(reason: &str) -> Option<String> {
    clean_text(reason, MAX_REASON_CHARS)
}

/// Catatan revisi: teks non-kosong, dipangkas, dan tidak lebih dari [`MAX_NOTE_CHARS`].
#[must_use]
pub fn clean_note(note: &str) -> Option<String> {
    clean_text(note, MAX_NOTE_CHARS)
}

fn clean_text(text: &str, max: usize) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Status yang diharapkan sebelum aksi, untuk pesan galat yang jelas.
#[must_use]
pub fn expected_status(action: Action) -> &'static str {
    match action {
        Action::Approve | Action::RequestChanges => "review",
        Action::Block => "doing",
        Action::Unblock => "blocked",
    }
}

#[derive(Clone)]
struct TaskActionApi {
    origins: Arc<[String]>,
}

#[derive(Deserialize)]
struct ActionBody {
    action: String,
    #[serde(default)]
    reason: String,
}

/// Router `POST /v1/tasks/{name}/action`. Hanya dipasang di mode lokal (loopback, tanpa OIDC).
pub fn task_actions_router(origins: Vec<String>) -> Router {
    Router::new()
        .route("/v1/tasks/{name}/action", post(apply_action))
        .with_state(TaskActionApi {
            origins: origins.into(),
        })
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

async fn apply_action(
    State(api): State<TaskActionApi>,
    Path(name): Path<String>,
    headers: HeaderMap,
    Json(body): Json<ActionBody>,
) -> Response {
    let from_local_app = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|origin| api.origins.iter().any(|allowed| allowed == origin));
    if !from_local_app {
        return error(StatusCode::FORBIDDEN, "origin not allowed");
    }
    if !valid_task_name(&name) {
        return error(StatusCode::BAD_REQUEST, "nama task tidak valid");
    }
    let Some(action) = parse_action(&body.action) else {
        return error(StatusCode::BAD_REQUEST, "aksi tidak dikenal");
    };
    // Blokir butuh alasan, minta revisi butuh catatan. Keduanya wajib dan dibatasi panjangnya.
    let text = match action {
        Action::Block => match clean_reason(&body.reason) {
            Some(reason) => Some(reason),
            None => {
                return error(
                    StatusCode::BAD_REQUEST,
                    "alasan blokir wajib diisi (maks 200 karakter)",
                )
            }
        },
        Action::RequestChanges => match clean_note(&body.reason) {
            Some(note) => Some(note),
            None => {
                return error(
                    StatusCode::BAD_REQUEST,
                    "catatan revisi wajib diisi (maks 2000 karakter)",
                )
            }
        },
        Action::Approve | Action::Unblock => None,
    };

    let result = tokio::task::spawn_blocking(move || run(action, &name, text.as_deref())).await;
    match result {
        Ok(Ok(status)) => Json(json!({ "ok": true, "status": status })).into_response(),
        // Pesan galat dari library memuat path lokal, jadi yang dikirim hanya pesan umum.
        Ok(Err(RunError::NotFound)) => error(StatusCode::NOT_FOUND, "task tidak ditemukan"),
        Ok(Err(RunError::Refused(action))) => error(
            StatusCode::CONFLICT,
            &format!(
                "aksi ditolak: task harus di status {}",
                expected_status(action)
            ),
        ),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "aksi gagal dijalankan"),
    }
}

/// Galat yang aman ditampilkan ke klien.
#[derive(Debug)]
pub enum RunError {
    NotFound,
    Refused(Action),
}

/// Menjalankan aksi pada vault dari folder kerja server. Mengembalikan status baru task.
///
/// # Errors
///
/// [`RunError::NotFound`] bila task tidak ada, [`RunError::Refused`] bila transisi ditolak
/// (status salah atau I/O gagal).
pub fn run(action: Action, name: &str, text: Option<&str>) -> Result<String, RunError> {
    let cwd = std::env::current_dir().map_err(|_| RunError::NotFound)?;
    let location = plaesy_tasks::tasks::location::locate(&cwd).map_err(|_| RunError::NotFound)?;
    let dir = location.tasks_dir;
    if tasks::find_task(&dir, name).is_none() {
        return Err(RunError::NotFound);
    }
    let outcome = match action {
        Action::Approve => tasks::complete_task(&dir, name),
        Action::RequestChanges => tasks::request_changes_task(&dir, name, text.unwrap_or("")),
        Action::Block => tasks::block_task(&dir, name, text.unwrap_or("")),
        Action::Unblock => tasks::unblock_task(&dir, name),
    };
    outcome.map_err(|_| RunError::Refused(action))?;
    let status = tasks::find_task(&dir, name)
        .map(|(status, _)| status.as_str().to_owned())
        .unwrap_or_default();
    Ok(status)
}

#[cfg(test)]
#[path = "task_actions_test.rs"]
mod task_actions_test;

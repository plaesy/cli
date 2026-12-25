//! Pengaturan chat (ADR 0011): model `view` tanpa I/O. Nilai kunci tidak pernah masuk ke view;
//! hanya status "terset" yang tampil. Endpoint `/v1/settings` ada di server lokal (`plaesy web start`).

use serde_json::{json, Value};

/// Provider yang bisa dipilih di halaman Settings. Harus sama dengan daftar di server.
pub const PROVIDERS: [&str; 3] = ["anthropic", "openai", "ollama"];

/// Pengaturan yang tampil di form. Tidak memuat nilai kunci.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsView {
    pub provider: String,
    pub model: String,
    pub endpoint: String,
    pub api_key_set: bool,
    /// Penalaran model (extended thinking) aktif.
    pub thinking: bool,
}

/// Membaca `GET /v1/settings`. Respons yang tidak sesuai bentuk menghasilkan galat yang aman ditampilkan.
///
/// # Errors
///
/// Field wajib tidak ada atau bertipe salah.
pub fn decode(body: &Value) -> Result<SettingsView, String> {
    let text = |key: &str| {
        body.get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| format!("field {key} tidak ada"))
    };
    Ok(SettingsView {
        provider: text("provider")?,
        model: text("model")?,
        endpoint: body
            .get("endpoint")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        api_key_set: body
            .get("api_key_set")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        thinking: body
            .get("thinking")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

/// Body `PUT /v1/settings`. Kunci kosong tidak dikirim, sehingga kunci yang tersimpan tetap dipakai.
#[must_use]
pub fn update_body(
    provider: &str,
    model: &str,
    endpoint: &str,
    api_key: &str,
    thinking: bool,
) -> Value {
    let mut body = json!({
        "provider": provider,
        "model": model,
        "endpoint": endpoint,
        "thinking": thinking,
    });
    if !api_key.trim().is_empty() {
        body["api_key"] = json!(api_key.trim());
    }
    body
}

/// Keterangan status kunci untuk satu provider. Ollama lokal tidak memakai kunci.
#[must_use]
pub fn key_status(provider: &str, api_key_set: bool) -> &'static str {
    match (provider, api_key_set) {
        ("ollama", _) => "Ollama lokal tidak memakai API key.",
        (_, true) => "API key sudah tersimpan. Kosongkan kolom ini untuk memakainya.",
        (_, false) => "API key belum tersimpan.",
    }
}

/// Label singkat untuk badge di samping kolom API key. Keterangan panjang ada di [`key_status`].
#[must_use]
pub fn key_badge(provider: &str, api_key_set: bool) -> &'static str {
    match (provider, api_key_set) {
        ("ollama", _) => "Lokal",
        (_, true) => "Tersimpan",
        (_, false) => "Belum tersimpan",
    }
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod settings_test;

/// Batas masa simpan riwayat chat (hari). Sama dengan batas di server.
pub const RETENTION_MIN: u32 = 1;
pub const RETENTION_MAX: u32 = 3650;

/// `true` bila `days` berada di dalam batas masa simpan.
#[must_use]
pub fn retention_valid(days: u32) -> bool {
    (RETENTION_MIN..=RETENTION_MAX).contains(&days)
}

/// Body `PUT /v1/chat/retention`.
#[must_use]
pub fn retention_body(days: u32) -> Value {
    json!({ "days": days })
}

/// Batas panjang personality (karakter). Sama dengan batas di server.
pub const PERSONALITY_MAX: usize = 2000;

/// Body `PUT /v1/chat/personality`.
#[must_use]
pub fn personality_body(text: &str) -> Value {
    json!({ "text": text })
}

/// Batas panjang path file konteks (karakter). Sama dengan batas di server.
pub const CONTEXT_PATH_MAX: usize = 260;

/// Body `PUT /v1/chat/context`.
#[must_use]
pub fn context_body(path: &str) -> Value {
    json!({ "path": path })
}

/// Membaca `path` dari respons `GET` atau `PUT /v1/chat/context`.
#[must_use]
pub fn parse_context(body: &Value) -> Option<String> {
    body.get("path").and_then(Value::as_str).map(str::to_owned)
}

/// Membaca `text` dari respons `GET` atau `PUT /v1/chat/personality`.
#[must_use]
pub fn parse_personality(body: &Value) -> Option<String> {
    body.get("text").and_then(Value::as_str).map(str::to_owned)
}

/// Membaca `days` dari respons `GET` atau `PUT /v1/chat/retention`.
#[must_use]
pub fn parse_retention(body: &Value) -> Option<u32> {
    body.get("days")
        .and_then(Value::as_u64)
        .and_then(|d| u32::try_from(d).ok())
}

#[cfg(test)]
mod retention_tests {
    use super::*;

    #[test]
    fn retention_limits_match_the_server() {
        assert!(retention_valid(1));
        assert!(retention_valid(3650));
        assert!(!retention_valid(0));
        assert!(!retention_valid(3651));
    }

    #[test]
    fn personality_body_and_response_round_trip() {
        assert_eq!(personality_body("Santai"), json!({ "text": "Santai" }));
        assert_eq!(
            parse_personality(&json!({ "text": "Santai" })),
            Some("Santai".to_owned())
        );
        assert_eq!(parse_personality(&json!({})), None);
        assert_eq!(PERSONALITY_MAX, 2000);
    }

    #[test]
    fn context_body_and_response_round_trip() {
        assert_eq!(context_body("AGENTS.md"), json!({ "path": "AGENTS.md" }));
        assert_eq!(
            parse_context(&json!({ "path": "AGENTS.md" })),
            Some("AGENTS.md".to_owned())
        );
        assert_eq!(parse_context(&json!({})), None);
        assert_eq!(CONTEXT_PATH_MAX, 260);
    }

    #[test]
    fn retention_body_and_response_round_trip() {
        assert_eq!(retention_body(30), json!({ "days": 30 }));
        assert_eq!(parse_retention(&json!({ "days": 90 })), Some(90));
        assert_eq!(parse_retention(&json!({})), None);
        assert_eq!(parse_retention(&json!({ "days": -1 })), None);
    }
}

//! Skills (web): daftar dan editor `SKILL.md` di folder skill Plaesy. Model murni tanpa I/O.
//! Isi skill tidak pernah ikut daftar. Batas dan aturan nama sama dengan server.

use serde_json::{json, Value};

/// Batas ukuran `SKILL.md` (byte). Sama dengan server.
pub const MAX_BYTES: usize = 64 * 1024;
/// Batas panjang nama (karakter). Sama dengan server.
pub const MAX_NAME_CHARS: usize = 64;

/// Satu baris daftar skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillRow {
    pub name: String,
    pub description: String,
    pub bytes: u64,
}

/// `true` bila nama memenuhi aturan server: huruf kecil, angka, `-`, `_`, dan tidak kosong.
#[must_use]
pub fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some((first, rest)) = bytes.split_first() else {
        return false;
    };
    name.chars().count() <= MAX_NAME_CHARS
        && (first.is_ascii_lowercase() || first.is_ascii_digit())
        && rest
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'_')
}

/// Membaca `skills` dari respons `GET /v1/skills`. Entri tanpa nama dibuang.
#[must_use]
pub fn parse_list(body: &Value) -> Vec<SkillRow> {
    body.get("skills")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(SkillRow {
                        name: item.get("name")?.as_str()?.to_owned(),
                        description: item
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned(),
                        bytes: item.get("bytes").and_then(Value::as_u64).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Membaca `content` dari respons `GET /v1/skills/{name}`.
#[must_use]
pub fn parse_content(body: &Value) -> Option<String> {
    body.get("content")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// Body `PUT /v1/skills/{name}`.
#[must_use]
pub fn save_body(content: &str) -> Value {
    json!({ "content": content })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_server_rule() {
        assert!(valid_name("tinjau-kode"));
        assert!(valid_name("1a_b"));
        assert!(!valid_name(""));
        assert!(!valid_name("Besar"));
        assert!(!valid_name("../x"));
        assert!(!valid_name("-depan"));
        assert!(!valid_name(&"a".repeat(MAX_NAME_CHARS + 1)));
    }

    #[test]
    fn list_skips_entries_without_a_name() {
        let body = json!({ "skills": [
            { "name": "satu", "description": "Pertama", "bytes": 12 },
            { "description": "tanpa nama" }
        ]});
        assert_eq!(
            parse_list(&body),
            vec![SkillRow {
                name: "satu".to_owned(),
                description: "Pertama".to_owned(),
                bytes: 12
            }]
        );
        assert!(parse_list(&json!({})).is_empty());
    }

    #[test]
    fn content_and_save_body_round_trip() {
        assert_eq!(
            parse_content(&json!({ "name": "x", "content": "isi" })),
            Some("isi".to_owned())
        );
        assert_eq!(parse_content(&json!({})), None);
        assert_eq!(save_body("isi"), json!({ "content": "isi" }));
    }
}

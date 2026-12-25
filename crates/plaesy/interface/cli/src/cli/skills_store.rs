//! Toko skill Plaesy untuk web: daftar, baca, simpan, dan hapus `<nama>/SKILL.md` di folder skill.
//!
//! Hanya folder skill Plaesy yang diubah. Nama skill dibatasi ke huruf kecil, angka, `-`, dan `_`,
//! sehingga tidak ada path yang bisa keluar dari folder. Symlink tidak diikuti dan tidak pernah dihapus.

use std::fs;
use std::path::{Path, PathBuf};

/// Batas ukuran `SKILL.md` (byte). Di atas ini simpan ditolak dan baca dihentikan.
pub const MAX_SKILL_BYTES: usize = 64 * 1024;
/// Batas panjang nama skill (karakter).
pub const MAX_NAME_CHARS: usize = 64;
/// Batas panjang deskripsi yang ditampilkan di daftar (karakter).
pub const MAX_DESCRIPTION_CHARS: usize = 200;
/// Jumlah skill maksimal yang disisipkan ke instruksi chat.
pub const INDEX_MAX_SKILLS: usize = 30;

/// Ringkasan satu skill untuk daftar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillSummary {
    pub name: String,
    pub description: String,
    pub bytes: u64,
}

/// Galat toko skill. Pesan `Invalid` aman ditampilkan ke klien.
#[derive(Debug, PartialEq, Eq)]
pub enum SkillError {
    Invalid(String),
    NotFound,
    Storage(String),
}

/// `true` bila `name` aman dipakai sebagai nama folder skill.
#[must_use]
pub fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some((first, rest)) = bytes.split_first() else {
        return false;
    };
    if name.chars().count() > MAX_NAME_CHARS {
        return false;
    }
    let is_start = first.is_ascii_lowercase() || first.is_ascii_digit();
    is_start
        && rest
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'_')
}

fn skill_dir(store: &Path, name: &str) -> Result<PathBuf, SkillError> {
    if !valid_name(name) {
        return Err(SkillError::Invalid(
            "nama skill hanya huruf kecil, angka, - dan _ (maks 64 karakter)".to_owned(),
        ));
    }
    Ok(store.join(name))
}

/// `true` bila `path` ada dan bukan symlink.
fn is_plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_file())
}

fn is_plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir())
}

/// Deskripsi dari frontmatter `description:`, atau baris teks pertama yang bukan judul.
fn describe(content: &str) -> String {
    let mut lines = content.lines();
    let found = if content.starts_with("---") {
        lines.next();
        let mut desc = None;
        for line in lines.by_ref() {
            if line.trim() == "---" {
                break;
            }
            if let Some(value) = line.strip_prefix("description:") {
                desc = Some(
                    value
                        .trim()
                        .trim_matches(|c| c == '"' || c == '\'')
                        .to_owned(),
                );
            }
        }
        desc
    } else {
        None
    };
    let text = found
        .or_else(|| {
            content
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty() && !line.starts_with('#'))
                .map(str::to_owned)
        })
        .unwrap_or_default();
    text.chars().take(MAX_DESCRIPTION_CHARS).collect()
}

/// Daftar skill di `store`, diurutkan menurut nama. Folder tanpa `SKILL.md`, symlink, dan nama
/// yang tidak valid dilewati. Folder yang belum ada berarti daftar kosong.
///
/// # Errors
///
/// Folder ada tetapi tidak bisa dibaca.
pub fn list(store: &Path) -> Result<Vec<SkillSummary>, SkillError> {
    if !store.is_dir() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(store).map_err(|e| SkillError::Storage(e.to_string()))?;
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !valid_name(&name) || !is_plain_dir(&entry.path()) {
            continue;
        }
        let file = entry.path().join("SKILL.md");
        if !is_plain_file(&file) {
            continue;
        }
        let bytes = fs::metadata(&file).map_or(0, |m| m.len());
        let description = fs::read_to_string(&file)
            .map(|text| describe(&text))
            .unwrap_or_default();
        out.push(SkillSummary {
            name,
            description,
            bytes,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// Isi `SKILL.md` skill `name`.
///
/// # Errors
///
/// Nama tidak valid, skill tidak ada, atau file lebih besar dari [`MAX_SKILL_BYTES`].
pub fn read(store: &Path, name: &str) -> Result<String, SkillError> {
    let file = skill_dir(store, name)?.join("SKILL.md");
    if !is_plain_file(&file) {
        return Err(SkillError::NotFound);
    }
    let meta = fs::metadata(&file).map_err(|e| SkillError::Storage(e.to_string()))?;
    if meta.len() > MAX_SKILL_BYTES as u64 {
        return Err(SkillError::Invalid(
            "SKILL.md terlalu besar untuk dibuka di web".to_owned(),
        ));
    }
    fs::read_to_string(&file).map_err(|e| SkillError::Storage(e.to_string()))
}

/// Menyimpan `SKILL.md` skill `name`, membuat folder bila perlu. Isi tidak boleh kosong atau
/// melebihi [`MAX_SKILL_BYTES`].
///
/// # Errors
///
/// Nama tidak valid, isi kosong atau terlalu besar, nama dipakai symlink, atau gagal menulis.
pub fn save(store: &Path, name: &str, content: &str) -> Result<(), SkillError> {
    let dir = skill_dir(store, name)?;
    if content.trim().is_empty() {
        return Err(SkillError::Invalid(
            "isi skill tidak boleh kosong".to_owned(),
        ));
    }
    if content.len() > MAX_SKILL_BYTES {
        return Err(SkillError::Invalid(format!(
            "isi skill maksimal {MAX_SKILL_BYTES} byte"
        )));
    }
    if fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(SkillError::Invalid(
            "nama itu dipakai symlink dan tidak diubah".to_owned(),
        ));
    }
    fs::create_dir_all(&dir).map_err(|e| SkillError::Storage(e.to_string()))?;
    let file = dir.join("SKILL.md");
    if fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(SkillError::Invalid(
            "SKILL.md berupa symlink dan tidak diubah".to_owned(),
        ));
    }
    fs::write(&file, content).map_err(|e| SkillError::Storage(e.to_string()))
}

/// Menghapus folder skill `name`. Symlink tidak pernah dihapus.
///
/// # Errors
///
/// Nama tidak valid, skill tidak ada, nama berupa symlink, atau gagal menghapus.
pub fn delete(store: &Path, name: &str) -> Result<(), SkillError> {
    let dir = skill_dir(store, name)?;
    if fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(SkillError::Invalid(
            "symlink tidak dihapus dari web".to_owned(),
        ));
    }
    if !is_plain_dir(&dir) {
        return Err(SkillError::NotFound);
    }
    fs::remove_dir_all(&dir).map_err(|e| SkillError::Storage(e.to_string()))
}

/// Blok ringkas untuk instruksi sistem: nama dan deskripsi skill. Isi skill tidak ikut, supaya
/// prompt tetap kecil. `None` bila tidak ada skill.
#[must_use]
pub fn index_block(store: &Path) -> Option<String> {
    let items = list(store).ok()?;
    if items.is_empty() {
        return None;
    }
    let mut lines = vec!["Skill yang tersedia (nama: deskripsi):".to_owned()];
    for item in items.iter().take(INDEX_MAX_SKILLS) {
        lines.push(format!("- {}: {}", item.name, item.description));
    }
    Some(lines.join("\n"))
}

#[cfg(test)]
#[path = "skills_store_test.rs"]
mod skills_store_test;

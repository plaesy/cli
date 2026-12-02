//! Penyimpanan portfolio di satu berkas JSON.
//!
//! Skema saat ini adalah 1. Berkas tanpa `schema` atau dengan nilai lain ditolak. Belum ada
//! migrasi karena belum ada skema kedua. Penyimpanan memakai berkas sementara lalu `rename`.

use std::fs;
use std::io;
use std::path::Path;

use plaesy_domain_portfolio::Portfolio;
use serde::{Deserialize, Serialize};

/// Versi skema berkas portfolio.
pub const SCHEMA: u32 = 1;

/// Galat penyimpanan.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("gagal membaca atau menulis berkas portfolio: {0}")]
    Io(#[from] io::Error),
    #[error("berkas portfolio tidak valid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("skema portfolio {found} tidak didukung (diharapkan {expected})")]
    Schema { found: u32, expected: u32 },
}

#[derive(Serialize, Deserialize)]
struct StoreFile {
    schema: u32,
    #[serde(flatten)]
    portfolio: Portfolio,
}

/// Membaca portfolio. Berkas yang belum ada dianggap portfolio kosong.
///
/// # Errors
///
/// Galat baca, JSON rusak, atau skema berbeda.
pub fn load(path: &Path) -> Result<Portfolio, StoreError> {
    match fs::read_to_string(path) {
        Ok(text) => decode(&text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Portfolio::default()),
        Err(error) => Err(StoreError::Io(error)),
    }
}

/// Menulis portfolio dengan berkas sementara lalu mengganti berkas tujuan.
///
/// # Errors
///
/// Galat tulis atau pembuatan folder induk.
pub fn save(path: &Path, portfolio: &Portfolio) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let text = encode(portfolio)?;
    let name = path.file_name().map_or_else(
        || "portfolio.json".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let temporary = path.with_file_name(format!("{name}.tmp"));
    fs::write(&temporary, text)?;
    fs::rename(&temporary, path)?;
    Ok(())
}

/// Mengubah portfolio menjadi teks JSON dengan skema.
///
/// # Errors
///
/// Galat serialisasi.
pub fn encode(portfolio: &Portfolio) -> Result<String, StoreError> {
    let file = StoreFile {
        schema: SCHEMA,
        portfolio: portfolio.clone(),
    };
    let mut text = serde_json::to_string_pretty(&file)?;
    text.push('\n');
    Ok(text)
}

/// Membaca teks JSON menjadi portfolio, dengan pemeriksaan skema.
///
/// # Errors
///
/// JSON rusak atau skema berbeda.
pub fn decode(text: &str) -> Result<Portfolio, StoreError> {
    let file: StoreFile = serde_json::from_str(text)?;
    if file.schema != SCHEMA {
        return Err(StoreError::Schema {
            found: file.schema,
            expected: SCHEMA,
        });
    }
    Ok(file.portfolio)
}

#[cfg(test)]
#[path = "store_test.rs"]
mod store_test;

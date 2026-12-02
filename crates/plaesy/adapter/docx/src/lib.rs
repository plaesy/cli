//! Adapter DOCX untuk model `document/1`.
//!
//! Impor membaca `word/document.xml` (dan `word/numbering.xml` bila ada). Konstruksi
//! di luar model tidak dibuang diam-diam: setiap kejadiannya dicatat di
//! [`Imported::losses`], diurutkan per nama. Ekspor menulis paket minimal yang bisa
//! dibuka Word. Ekspor tidak menulis `sectPr`, sehingga pengaturan halaman tidak ikut.
//!
//! Batas input (lihat [`Limits`]): ukuran tiap part, jumlah entri ZIP, dan kedalaman XML.
//! Pelanggaran menghasilkan [`DocxError`], bukan panic.

mod dom;
pub mod read;
pub mod write;

pub use read::{read, read_with, Imported};
pub use write::write;

use thiserror::Error;

/// Batas input impor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Ukuran maksimum satu part setelah didekompresi, dalam byte.
    pub max_part_bytes: u64,
    /// Jumlah maksimum entri dalam paket ZIP.
    pub max_entries: usize,
    /// Kedalaman maksimum elemen XML.
    pub max_depth: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_part_bytes: 64 * 1024 * 1024,
            max_entries: 1_000,
            max_depth: 256,
        }
    }
}

/// Galat impor atau ekspor DOCX.
#[derive(Debug, Error)]
pub enum DocxError {
    /// Berkas bukan paket ZIP yang bisa dibaca.
    #[error("bukan paket DOCX (ZIP) yang valid: {0}")]
    NotZip(String),
    /// Part wajib tidak ada.
    #[error("part wajib tidak ada: {0}")]
    MissingPart(&'static str),
    /// Part melebihi batas ukuran.
    #[error("part {name} melebihi batas {limit} byte")]
    PartTooLarge { name: String, limit: u64 },
    /// Paket punya terlalu banyak entri.
    #[error("paket punya {0} entri, batasnya {1}")]
    TooManyEntries(usize, usize),
    /// XML tidak valid atau tidak sesuai bentuk WordprocessingML.
    #[error("XML tidak valid: {0}")]
    Xml(String),
    /// DTD ditolak agar tidak ada entitas eksternal atau ledakan entitas.
    #[error("DTD (DOCTYPE) tidak diizinkan")]
    Dtd,
    /// Elemen terlalu dalam.
    #[error("kedalaman XML melebihi batas {0}")]
    TooDeep(usize),
    /// Hasil impor atau dokumen yang akan ditulis melanggar aturan model.
    #[error("dokumen melanggar aturan model: {0:?}")]
    Model(Vec<String>),
    /// Gagal menulis paket ZIP.
    #[error("gagal menulis paket: {0}")]
    Write(String),
}

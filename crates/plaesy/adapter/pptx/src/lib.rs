//! Adapter PPTX untuk workflow presentation terpilih.
//!
//! Cakupan yang didukung: urutan slide, judul, paragraf teks, nama layout, nama tema,
//! dan catatan pembicara. Bagian lain (gambar, grafik, tabel, media, animasi, transisi,
//! grup, konektor, objek tertanam) tidak dibaca. Bagian itu dicatat di `Deck::lost`.
//!
//! Batas ZIP melindungi dari arsip besar dan rasio kompresi tidak wajar.
//! Hasil tulis adalah paket minimal. Kompatibilitas dengan PowerPoint belum diverifikasi.

pub mod error;
mod read;
mod write;
mod xml;

pub use error::PptxError;
pub use read::read_pptx;
pub use write::{write_pptx, DEFAULT_LAYOUT, DEFAULT_THEME};

/// Ukuran berkas `.pptx` maksimum yang dibaca, dalam byte.
pub const MAX_ARCHIVE_BYTES: usize = 32 * 1024 * 1024;
/// Ukuran maksimum satu bagian setelah dekompresi, dalam byte.
pub const MAX_PART_BYTES: usize = 8 * 1024 * 1024;
/// Total ukuran setelah dekompresi untuk seluruh bagian yang dibaca, dalam byte.
pub const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
/// Jumlah entri maksimum dalam arsip.
pub const MAX_ENTRIES: usize = 2000;
/// Rasio dekompresi maksimum (ukuran asli dibagi ukuran terkompresi) per bagian.
pub const MAX_RATIO: u64 = 100;

#[cfg(test)]
#[path = "lib_test.rs"]
mod lib_test;

//! Galat adapter PPTX.

use plaesy_domain_presentation::DeckError;

/// Galat membaca atau menulis `.pptx`.
#[derive(Debug, thiserror::Error)]
pub enum PptxError {
    #[error("berkas bukan arsip ZIP yang valid")]
    NotZip,
    #[error("bagian {0} tidak ada dalam paket")]
    MissingPart(String),
    #[error("bagian {part} rusak: {detail}")]
    Malformed { part: String, detail: String },
    #[error("{what} melebihi batas {limit} byte")]
    TooLarge { what: String, limit: usize },
    #[error("arsip memiliki {count} entri (maksimum {max})")]
    TooManyEntries { count: usize, max: usize },
    #[error("bagian {0} memiliki rasio kompresi yang tidak wajar")]
    Ratio(String),
    #[error(transparent)]
    Model(#[from] DeckError),
    #[error("gagal menulis arsip ZIP: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("gagal menulis arsip: {0}")]
    Io(#[from] std::io::Error),
}

pub(crate) fn malformed(part: &str, detail: impl std::fmt::Display) -> PptxError {
    PptxError::Malformed {
        part: part.to_owned(),
        detail: detail.to_string(),
    }
}

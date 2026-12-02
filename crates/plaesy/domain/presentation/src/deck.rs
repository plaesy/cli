//! Model presentasi yang disederhanakan. Hanya teks, judul, layout, tema, dan catatan.
//! Bagian yang tidak didukung dicatat sebagai `Loss`, tidak pernah dibuang diam-diam.

use serde::{Deserialize, Serialize};

/// Jumlah slide maksimum per deck.
pub const MAX_SLIDES: usize = 500;
/// Panjang teks maksimum per slide (judul, paragraf, atau catatan), dalam byte.
pub const MAX_TEXT_BYTES: usize = 64 * 1024;

/// Satu presentasi.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Deck {
    /// Nama tema dari master pertama, bila ada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// Slide sesuai urutan presentasi.
    #[serde(default)]
    pub slides: Vec<Slide>,
    /// Bagian yang tidak didukung dan dilaporkan, bukan dibuang diam-diam.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<Loss>,
}

/// Satu slide.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Slide {
    /// Nama layout slide, bila ada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    /// Judul slide (placeholder judul).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Paragraf isi, satu entri per paragraf.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body: Vec<String>,
    /// Catatan pembicara.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// Bagian dokumen yang tidak didukung oleh model ini.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loss {
    /// Nomor slide (mulai dari 1), atau `None` bila berlaku untuk seluruh deck.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide: Option<usize>,
    /// Jenis bagian, misalnya `chart`, `picture`, `media`, `animation`.
    pub kind: String,
    /// Keterangan singkat.
    pub detail: String,
}

/// Galat validasi deck.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DeckError {
    #[error("terlalu banyak slide: {count} (maksimum {max})")]
    TooManySlides { count: usize, max: usize },
    #[error("teks slide {slide} terlalu panjang: {bytes} byte (maksimum {max})")]
    TextTooLong {
        slide: usize,
        bytes: usize,
        max: usize,
    },
}

/// Memeriksa batas ukuran deck.
///
/// # Errors
///
/// [`DeckError::TooManySlides`] bila slide melebihi [`MAX_SLIDES`],
/// [`DeckError::TextTooLong`] bila judul, paragraf, atau catatan melebihi [`MAX_TEXT_BYTES`].
pub fn validate(deck: &Deck) -> Result<(), DeckError> {
    if deck.slides.len() > MAX_SLIDES {
        return Err(DeckError::TooManySlides {
            count: deck.slides.len(),
            max: MAX_SLIDES,
        });
    }
    for (index, slide) in deck.slides.iter().enumerate() {
        let number = index + 1;
        let texts = slide
            .title
            .iter()
            .chain(slide.body.iter())
            .chain(slide.notes.iter());
        for text in texts {
            if text.len() > MAX_TEXT_BYTES {
                return Err(DeckError::TextTooLong {
                    slide: number,
                    bytes: text.len(),
                    max: MAX_TEXT_BYTES,
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "deck_test.rs"]
mod deck_test;

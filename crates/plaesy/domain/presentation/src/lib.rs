//! Konteks domain presentation (workflow presentation terpilih).
//!
//! - `deck`: model `Deck`, `Slide`, `Loss`, dan batas ukuran.
//! - `outline`: render teks deterministik untuk perbandingan dengan korpus referensi.
//!
//! Crate ini tidak boleh bergantung pada I/O. Format PPTX ada di `plaesy-adapter-pptx`.

pub mod deck;
pub mod outline;

pub use deck::{validate, Deck, DeckError, Loss, Slide, MAX_SLIDES, MAX_TEXT_BYTES};
pub use outline::render_outline;

//! Render outline teks. Keluarannya deterministik, sehingga korpus referensi bisa dibandingkan persis.

use std::fmt::Write;

use crate::deck::Deck;

/// Membuat outline Markdown dari deck.
///
/// Format per slide: judul, layout, paragraf sebagai daftar, catatan, lalu bagian yang hilang.
/// Setiap baris diakhiri `\n`. Deck kosong menghasilkan satu baris tema.
#[must_use]
pub fn render_outline(deck: &Deck) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Tema: {}", deck.theme.as_deref().unwrap_or("-"));
    for (index, slide) in deck.slides.iter().enumerate() {
        let number = index + 1;
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "## Slide {number}: {}",
            slide.title.as_deref().unwrap_or("(tanpa judul)")
        );
        if let Some(layout) = &slide.layout {
            let _ = writeln!(out, "Layout: {layout}");
        }
        for paragraph in &slide.body {
            let _ = writeln!(out, "- {paragraph}");
        }
        if let Some(notes) = &slide.notes {
            let _ = writeln!(out, "Catatan: {notes}");
        }
    }
    if !deck.lost.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "## Tidak didukung");
        for loss in &deck.lost {
            let place = loss
                .slide
                .map_or_else(|| "deck".to_owned(), |n| format!("slide {n}"));
            let _ = writeln!(out, "- {place}: {} ({})", loss.kind, loss.detail);
        }
    }
    out
}

#[cfg(test)]
#[path = "outline_test.rs"]
mod outline_test;

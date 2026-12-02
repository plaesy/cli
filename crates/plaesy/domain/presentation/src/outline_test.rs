use super::*;
use crate::deck::{Loss, Slide};

#[test]
fn empty_deck_renders_theme_line_only() {
    assert_eq!(render_outline(&Deck::default()), "# Tema: -\n");
}

#[test]
fn slides_render_title_layout_body_notes_and_losses() {
    let deck = Deck {
        theme: Some("Biru".to_owned()),
        slides: vec![
            Slide {
                layout: Some("Judul".to_owned()),
                title: Some("Selamat datang".to_owned()),
                body: vec!["poin satu".to_owned()],
                notes: Some("sapa peserta".to_owned()),
            },
            Slide::default(),
        ],
        lost: vec![Loss {
            slide: Some(2),
            kind: "chart".to_owned(),
            detail: "grafik tidak didukung".to_owned(),
        }],
    };
    let expected = "# Tema: Biru\n\n## Slide 1: Selamat datang\nLayout: Judul\n- poin satu\nCatatan: sapa peserta\n\n## Slide 2: (tanpa judul)\n\n## Tidak didukung\n- slide 2: chart (grafik tidak didukung)\n";
    assert_eq!(render_outline(&deck), expected);
}

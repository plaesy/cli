//! Korpus referensi: deck JSON ditulis ke PPTX, dibaca lagi, lalu outline-nya dibandingkan persis
//! dengan berkas `.outline.md` yang tersimpan. Ambang kecocokan: sama persis (byte demi byte).

use plaesy_adapter_pptx::{read_pptx, write_pptx};
use plaesy_domain_presentation::{render_outline, Deck};

fn check(deck_json: &str, expected_outline: &str) {
    let deck: Deck = serde_json::from_str(deck_json).expect("decode corpus deck");
    let bytes = write_pptx(&deck).expect("write corpus deck");
    let back = read_pptx(&bytes).expect("read written corpus deck");
    assert!(
        back.lost.is_empty(),
        "paket tulis tidak boleh punya bagian hilang"
    );
    assert_eq!(render_outline(&back), expected_outline);
}

#[test]
fn basic_corpus_outline_matches_reference() {
    check(
        include_str!("corpus/basic.json"),
        include_str!("corpus/basic.outline.md"),
    );
}

#[test]
fn single_slide_corpus_outline_matches_reference() {
    check(
        include_str!("corpus/single.json"),
        include_str!("corpus/single.outline.md"),
    );
}

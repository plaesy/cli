use std::io::Write;

use plaesy_domain_presentation::{Deck, DeckError, Slide, MAX_SLIDES};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::error::PptxError;
use crate::write::{DEFAULT_LAYOUT, DEFAULT_THEME};
use crate::{read_pptx, write_pptx, MAX_ARCHIVE_BYTES, MAX_ENTRIES, MAX_RATIO};

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;

/// Membangun arsip ZIP dari pasangan (nama, isi).
fn build(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in parts {
        writer.start_file(*name, options).expect("start part");
        writer.write_all(body).expect("write part");
    }
    writer.finish().expect("finish archive").into_inner()
}

/// Paket dengan satu slide, relasi slide, dan isi slide yang diberikan.
fn one_slide_package(slide_xml: &str) -> Vec<u8> {
    let presentation = format!(
        r#"<p:presentation {NS}><p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst></p:presentation>"#
    );
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/></Relationships>"#;
    build(&[
        ("ppt/presentation.xml", presentation.as_bytes()),
        ("ppt/_rels/presentation.xml.rels", rels.as_bytes()),
        ("ppt/slides/slide1.xml", slide_xml.as_bytes()),
    ])
}

fn sample_deck() -> Deck {
    Deck {
        theme: Some("Tema A".to_owned()),
        slides: vec![
            Slide {
                layout: Some("Judul".to_owned()),
                title: Some("A & B <c> \"kutip\"".to_owned()),
                body: vec!["satu".to_owned(), "dua".to_owned()],
                notes: Some("catatan baris 1\ncatatan baris 2".to_owned()),
            },
            Slide {
                layout: Some("Judul dan isi".to_owned()),
                title: None,
                body: vec!["hanya isi".to_owned()],
                notes: None,
            },
        ],
        lost: Vec::new(),
    }
}

#[test]
fn round_trip_keeps_titles_body_layouts_theme_and_notes() {
    let deck = sample_deck();
    let bytes = write_pptx(&deck).expect("write deck");
    let back = read_pptx(&bytes).expect("read written deck");
    assert_eq!(back, deck);
}

#[test]
fn deck_without_theme_or_layout_reads_back_with_defaults() {
    let deck = Deck {
        slides: vec![Slide {
            title: Some("Polos".to_owned()),
            ..Slide::default()
        }],
        ..Deck::default()
    };
    let back = read_pptx(&write_pptx(&deck).expect("write")).expect("read");
    assert_eq!(back.theme.as_deref(), Some(DEFAULT_THEME));
    assert_eq!(back.slides[0].layout.as_deref(), Some(DEFAULT_LAYOUT));
    assert_eq!(back.slides[0].title, deck.slides[0].title);
}

#[test]
fn empty_deck_round_trips_to_empty_slides() {
    let back = read_pptx(&write_pptx(&Deck::default()).expect("write")).expect("read");
    assert!(back.slides.is_empty());
    assert!(back.lost.is_empty());
}

#[test]
fn writing_over_slide_limit_is_rejected_before_packaging() {
    let deck = Deck {
        slides: vec![Slide::default(); MAX_SLIDES + 1],
        ..Deck::default()
    };
    assert!(matches!(
        write_pptx(&deck),
        Err(PptxError::Model(DeckError::TooManySlides { .. }))
    ));
}

#[test]
fn non_zip_input_is_rejected() {
    assert!(matches!(read_pptx(b"bukan zip"), Err(PptxError::NotZip)));
}

#[test]
fn missing_presentation_part_is_named() {
    let bytes = build(&[("ppt/other.xml", b"<x/>")]);
    match read_pptx(&bytes) {
        Err(PptxError::MissingPart(name)) => assert_eq!(name, "ppt/presentation.xml"),
        other => panic!("unexpected result: {other:?}"),
    }
}

#[test]
fn malformed_slide_xml_names_its_part() {
    let bytes = one_slide_package("<p:sld><p:cSld></p:sld>");
    match read_pptx(&bytes) {
        Err(PptxError::Malformed { part, .. }) => assert_eq!(part, "ppt/slides/slide1.xml"),
        other => panic!("unexpected result: {other:?}"),
    }
}

#[test]
fn unsupported_parts_are_reported_not_dropped() {
    let slide = format!(
        r#"<p:sld {NS}><p:cSld><p:spTree>
<p:sp><p:nvSpPr><p:cNvPr id="2" name="Judul"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>Judul tetap</a:t></a:r></a:p></p:txBody></p:sp>
<p:pic><p:nvPicPr/><p:blipFill/></p:pic>
<p:graphicFrame><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"/></a:graphic></p:graphicFrame>
</p:spTree></p:cSld><p:timing/></p:sld>"#
    );
    let deck = read_pptx(&one_slide_package(&slide)).expect("read package");
    assert_eq!(deck.slides[0].title.as_deref(), Some("Judul tetap"));
    let kinds: Vec<(&str, Option<usize>)> = deck
        .lost
        .iter()
        .map(|loss| (loss.kind.as_str(), loss.slide))
        .collect();
    assert_eq!(
        kinds,
        vec![
            ("picture", Some(1)),
            ("chart", Some(1)),
            ("animation", Some(1))
        ]
    );
}

#[test]
fn highly_compressible_part_is_rejected_as_ratio_bomb() {
    let filler = vec![b' '; 4 * 1024 * 1024];
    let bytes = build(&[("ppt/presentation.xml", &filler[..])]);
    match read_pptx(&bytes) {
        Err(PptxError::Ratio(part)) => assert_eq!(part, "ppt/presentation.xml"),
        other => panic!("unexpected result (limit {MAX_RATIO}): {other:?}"),
    }
}

#[test]
fn archive_over_size_limit_is_rejected_before_parsing() {
    let bytes = vec![0u8; MAX_ARCHIVE_BYTES + 1];
    assert!(matches!(read_pptx(&bytes), Err(PptxError::TooLarge { .. })));
}

#[test]
fn archive_with_too_many_entries_is_rejected() {
    let names: Vec<String> = (0..=MAX_ENTRIES).map(|i| format!("f/{i}.txt")).collect();
    let parts: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    let bytes = build(&parts);
    assert!(matches!(
        read_pptx(&bytes),
        Err(PptxError::TooManyEntries { .. })
    ));
}

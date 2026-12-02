use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::super::edit::{History, Op};
use super::render_svg;
use crate::designir::DesignError;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/design-ir-1")
}

fn load(path: &Path) -> Value {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("baca {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("json {}: {e}", path.display()))
}

fn fixtures() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(fixture_dir())
        .expect("buka fixture")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
}

fn minimal(frame: Value) -> Value {
    json!({
        "ir": "design-ir/1",
        "id": "dsg_min",
        "version": 1,
        "name": "min",
        "tokens": {},
        "components": [],
        "pages": [{ "id": "pg", "name": "p", "frames": [frame] }]
    })
}

#[test]
fn every_fixture_renders_deterministically() {
    let files = fixtures();
    assert_eq!(files.len(), 7, "tujuh fixture diharapkan");
    for file in files {
        let doc = load(&file);
        let first =
            render_svg(&doc, None).unwrap_or_else(|e| panic!("render {}: {e}", file.display()));
        let second = render_svg(&doc, None).expect("render kedua");
        assert_eq!(
            first,
            second,
            "render harus deterministik: {}",
            file.display()
        );
        assert!(first.svg.starts_with("<svg "), "{}", file.display());
        assert!(first.svg.ends_with("</svg>\n"), "{}", file.display());
        assert!(first.svg.contains("<rect") || first.svg.contains("<text"));
    }
}

#[test]
fn edit_changes_rendered_output_and_undo_restores_it() {
    let doc = load(&fixture_dir().join("dashboard-card.json"));
    let frame = doc["pages"][0]["frames"][0]["id"]
        .as_str()
        .expect("id")
        .to_string();
    let before = render_svg(&doc, None).expect("render awal");
    let mut history = History::new(doc).expect("valid");

    history
        .apply(&Op::SetField {
            id: frame,
            path: "width".into(),
            value: json!(333),
        })
        .expect("set lebar");
    let after = render_svg(history.doc(), None).expect("render setelah edit");
    assert!(after.svg.contains("width=\"333.00\""), "{}", after.svg);
    assert_ne!(before.svg, after.svg);

    history.undo().expect("undo");
    let restored = render_svg(history.doc(), None).expect("render pulih");
    assert_eq!(restored.svg, before.svg);
}

#[test]
fn auto_layout_sizes_frame_from_children_padding_and_gap() {
    // Dua rect 20x10, padding 10, gap 5, arah vertikal:
    // lebar = 10 + 20 + 10 = 40; tinggi = 10 + 10 + 5 + 10 + 10 = 45.
    let doc = minimal(json!({
        "id": "f",
        "type": "frame",
        "layout": { "mode": "auto", "direction": "vertical", "padding": 10, "gap": 5 },
        "children": [
            { "id": "r1", "type": "rect", "width": 20, "height": 10 },
            { "id": "r2", "type": "rect", "width": 20, "height": 10 }
        ]
    }));
    let rendered = render_svg(&doc, None).expect("render");
    assert!(
        rendered.svg.contains("width=\"40.00\" height=\"45.00\""),
        "{}",
        rendered.svg
    );
}

#[test]
fn text_is_escaped_and_missing_font_uses_default_size() {
    let doc = minimal(json!({
        "id": "f",
        "type": "frame",
        "width": 200,
        "height": 100,
        "children": [{ "id": "t", "type": "text", "text": "<a>&\"" }]
    }));
    let svg = render_svg(&doc, None).expect("render").svg;
    assert!(svg.contains("&lt;a&gt;&amp;&quot;"), "{svg}");
    assert!(svg.contains("font-size=\"16.00\""), "{svg}");
}

#[test]
fn unsupported_types_are_reported_as_notes_not_dropped_silently() {
    let doc = minimal(json!({
        "id": "f",
        "type": "frame",
        "width": 100,
        "height": 100,
        "children": [
            { "id": "i", "type": "image", "width": 10, "height": 10 },
            { "id": "i2", "type": "image", "width": 10, "height": 10 }
        ]
    }));
    let rendered = render_svg(&doc, None).expect("render");
    assert_eq!(
        rendered.notes,
        vec!["tipe image dirender sebagai placeholder".to_string()]
    );
    assert!(rendered.svg.contains("data-type=\"image\""));
}

#[test]
fn invalid_document_and_unknown_page_are_errors() {
    let bad = minimal(json!({ "id": "f", "type": "bogus" }));
    assert!(matches!(
        render_svg(&bad, None),
        Err(DesignError::Invalid(_))
    ));

    let doc = load(&fixture_dir().join("dashboard-card.json"));
    assert!(matches!(
        render_svg(&doc, Some("pg_tidak_ada")),
        Err(DesignError::Malformed(_))
    ));
}

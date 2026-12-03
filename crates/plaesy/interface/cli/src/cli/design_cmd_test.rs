//! Alur ujung-ke-ujung `plaesy design`: buka berkas, edit, simpan, buka lagi, render.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::{run, Action, Args};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../adapter/design-ir/tests/fixtures/design-ir-1/dashboard-card.json")
}

fn frame_id(path: &Path) -> String {
    let text = std::fs::read_to_string(path).expect("baca");
    let doc: Value = serde_json::from_str(&text).expect("json");
    doc["pages"][0]["frames"][0]["id"]
        .as_str()
        .expect("id frame")
        .to_string()
}

#[test]
fn edit_save_reopen_and_render_round_trip() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("dashboard.json");
    std::fs::copy(fixture(), &file).expect("salin fixture");
    let frame = frame_id(&file);

    let ops = dir.path().join("ops.json");
    std::fs::write(
        &ops,
        json!([
            { "op": "set", "id": frame, "path": "width", "value": 333 },
            { "op": "add_node", "parent": frame, "index": 0,
              "node": { "id": "nd_cli_rect", "type": "rect", "width": 9, "height": 9,
                        "style": { "fill": "color.primary" } } }
        ])
        .to_string(),
    )
    .expect("tulis ops");

    run(&Args {
        action: Action::Edit {
            file: file.clone(),
            ops: ops.clone(),
            output: None,
        },
    })
    .expect("edit");

    // Buka lagi dari disk: validasi harus lolos dan perubahan harus tersimpan.
    run(&Args {
        action: Action::Validate { file: file.clone() },
    })
    .expect("validate setelah simpan");

    let svg_path = dir.path().join("out.svg");
    run(&Args {
        action: Action::Render {
            file: file.clone(),
            page: None,
            output: Some(svg_path.clone()),
        },
    })
    .expect("render");
    let svg = std::fs::read_to_string(&svg_path).expect("baca svg");
    assert!(svg.contains("width=\"333.00\""), "{svg}");
    assert!(svg.contains("width=\"9.00\" height=\"9.00\""), "{svg}");
    assert!(!dir.path().join("dashboard.json.tmp").exists());
}

#[test]
fn failed_edit_leaves_saved_file_untouched() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("dashboard.json");
    std::fs::copy(fixture(), &file).expect("salin fixture");
    let before = std::fs::read(&file).expect("baca");
    let frame = frame_id(&file);

    let ops = dir.path().join("ops.json");
    std::fs::write(
        &ops,
        json!([
            { "op": "set", "id": frame, "path": "width", "value": 10 },
            { "op": "add_node", "parent": frame, "index": 0,
              "node": { "id": "nd_bad", "type": "bogus" } }
        ])
        .to_string(),
    )
    .expect("tulis ops");

    let error = run(&Args {
        action: Action::Edit {
            file: file.clone(),
            ops,
            output: None,
        },
    })
    .expect_err("perintah kedua harus gagal");
    assert!(error.to_string().contains("perintah ke-2"), "{error}");
    assert_eq!(std::fs::read(&file).expect("baca ulang"), before);
}

#[test]
fn validate_rejects_a_broken_document() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("broken.json");
    std::fs::write(&file, r#"{"ir":"design-ir/1","id":"x","version":1,"name":"x","tokens":{},"components":[],"pages":[{"id":"pg","name":"p","frames":[{"id":"f","type":"bogus"}]}]}"#)
        .expect("tulis");
    assert!(run(&Args {
        action: Action::Validate { file },
    })
    .is_err());
}

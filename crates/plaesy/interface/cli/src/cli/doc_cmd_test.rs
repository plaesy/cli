//! Alur ujung-ke-ujung `plaesy doc`: buat DOCX, edit, simpan, buka lagi, periksa.

use plaesy_adapter_docx::{read, write};
use plaesy_domain_document::{Block, Cell, Document, Paragraph, ParagraphStyle, Run, Table};
use serde_json::json;

use super::{run, Action, Args};

fn sample() -> Document {
    Document {
        blocks: vec![
            Block::Paragraph(Paragraph {
                style: ParagraphStyle::Heading(1),
                runs: vec![Run::plain("Laporan")],
            }),
            Block::Paragraph(Paragraph {
                style: ParagraphStyle::List {
                    ordered: false,
                    level: 0,
                },
                runs: vec![Run::plain("satu")],
            }),
            Block::Table(Table {
                rows: vec![
                    vec![Cell::default(), Cell::default()],
                    vec![Cell::default(), Cell::default()],
                ],
            }),
        ],
    }
}

#[test]
fn open_edit_save_reopen_and_inspect() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("laporan.docx");
    std::fs::write(&file, write(&sample()).expect("tulis contoh")).expect("simpan contoh");

    let ops = dir.path().join("ops.json");
    std::fs::write(
        &ops,
        json!([
            { "op": "set_runs", "index": 0, "runs": [{ "text": "Laporan Akhir", "bold": true }] },
            { "op": "insert_block", "index": 2, "block": {
                "type": "paragraph", "style": "list:number:0",
                "runs": [{ "text": "dua" }] } },
            { "op": "set_cell", "index": 3, "row": 1, "col": 1, "runs": [{ "text": "sel" }] }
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

    // Buka lagi dari disk dan periksa isinya.
    let reopened = read(&std::fs::read(&file).expect("baca")).expect("impor ulang");
    assert_eq!(reopened.document.blocks.len(), 4);
    match &reopened.document.blocks[0] {
        Block::Paragraph(p) => {
            assert_eq!(
                p.runs,
                vec![Run {
                    text: "Laporan Akhir".into(),
                    bold: true,
                    ..Run::default()
                }]
            );
        }
        other => panic!("blok pertama harus paragraf: {other:?}"),
    }
    assert!(matches!(
        reopened.document.blocks[2],
        Block::Paragraph(Paragraph {
            style: ParagraphStyle::List {
                ordered: true,
                level: 0
            },
            ..
        })
    ));

    run(&Args {
        action: Action::Inspect { file: file.clone() },
    })
    .expect("inspect");
    assert!(!dir.path().join("laporan.docx.tmp").exists());
}

#[test]
fn failed_edit_leaves_saved_file_untouched() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("laporan.docx");
    let bytes = write(&sample()).expect("tulis contoh");
    std::fs::write(&file, &bytes).expect("simpan");

    let ops = dir.path().join("ops.json");
    std::fs::write(
        &ops,
        json!([
            { "op": "set_runs", "index": 0, "runs": [{ "text": "baru" }] },
            { "op": "set_style", "index": 2, "style": "normal" }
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
    .expect_err("perintah kedua harus gagal: blok 2 adalah tabel");
    assert!(error.to_string().contains("perintah ke-2"), "{error}");
    assert_eq!(std::fs::read(&file).expect("baca ulang"), bytes);
}

#[test]
fn convert_normalizes_and_keeps_the_model() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("a.docx");
    let output = dir.path().join("b.docx");
    std::fs::write(&input, write(&sample()).expect("tulis")).expect("simpan");
    run(&Args {
        action: Action::Convert {
            input: input.clone(),
            output: output.clone(),
        },
    })
    .expect("convert");
    let a = read(&std::fs::read(&input).expect("a")).expect("impor a");
    let b = read(&std::fs::read(&output).expect("b")).expect("impor b");
    assert_eq!(a.document, b.document);
}

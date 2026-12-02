use super::*;

fn doc() -> Document {
    Document {
        blocks: vec![
            Block::Paragraph(Paragraph {
                style: ParagraphStyle::Normal,
                runs: vec![Run::plain("satu")],
            }),
            Block::Table(Table {
                rows: vec![vec![Cell::default(), Cell::default()]],
            }),
        ],
    }
}

#[test]
fn insert_remove_and_undo_redo_restore_exactly() {
    let original = doc();
    let mut history = History::new(original.clone()).expect("valid");
    let block = Block::Paragraph(Paragraph {
        style: ParagraphStyle::Heading(2),
        runs: vec![Run {
            text: "baru".into(),
            bold: true,
            ..Run::default()
        }],
    });
    history
        .apply(&Op::InsertBlock {
            index: 0,
            block: block.clone(),
        })
        .expect("sisip");
    let edited = history.doc().clone();
    assert_eq!(edited.blocks.len(), 3);

    history.undo().expect("undo");
    assert_eq!(history.doc(), &original);
    history.redo().expect("redo");
    assert_eq!(history.doc(), &edited);

    history.apply(&Op::RemoveBlock { index: 0 }).expect("hapus");
    history.undo().expect("undo hapus");
    assert_eq!(history.doc(), &edited);
}

#[test]
fn set_runs_style_and_cell_are_undoable() {
    let original = doc();
    let mut history = History::new(original.clone()).expect("valid");
    history
        .apply(&Op::SetRuns {
            index: 0,
            runs: vec![Run::plain("dua")],
        })
        .expect("runs");
    history
        .apply(&Op::SetStyle {
            index: 0,
            style: ParagraphStyle::List {
                ordered: false,
                level: 1,
            },
        })
        .expect("gaya");
    history
        .apply(&Op::SetCell {
            index: 1,
            row: 0,
            col: 1,
            runs: vec![Run::plain("sel")],
        })
        .expect("sel");
    for _ in 0..3 {
        history.undo().expect("undo");
    }
    assert_eq!(history.doc(), &original);
}

#[test]
fn wrong_block_kinds_and_bounds_are_rejected_without_change() {
    let original = doc();
    let mut history = History::new(original.clone()).expect("valid");
    assert_eq!(
        history.apply(&Op::SetStyle {
            index: 1,
            style: ParagraphStyle::Normal
        }),
        Err(EditError::NotParagraph(1))
    );
    assert_eq!(
        history.apply(&Op::SetCell {
            index: 1,
            row: 0,
            col: 5,
            runs: vec![]
        }),
        Err(EditError::CellOutOfRange { row: 0, col: 5 })
    );
    assert!(matches!(
        history.apply(&Op::InsertBlock {
            index: 9,
            block: Block::Table(Table {
                rows: vec![vec![Cell::default()]]
            })
        }),
        Err(EditError::IndexOutOfRange { index: 9, .. })
    ));
    assert_eq!(history.doc(), &original);
    assert!(!history.can_undo());
}

#[test]
fn invalid_result_is_rejected() {
    let mut history = History::new(doc()).expect("valid");
    let error = history
        .apply(&Op::SetStyle {
            index: 0,
            style: ParagraphStyle::Heading(9),
        })
        .expect_err("heading 9 tidak valid");
    assert!(matches!(error, EditError::Invalid(_)));
}

#[test]
fn parse_ops_reads_json_forms() {
    let ops = parse_ops(&serde_json::json!([
        { "op": "insert_block", "index": 0, "block": { "type": "paragraph", "style": "heading:1", "runs": [{ "text": "Judul", "bold": true }] } },
        { "op": "set_style", "index": 1, "style": "list:number:2" },
        { "op": "set_cell", "index": 2, "row": 0, "col": 0, "runs": [{ "text": "x" }] },
        { "op": "remove_block", "index": 3 }
    ]))
    .expect("parse");
    assert_eq!(ops.len(), 4);
    assert!(matches!(
        parse_ops(&serde_json::json!([{ "op": "gambar" }])),
        Err(EditError::Unknown(_))
    ));
    assert!(matches!(parse_style("heading:0"), Err(EditError::BadOp(_))));
}

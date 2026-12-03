use super::*;

fn heading(level: u8, text: &str) -> Block {
    Block::Paragraph(Paragraph {
        style: ParagraphStyle::Heading(level),
        runs: vec![Run::plain(text)],
    })
}

#[test]
fn well_formed_document_passes() {
    let doc = Document {
        blocks: vec![
            heading(1, "Judul"),
            Block::Table(Table {
                rows: vec![vec![Cell::default(), Cell::default()]],
            }),
        ],
    };
    assert_eq!(validate(&doc), Vec::<String>::new());
}

#[test]
fn heading_level_and_list_level_are_bounded() {
    let doc = Document {
        blocks: vec![
            heading(7, "x"),
            Block::Paragraph(Paragraph {
                style: ParagraphStyle::List {
                    ordered: true,
                    level: 9,
                },
                runs: vec![],
            }),
        ],
    };
    let errors = validate(&doc);
    assert_eq!(errors.len(), 2, "{errors:?}");
}

#[test]
fn ragged_table_and_newline_in_run_are_rejected() {
    let doc = Document {
        blocks: vec![
            Block::Table(Table {
                rows: vec![
                    vec![Cell::default()],
                    vec![Cell::default(), Cell::default()],
                ],
            }),
            Block::Paragraph(Paragraph {
                style: ParagraphStyle::Normal,
                runs: vec![Run::plain("a\nb")],
            }),
        ],
    };
    let errors = validate(&doc);
    assert!(errors.iter().any(|e| e.contains("baris 1")), "{errors:?}");
    assert!(
        errors.iter().any(|e| e.contains("baris baru")),
        "{errors:?}"
    );
}

#[test]
fn tab_is_allowed_in_run_text() {
    let doc = Document {
        blocks: vec![Block::Paragraph(Paragraph {
            style: ParagraphStyle::Normal,
            runs: vec![Run::plain("a\tb")],
        })],
    };
    assert_eq!(validate(&doc), Vec::<String>::new());
}

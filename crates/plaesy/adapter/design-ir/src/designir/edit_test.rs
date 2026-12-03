use std::path::PathBuf;

use serde_json::{json, Value};

use super::{apply, parse_ops, EditError, History, Op};
use crate::designir::validate::validate;

fn fixture(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/design-ir-1")
        .join(name);
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("baca {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("json {}: {e}", path.display()))
}

/// Id frame pertama di halaman pertama dashboard-card.
fn dashboard_frame() -> String {
    fixture("dashboard-card.json")["pages"][0]["frames"][0]["id"]
        .as_str()
        .expect("id frame")
        .to_string()
}

fn rect(id: &str) -> Value {
    json!({
        "id": id,
        "type": "rect",
        "width": 8,
        "height": 8,
        "style": { "fill": "color.primary" }
    })
}

#[test]
fn add_then_undo_and_redo_restore_documents_exactly() {
    let original = fixture("dashboard-card.json");
    let frame = dashboard_frame();
    let mut history = History::new(original.clone()).expect("dokumen valid");

    history
        .apply(&Op::AddNode {
            parent: frame.clone(),
            index: 0,
            node: rect("nd_t_rect"),
        })
        .expect("tambah node");
    let edited = history.doc().clone();
    assert_ne!(edited, original);
    assert_eq!(validate(&edited), Vec::<String>::new());

    history.undo().expect("undo");
    assert_eq!(
        history.doc(),
        &original,
        "undo harus mengembalikan dokumen asal"
    );

    history.redo().expect("redo");
    assert_eq!(
        history.doc(),
        &edited,
        "redo harus mengembalikan hasil edit"
    );
}

#[test]
fn remove_then_undo_restores_node_and_position() {
    let original = fixture("dashboard-card.json");
    let frame = dashboard_frame();
    let children = original["pages"][0]["frames"][0]["children"]
        .as_array()
        .expect("children");
    assert!(children.len() >= 2, "fixture butuh dua anak untuk tes ini");
    let target = children[0]["id"].as_str().expect("id anak").to_string();

    let mut history = History::new(original.clone()).expect("valid");
    history
        .apply(&Op::RemoveNode { id: target.clone() })
        .expect("hapus");
    assert_eq!(validate(history.doc()), Vec::<String>::new());
    history.undo().expect("undo");
    assert_eq!(history.doc(), &original);
    let _ = frame;
}

#[test]
fn move_node_changes_order_and_undo_restores_it() {
    let original = fixture("dashboard-card.json");
    let frame = dashboard_frame();
    let children = original["pages"][0]["frames"][0]["children"]
        .as_array()
        .expect("children");
    let first = children[0]["id"].as_str().expect("id").to_string();

    let mut history = History::new(original.clone()).expect("valid");
    history
        .apply(&Op::MoveNode {
            id: first.clone(),
            parent: frame.clone(),
            index: children.len() - 1,
        })
        .expect("pindah");
    let moved = history.doc()["pages"][0]["frames"][0]["children"]
        .as_array()
        .expect("children")
        .last()
        .and_then(|n| n["id"].as_str())
        .expect("id terakhir");
    assert_eq!(moved, first);

    history.undo().expect("undo");
    assert_eq!(history.doc(), &original);
}

#[test]
fn set_field_changes_value_and_undo_restores_previous_one() {
    let original = fixture("dashboard-card.json");
    let frame = dashboard_frame();
    let mut history = History::new(original.clone()).expect("valid");
    history
        .apply(&Op::SetField {
            id: frame.clone(),
            path: "style.fill".into(),
            value: json!("color.primary"),
        })
        .expect("set fill");
    assert_eq!(
        history.doc()["pages"][0]["frames"][0]["style"]["fill"],
        json!("color.primary")
    );
    history.undo().expect("undo");
    assert_eq!(history.doc(), &original);
}

#[test]
fn invalid_result_is_rejected_and_document_is_unchanged() {
    let original = fixture("dashboard-card.json");
    let frame = dashboard_frame();
    let mut doc = original.clone();
    let bad = Op::AddNode {
        parent: frame,
        index: 0,
        node: json!({ "id": "nd_bad", "type": "bogus" }),
    };
    let error = apply(&mut doc, &bad).expect_err("harus ditolak");
    assert!(matches!(error, EditError::Invalid(_)), "dapat {error:?}");
    assert_eq!(doc, original);
}

#[test]
fn structural_fields_cannot_be_set() {
    let mut doc = fixture("dashboard-card.json");
    let frame = dashboard_frame();
    let error = apply(
        &mut doc,
        &Op::SetField {
            id: frame,
            path: "type".into(),
            value: json!("rect"),
        },
    )
    .expect_err("type tidak boleh diubah");
    assert_eq!(error, EditError::Forbidden("type".into()));
}

#[test]
fn moving_a_frame_into_its_own_child_is_rejected() {
    let mut doc = fixture("dashboard-card.json");
    let frame = dashboard_frame();
    apply(
        &mut doc,
        &Op::AddNode {
            parent: frame.clone(),
            index: 0,
            node: json!({ "id": "nd_t_child", "type": "frame", "children": [] }),
        },
    )
    .expect("tambah frame anak");
    let error = apply(
        &mut doc,
        &Op::MoveNode {
            id: frame,
            parent: "nd_t_child".into(),
            index: 0,
        },
    )
    .expect_err("siklus harus ditolak");
    assert!(matches!(error, EditError::BadParent(_)), "dapat {error:?}");
}

#[test]
fn index_out_of_range_and_unknown_nodes_are_reported() {
    let mut doc = fixture("dashboard-card.json");
    let frame = dashboard_frame();
    let error = apply(
        &mut doc,
        &Op::AddNode {
            parent: frame,
            index: 99,
            node: rect("nd_t_far"),
        },
    )
    .expect_err("indeks jauh");
    assert!(matches!(
        error,
        EditError::IndexOutOfRange { index: 99, .. }
    ));

    let error = apply(
        &mut doc,
        &Op::RemoveNode {
            id: "nd_tidak_ada".into(),
        },
    )
    .expect_err("tidak ada");
    assert_eq!(error, EditError::NotFound("nd_tidak_ada".into()));
}

#[test]
fn undo_and_redo_report_empty_history() {
    let mut history = History::new(fixture("dashboard-card.json")).expect("valid");
    assert_eq!(history.undo(), Err(EditError::NothingToUndo));
    assert_eq!(history.redo(), Err(EditError::NothingToRedo));
    assert!(!history.can_undo());
    assert!(!history.can_redo());
}

#[test]
fn new_edit_after_undo_clears_redo() {
    let frame = dashboard_frame();
    let mut history = History::new(fixture("dashboard-card.json")).expect("valid");
    history
        .apply(&Op::SetField {
            id: frame.clone(),
            path: "style.fill".into(),
            value: json!("color.primary"),
        })
        .expect("set");
    history.undo().expect("undo");
    assert!(history.can_redo());
    history
        .apply(&Op::SetField {
            id: frame,
            path: "style.fill".into(),
            value: json!("color.warning"),
        })
        .expect("set baru");
    assert!(!history.can_redo());
}

#[test]
fn parse_ops_reads_each_operation_kind() {
    let ops = parse_ops(&json!([
        { "op": "add_node", "parent": "pg_dashboard", "index": 0, "node": { "id": "nd_x", "type": "frame", "children": [] } },
        { "op": "remove_node", "id": "nd_x" },
        { "op": "move_node", "id": "nd_x", "parent": "pg_dashboard", "index": 1 },
        { "op": "set", "id": "nd_x", "path": "width", "value": 120 }
    ]))
    .expect("parse");
    assert_eq!(ops.len(), 4);
    assert!(matches!(ops[3], Op::SetField { .. }));

    assert_eq!(
        parse_ops(&json!([{ "op": "rename" }])),
        Err(EditError::Unknown("rename".into()))
    );
    assert!(matches!(
        parse_ops(&json!([{ "op": "add_node", "parent": "p" }])),
        Err(EditError::BadOp(_))
    ));
}

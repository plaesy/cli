//! Tests for the design-code IR round trip (ADR 0010): import and export, limits, the
//! Dioxus managed block with its source map, losses, guarded merge, and the synthetic
//! fidelity corpus. Test names contain `design_code_ir`, so `cargo test design_code_ir`
//! selects them. They do not need the `designir-dioxus` feature.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::convert::{self, MAX_BYTES, MAX_DEPTH};
use super::dioxus_managed::{self, MergeError};
use super::{roundtrip, str_of, DesignError};

/// Structural fidelity threshold on the corpus. ADR 0010 sets 100% as a delegated value;
/// the owner has not approved it separately. A run below it fails.
const THRESHOLD: f64 = 1.0;

fn fixture(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("design")
        .join(relative)
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("baca {}: {e}", path.display()))
}

fn json_files(relative: &str) -> Vec<PathBuf> {
    let dir = fixture(relative);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("buka {}: {e}", dir.display()))
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
}

fn order_desk() -> Value {
    convert::import(&read(&fixture("examples/design-ir-1/order-desk-ui.json")))
        .expect("order-desk valid")
        .doc
}

/// Every node of the document, in document order (components first, then pages).
fn all_nodes(doc: &Value) -> Vec<Value> {
    fn walk(node: &Value, out: &mut Vec<Value>) {
        out.push(node.clone());
        if let Some(children) = node.get("children").and_then(Value::as_array) {
            for child in children {
                walk(child, out);
            }
        }
    }
    let mut out = Vec::new();
    for component in doc
        .get("components")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(root) = component.get("root") {
            walk(root, &mut out);
        }
    }
    for page in doc
        .get("pages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        for frame in page
            .get("frames")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            walk(frame, &mut out);
        }
    }
    out
}

/// Constructs that must appear as losses for this node.
fn expected_constructs(node: &Value) -> Vec<String> {
    let mut out = Vec::new();
    match node.get("type").and_then(Value::as_str) {
        Some("opaque") => out.push("opaque".to_string()),
        Some("vector") => out.push("vector".to_string()),
        _ => {}
    }
    if node.get("layout").is_some() {
        out.push("layout".to_string());
    }
    if ["x", "y", "width", "height"]
        .iter()
        .any(|key| node.get(*key).is_some())
    {
        out.push("position".to_string());
    }
    if let Some(style) = node.get("style").and_then(Value::as_object) {
        for key in style.keys() {
            if !["fill", "text_color", "radius"].contains(&key.as_str()) {
                out.push(format!("style.{key}"));
            }
        }
    }
    out
}

fn set_first_text(doc: &mut Value, text: &str) -> bool {
    fn walk(node: &mut Value, text: &str) -> bool {
        if node.get("type").and_then(Value::as_str) == Some("text") {
            node["text"] = json!(text);
            return true;
        }
        if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            for child in children {
                if walk(child, text) {
                    return true;
                }
            }
        }
        false
    }
    let Some(pages) = doc.get_mut("pages").and_then(Value::as_array_mut) else {
        return false;
    };
    for page in pages {
        let Some(frames) = page.get_mut("frames").and_then(Value::as_array_mut) else {
            continue;
        };
        for frame in frames {
            if walk(frame, text) {
                return true;
            }
        }
    }
    false
}

// --- import and export --------------------------------------------------------------

#[test]
fn design_code_ir_import_rejects_text_that_is_not_json() {
    assert!(matches!(
        convert::import("{ tidak json"),
        Err(DesignError::Malformed(_))
    ));
    assert!(matches!(
        convert::import(""),
        Err(DesignError::Malformed(_))
    ));
}

#[test]
fn design_code_ir_import_accepts_exactly_the_size_limit_and_rejects_one_more_byte() {
    let mut doc = order_desk();
    doc["name"] = json!("x");
    let base = serde_json::to_string(&doc).unwrap().len();
    // Pad the root `name` so the text is exactly MAX_BYTES long.
    doc["name"] = json!("x".repeat(MAX_BYTES - base + 1));
    let text = serde_json::to_string(&doc).unwrap();
    assert_eq!(text.len(), MAX_BYTES);
    assert!(convert::import(&text).is_ok());

    let over = format!("{text} ");
    assert_eq!(
        convert::import(&over).unwrap_err(),
        DesignError::TooLarge { limit: MAX_BYTES }
    );
}

#[test]
fn design_code_ir_import_depth_limit_is_inclusive() {
    fn nested(levels: usize) -> Value {
        let mut value = json!(1);
        for _ in 0..levels {
            value = json!({ "n": value });
        }
        value
    }
    let mut doc = order_desk();
    assert!(
        convert::depth(&doc) < MAX_DEPTH - 2,
        "fixture terlalu dalam"
    );

    // The root object adds one level, so `levels = MAX_DEPTH - 1` reaches exactly MAX_DEPTH.
    doc["extensions"] = nested(MAX_DEPTH - 1);
    assert_eq!(convert::depth(&doc), MAX_DEPTH);
    assert!(convert::import(&serde_json::to_string(&doc).unwrap()).is_ok());

    doc["extensions"] = nested(MAX_DEPTH);
    assert_eq!(convert::depth(&doc), MAX_DEPTH + 1);
    assert_eq!(
        convert::import(&serde_json::to_string(&doc).unwrap()).unwrap_err(),
        DesignError::TooDeep { limit: MAX_DEPTH }
    );
}

#[test]
fn design_code_ir_import_reports_every_negative_semantic_fixture_as_invalid() {
    let files = json_files("examples-negative-semantic/design-ir-1");
    assert_eq!(files.len(), 3);
    for file in files {
        let result = convert::import(&read(&file));
        assert!(
            matches!(result, Err(DesignError::Invalid(ref errors)) if !errors.is_empty()),
            "{} harus ditolak: {result:?}",
            file.display()
        );
    }
}

#[test]
fn design_code_ir_export_is_canonical_and_reimports_to_the_same_document() {
    let doc = order_desk();
    let text = convert::export(&doc).expect("export");
    assert!(text.ends_with("}\n"));

    let keys: Vec<String> = serde_json::from_str::<Value>(&text)
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted, "kunci teratas harus terurut");

    let reimported = convert::import(&text).expect("import ulang").doc;
    assert_eq!(reimported, doc);
    assert_eq!(convert::export(&reimported).unwrap(), text);
}

// --- managed Dioxus block ---------------------------------------------------------------

#[test]
fn design_code_ir_managed_block_round_trips_order_desk_exactly() {
    let doc = order_desk();
    let check = dioxus_managed::check(&doc).expect("check");
    assert!(check.mismatches.is_empty(), "{:?}", check.mismatches);
    assert_eq!(check.design_id, str_of(&doc, "id").unwrap());
    assert!(check.nodes > 0);
}

#[test]
fn design_code_ir_source_map_points_at_each_element_span() {
    let doc = order_desk();
    let block = dioxus_managed::render_block(&doc).unwrap();
    let lines: Vec<&str> = block.lines().collect();
    let managed = dioxus_managed::parse_managed(&block).unwrap();
    assert_eq!(managed.source_map.len(), managed.nodes.len());
    for node in &managed.nodes {
        let open = lines[node.start - 1].trim();
        assert!(matches!(open, "div {" | "span {" | "img {"), "{open}");
        let close = lines[node.end - 1];
        assert_eq!(close.trim(), "}");
        assert_eq!(
            close.len() - close.trim_start().len(),
            lines[node.start - 1].len() - lines[node.start - 1].trim_start().len()
        );
        let id_line = format!("\"data-plaesy-id\": {:?},", node.id);
        assert!(
            lines[node.start..node.end]
                .iter()
                .any(|l| l.trim() == id_line),
            "{} tidak punya baris ID di dalam spannya",
            node.id
        );
    }
}

#[test]
fn design_code_ir_parse_of_damaged_block_is_a_typed_error() {
    let block = dioxus_managed::render_block(&order_desk()).unwrap();
    let no_end = block.replace(dioxus_managed::END_MARK, "");
    let no_map = block.replace("pub const SOURCE_MAP", "pub const SRC");
    let unclosed = block.replacen("        }\n", "", 1);
    let bad_entry = block.replacen("    (\"", "    garbage(\"", 1);
    for damaged in [no_end, no_map, unclosed, bad_entry, String::new()] {
        assert!(
            dioxus_managed::parse_managed(&damaged).is_err(),
            "harus gagal: {damaged:.60}"
        );
    }
}

#[test]
fn design_code_ir_end_to_end_design_to_code_to_ir_and_back() {
    let doc = order_desk();
    let block = dioxus_managed::render_block(&doc).unwrap();
    let read_back = dioxus_managed::parse_managed(&block).unwrap();
    let ids: Vec<&str> = read_back.nodes.iter().map(|n| n.id.as_str()).collect();
    let expected: Vec<String> = super::codegen::node_rows(&doc)
        .into_iter()
        .map(|row| row.id)
        .collect();
    assert_eq!(ids, expected);

    // Export sorts keys, so variant attributes may change order. The canonical form must be a
    // fixed point: exporting and importing it again gives the same text and the same code.
    let text = convert::export(&doc).unwrap();
    let canonical = convert::import(&text).unwrap().doc;
    let canonical_block = dioxus_managed::render_block(&canonical).unwrap();
    let text_again = convert::export(&canonical).unwrap();
    assert_eq!(text_again, text);
    let twice = convert::import(&text_again).unwrap().doc;
    assert_eq!(
        dioxus_managed::render_block(&twice).unwrap(),
        canonical_block
    );
    assert_eq!(
        dioxus_managed::parse_managed(&canonical_block)
            .unwrap()
            .nodes,
        read_back.nodes
    );
}

// --- losses --------------------------------------------------------------------------

#[test]
fn design_code_ir_unsupported_constructs_are_reported_as_losses() {
    let mut doc = order_desk();
    let frame = &mut doc["pages"][0]["frames"][0];
    frame["layout"] = json!({ "mode": "auto", "direction": "column" });
    frame["style"]["opacity"] = json!(0.5);
    let children = frame["children"].as_array_mut().unwrap();
    children.push(
        json!({ "id": "nd_clip", "type": "opaque", "construct": "clip-path", "source": "fig:1:2" }),
    );
    children.push(json!({ "id": "nd_path", "type": "vector" }));
    let doc = convert::export(&doc)
        .and_then(|text| convert::import(&text).map(|i| i.doc))
        .expect("dokumen dengan konstruksi tak didukung tetap valid");

    let losses = dioxus_managed::losses(&doc);
    let has = |node: &str, construct: &str| {
        losses
            .iter()
            .any(|l| l.node == node && l.construct == construct && !l.detail.is_empty())
    };
    let frame_id = str_of(&doc["pages"][0]["frames"][0], "id")
        .unwrap()
        .to_string();
    assert!(has("nd_clip", "opaque"));
    assert!(has("nd_path", "vector"));
    assert!(has(&frame_id, "layout"));
    assert!(has(&frame_id, "style.opacity"));

    // The opaque node is still in the output, so IDs are preserved.
    let check = dioxus_managed::check(&doc).unwrap();
    assert!(check.mismatches.is_empty(), "{:?}", check.mismatches);
    assert!(check.losses.len() >= 4);
}

#[test]
fn design_code_ir_no_unsupported_construct_is_dropped_silently_in_corpus() {
    for file in json_files("corpus/design-ir-1") {
        let doc = convert::import(&read(&file)).expect("corpus valid").doc;
        let losses = dioxus_managed::losses(&doc);
        for node in all_nodes(&doc) {
            let id = str_of(&node, "id").unwrap_or("?");
            for construct in expected_constructs(&node) {
                assert!(
                    losses
                        .iter()
                        .any(|l| l.node == id && l.construct == construct),
                    "{}: {id} tanpa loss '{construct}'",
                    file.display()
                );
            }
        }
    }
}

// --- guarded merge -------------------------------------------------------------------

#[test]
fn design_code_ir_merge_refuses_an_edited_block_and_names_the_lines() {
    let doc = order_desk();
    let block = dioxus_managed::render_block(&doc).unwrap();
    let edited = block.replacen(
        "\"data-plaesy-id\": \"nd_button_root\"",
        "\"data-plaesy-id\": \"nd_hacked\"",
        1,
    );
    assert_ne!(edited, block);
    let file = format!("// catatan pengguna\n{edited}");
    let result = dioxus_managed::merge(&file, &block, &doc);
    match result {
        Err(MergeError::ManagedEdited { changed_lines }) => {
            assert!(!changed_lines.is_empty());
        }
        other => panic!("harus ditolak: {other:?}"),
    }
}

#[test]
fn design_code_ir_merge_keeps_text_outside_the_block_and_rewrites_the_block() {
    let doc = order_desk();
    let block = dioxus_managed::render_block(&doc).unwrap();
    let prefix = "// catatan pengguna di atas\n";
    let suffix = "\nfn tambahan() -> u32 {\n    1\n}\n";
    let file = format!("{prefix}{block}{suffix}");

    let mut changed = doc.clone();
    assert!(set_first_text(&mut changed, "Halo baru"));
    let merged = dioxus_managed::merge(&file, &block, &changed).expect("merge");

    assert!(merged.starts_with(prefix));
    assert!(merged.ends_with(suffix));
    assert!(merged.contains("\"Halo baru\""));
    let read_back = dioxus_managed::parse_managed(&merged).unwrap();
    assert_eq!(
        read_back.nodes.len(),
        dioxus_managed::parse_managed(&block).unwrap().nodes.len()
    );
}

#[test]
fn design_code_ir_merge_without_a_block_is_a_typed_error() {
    let doc = order_desk();
    let block = dioxus_managed::render_block(&doc).unwrap();
    assert_eq!(
        dioxus_managed::merge("fn main() {}\n", &block, &doc),
        Err(MergeError::NoManagedBlock)
    );
}

// --- fidelity corpus -----------------------------------------------------------------

struct Corpus {
    text: String,
    fixtures: usize,
    total: usize,
    matched: usize,
    losses: BTreeMap<String, usize>,
}

/// Measures the round trip of every corpus fixture through both targets:
/// the constant module (`codegen`) and the managed Dioxus block.
///
/// Items per fixture: for the block, one node row and one source-map entry per node; for
/// the constant module, one node row and one token row each. A mismatch counts against the
/// item it names. The aggregate is matched items over all items.
fn corpus() -> Corpus {
    let mut out = Corpus {
        text: String::new(),
        fixtures: 0,
        total: 0,
        matched: 0,
        losses: BTreeMap::new(),
    };
    for file in json_files("corpus/design-ir-1") {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let doc = convert::import(&read(&file))
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .doc;
        let block = dioxus_managed::check(&doc).expect("managed check");
        let constants = roundtrip::check(&doc).expect("constant-module check");

        let items = 2 * block.nodes + constants.nodes + constants.tokens;
        let mismatches = block.mismatches.len() + constants.mismatches.len();
        out.total += items;
        out.matched += items.saturating_sub(mismatches);
        for loss in &block.losses {
            *out.losses.entry(loss.construct.clone()).or_default() += 1;
        }
        let _ = writeln!(
            out.text,
            "{name}: nodes={} tokens={} items={items} mismatches={mismatches} losses={}",
            block.nodes,
            constants.tokens,
            block.losses.len()
        );
        out.fixtures += 1;
    }
    out
}

#[test]
fn design_code_ir_corpus_meets_threshold_and_is_deterministic() {
    let first = corpus();
    let second = corpus();
    assert_eq!(first.text, second.text, "hasil korpus harus deterministik");
    assert_eq!(first.fixtures, 20);

    let rate = first.matched as f64 / first.total as f64;
    println!(
        "design_code_ir corpus ({} fixtures)\n{}aggregate: {}/{} = {:.4}\nlosses by construct: {:?}",
        first.fixtures, first.text, first.matched, first.total, rate, first.losses
    );
    assert!(
        rate >= THRESHOLD,
        "fidelity {rate:.4} di bawah ambang {THRESHOLD}\n{}",
        first.text
    );
}

#[test]
fn design_code_ir_corpus_each_fixture_has_no_identity_or_span_mismatch() {
    for file in json_files("corpus/design-ir-1") {
        let doc = convert::import(&read(&file)).unwrap().doc;
        let check = dioxus_managed::check(&doc).unwrap();
        assert!(
            check.mismatches.is_empty(),
            "{}: {:?}",
            file.display(),
            check.mismatches
        );
    }
}

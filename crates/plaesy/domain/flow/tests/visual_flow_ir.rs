//! Uji IR visual flow (ADR 0002): setiap kind punya fixture valid, dokumen lolos round-trip tanpa
//! kehilangan field, dan masukan rusak menghasilkan galat bertipe tanpa panic.
//! Fixture ada di `tests/fixtures/flows/` di root repo.

use std::fs;
use std::path::PathBuf;

use plaesy_domain_flow::{ir, validate};
use serde_json::{json, Value};

/// Kind module katalog iris pertama (ADR 0002). Nama berkas fixture memakai `-`.
const ADR_KINDS: [&str; 8] = [
    "action",
    "subflow",
    "pass",
    "branch_one",
    "branch_all",
    "for_each",
    "while",
    "approval",
];

fn fixtures_dir() -> PathBuf {
    // crates/plaesy/domain/flow -> root repo
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../tests/fixtures/flows")
}

fn read_fixture(rel: &str) -> String {
    let path = fixtures_dir().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("gagal membaca {}: {e}", path.display()))
}

fn load(rel: &str) -> Value {
    serde_json::from_str(&read_fixture(rel)).unwrap_or_else(|e| panic!("JSON rusak {rel}: {e}"))
}

fn kind_fixture(kind: &str) -> String {
    format!("kind-{}.json", kind.replace('_', "-"))
}

/// Fixture yang harus lolos validasi: satu per kind ADR, plus contoh resmi.
fn valid_fixtures() -> Vec<String> {
    let mut names: Vec<String> = ADR_KINDS.iter().map(|k| kind_fixture(k)).collect();
    names.push("official/kirim-faktur.json".to_owned());
    names.push("official/retry-parallel-branches.json".to_owned());
    names
}

#[test]
fn visual_flow_ir_every_adr_kind_has_a_passing_fixture() {
    for kind in ADR_KINDS {
        let doc = load(&kind_fixture(kind));
        assert!(ir::is_flow(&doc), "kind {kind}: bukan flow-ir/1");
        let errors = validate(&doc);
        assert!(errors.is_empty(), "kind {kind}: {errors:?}");
        let has_kind = doc["modules"]
            .as_array()
            .is_some_and(|modules| modules.iter().any(|m| m["kind"] == kind));
        assert!(has_kind, "kind {kind}: tidak ada modul dengan kind itu");
    }
}

#[test]
fn visual_flow_ir_official_examples_pass() {
    for name in [
        "official/kirim-faktur.json",
        "official/retry-parallel-branches.json",
    ] {
        let errors = validate(&load(name));
        assert!(errors.is_empty(), "{name} gagal: {errors:?}");
    }
}

#[test]
fn visual_flow_ir_round_trip_keeps_every_field() {
    for name in valid_fixtures() {
        let doc = load(&name);
        let compact: Value = serde_json::from_str(&doc.to_string())
            .unwrap_or_else(|e| panic!("{name}: round-trip compact gagal: {e}"));
        let pretty: Value = serde_json::from_str(&serde_json::to_string_pretty(&doc).unwrap())
            .unwrap_or_else(|e| panic!("{name}: round-trip pretty gagal: {e}"));
        assert_eq!(compact, doc, "{name}: field hilang saat round-trip");
        assert_eq!(pretty, doc, "{name}: field hilang saat round-trip");
    }
}

#[test]
fn visual_flow_ir_semantic_negative_fixtures_report_errors() {
    for name in [
        "malformed/semantic-missing-on-error-target.json",
        "malformed/semantic-undeclared-flow-input.json",
    ] {
        assert!(!validate(&load(name)).is_empty(), "{name} seharusnya gagal");
    }
}

#[test]
fn visual_flow_ir_structure_negative_fixtures_report_typed_errors() {
    for name in [
        "malformed/schema-unknown-module-kind.json",
        "malformed/schema-integer-port-type.json",
        "malformed/structure-branch-one-without-default.json",
        "malformed/structure-while-without-limits.json",
    ] {
        let errors = validate(&load(name));
        assert!(!errors.is_empty(), "{name} seharusnya gagal");
    }
}

#[test]
fn visual_flow_ir_truncated_input_is_a_parse_error_not_a_panic() {
    let text = read_fixture("malformed/syntax-truncated.json");
    assert!(serde_json::from_str::<Value>(&text).is_err());
}

#[test]
fn visual_flow_ir_non_document_values_are_refused_without_panic() {
    for doc in [
        Value::Null,
        json!(42),
        json!([]),
        json!({}),
        json!({ "ir": "flow-ir/1" }),
        json!({ "ir": "flow-ir/1", "modules": [null, 3, "x"] }),
        json!({ "ir": "flow-ir/1", "modules": [{ "id": "m1", "kind": "while" }] }),
    ] {
        assert!(
            !validate(&doc).is_empty(),
            "dokumen {doc} seharusnya ditolak"
        );
    }
}

#[test]
fn visual_flow_ir_loop_limits_above_adr_caps_are_rejected() {
    let mut doc = load("kind-while.json");
    doc["modules"][0]["max_iterations"] = json!(1001);
    assert!(
        !validate(&doc).is_empty(),
        "max_iterations 1001 harus ditolak"
    );
    let mut doc = load("kind-for-each.json");
    doc["modules"][1]["parallelism"] = json!(51);
    assert!(!validate(&doc).is_empty(), "parallelism 51 harus ditolak");
}

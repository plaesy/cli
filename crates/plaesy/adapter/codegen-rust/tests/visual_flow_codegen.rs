//! Uji codegen visual flow (ADR 0002). Kode Rust hasil codegen harus cocok dengan golden di
//! `tests/fixtures/flows/expected/`, lolos `rustc`, dan setiap modul tercatat di laporan
//! (mapped atau lost). Input rusak mengembalikan galat, tanpa panic.
//!
//! Untuk memperbarui golden setelah perubahan codegen yang disengaja:
//! `PLAESY_UPDATE_GOLDEN=1 cargo test -p plaesy-adapter-codegen-rust --locked visual_flow_codegen_golden`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use plaesy_adapter_codegen_rust::generate;
use serde_json::Value;

/// Kind yang dipetakan codegen Rust saat ini (lihat doc `lib.rs`). Sisanya harus berupa kehilangan.
const SUPPORTED_KINDS: [&str; 4] = ["action", "pass", "branch_one", "for_each"];
const UNSUPPORTED_KINDS: [&str; 4] = ["subflow", "branch_all", "while", "approval"];

/// Fixture yang punya golden: satu per kind yang didukung, plus contoh resmi.
const GOLDEN_FIXTURES: [&str; 5] = [
    "kind-action",
    "kind-pass",
    "kind-branch-one",
    "kind-for-each",
    "official/kirim-faktur",
];

fn fixtures_dir() -> PathBuf {
    // crates/plaesy/adapter/codegen-rust -> root repo
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../tests/fixtures/flows")
}

fn load(rel: &str) -> Value {
    let path = fixtures_dir().join(format!("{rel}.json"));
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("gagal membaca {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("JSON rusak {}: {e}", path.display()))
}

fn module_count(doc: &Value) -> usize {
    doc["modules"].as_array().map_or(0, Vec::len)
}

/// Mengompilasi kode yang dihasilkan sebagai crate pustaka (hanya metadata) lewat `rustc`, dengan
/// `serde_json` dari target yang sama. Kode yang dihasilkan memakai `serde_json`, jadi itu wajib.
fn assert_compiles(name: &str, source: &str) {
    let exe = env::current_exe().expect("lokasi binary tes");
    let deps = exe.parent().expect("direktori deps").to_path_buf();
    let rlib = fs::read_dir(&deps)
        .expect("baca direktori deps")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|p| {
            let file = p.file_name().and_then(|f| f.to_str()).unwrap_or("");
            file.starts_with("libserde_json-") && file.ends_with(".rlib")
        })
        .unwrap_or_else(|| panic!("libserde_json rlib tidak ada di {}", deps.display()));

    let work = env::temp_dir().join("plaesy-visual-flow-codegen");
    fs::create_dir_all(&work).expect("buat direktori kerja");
    let crate_name = name.replace('-', "_");
    let src: PathBuf = work.join(format!("{crate_name}.rs"));
    fs::write(&src, source).expect("tulis kode hasil codegen");

    let rustc = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = Command::new(rustc)
        .arg("--edition=2021")
        .arg("--crate-type=lib")
        .arg("--emit=metadata")
        .arg("--crate-name")
        .arg(&crate_name)
        .arg("--extern")
        .arg(format!("serde_json={}", rlib.display()))
        .arg("-L")
        .arg(format!("dependency={}", deps.display()))
        .arg("--out-dir")
        .arg(&work)
        .arg(&src)
        .output()
        .expect("jalankan rustc");
    assert!(
        output.status.success(),
        "kode hasil codegen {name} tidak compile:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn golden_path(name: &str) -> PathBuf {
    fixtures_dir()
        .join("expected")
        .join(format!("{}.rs", name.replace('/', "-")))
}

#[test]
fn visual_flow_codegen_golden_outputs_match() {
    let update = env::var_os("PLAESY_UPDATE_GOLDEN").is_some();
    for name in GOLDEN_FIXTURES {
        let generated = generate(&load(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let path = golden_path(name);
        if update {
            fs::create_dir_all(path.parent().expect("direktori expected")).expect("buat folder");
            fs::write(&path, &generated.source).expect("tulis golden");
            continue;
        }
        let expected = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("golden {} hilang: {e}", Path::new(&path).display()));
        assert_eq!(
            generated.source, expected,
            "{name}: kode berbeda dari golden"
        );
    }
}

#[test]
fn visual_flow_codegen_generated_rust_compiles_for_every_golden_fixture() {
    for name in GOLDEN_FIXTURES {
        let generated = generate(&load(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_compiles(&name.replace('/', "-"), &generated.source);
    }
}

#[test]
fn visual_flow_codegen_every_module_is_mapped_or_lost() {
    let mut fixtures: Vec<String> = SUPPORTED_KINDS
        .iter()
        .chain(UNSUPPORTED_KINDS.iter())
        .map(|k| format!("kind-{}", k.replace('_', "-")))
        .collect();
    fixtures.push("official/kirim-faktur".to_owned());
    fixtures.push("official/retry-parallel-branches".to_owned());
    for name in fixtures {
        let doc = load(&name);
        let generated = generate(&doc).unwrap_or_else(|e| panic!("{name}: {e}"));
        let reported = generated.report.mapped.len() + generated.report.lost.len();
        assert!(
            reported >= module_count(&doc),
            "{name}: {} modul, hanya {reported} tercatat",
            module_count(&doc)
        );
    }
}

#[test]
fn visual_flow_codegen_unsupported_kinds_are_explicit_losses() {
    for kind in UNSUPPORTED_KINDS {
        let name = format!("kind-{}", kind.replace('_', "-"));
        let generated = generate(&load(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            generated.report.lost.iter().any(|l| l.kind == kind),
            "kind {kind} harus tercatat sebagai kehilangan"
        );
        assert!(
            generated.source.contains("FlowError"),
            "kind {kind}: stub harus mengembalikan FlowError, bukan dilewati"
        );
    }
}

#[test]
fn visual_flow_codegen_supported_kinds_are_mapped() {
    for kind in SUPPORTED_KINDS {
        let name = format!("kind-{}", kind.replace('_', "-"));
        let generated = generate(&load(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            generated.report.mapped.iter().any(|m| m.kind == kind),
            "kind {kind} harus dipetakan ke Rust"
        );
    }
}

#[test]
fn visual_flow_codegen_malformed_input_is_refused_without_panic() {
    let dir = fixtures_dir().join("malformed");
    let mut checked = 0;
    for entry in fs::read_dir(&dir).expect("baca folder malformed") {
        let path = entry.expect("entri folder").path();
        let text = fs::read_to_string(&path).expect("baca fixture rusak");
        match serde_json::from_str::<Value>(&text) {
            Ok(doc) => {
                assert!(
                    generate(&doc).is_err(),
                    "{} seharusnya ditolak codegen",
                    path.display()
                );
            }
            Err(_) => assert!(path.ends_with("syntax-truncated.json")),
        }
        checked += 1;
    }
    assert!(
        checked >= 6,
        "fixture malformed kurang dari yang diharapkan"
    );
}

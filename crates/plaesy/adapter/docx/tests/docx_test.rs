//! Tes integrasi impor/ekspor DOCX: corpus v1, round trip, determinisme, dan batas input.

use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use plaesy_adapter_docx::{read, read_with, write, DocxError, Limits};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/v1")
}

/// Membungkus isi folder (kecuali `expected.json` dan README) menjadi paket ZIP.
fn pack(dir: &Path) -> Vec<u8> {
    let mut files = Vec::new();
    collect(dir, dir, &mut files);
    files.sort();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, path) in files {
        zip.start_file(name, SimpleFileOptions::default())
            .expect("start");
        zip.write_all(&std::fs::read(path).expect("baca"))
            .expect("tulis");
    }
    zip.finish().expect("finish").into_inner()
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    for entry in std::fs::read_dir(dir).expect("baca folder") {
        let path = entry.expect("entri").path();
        if path.is_dir() {
            collect(root, &path, out);
        } else {
            let name = path
                .strip_prefix(root)
                .expect("prefix")
                .to_string_lossy()
                .replace('\\', "/");
            if name != "expected.json" && name != "README.md" {
                out.push((name, path));
            }
        }
    }
}

/// Paket minimal dengan `document.xml` berisi `body`.
fn package_with_body(body: &str) -> Vec<u8> {
    let document = format!(
        "<?xml version=\"1.0\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}</w:body></w:document>"
    );
    zip_parts(&[("word/document.xml", document.into_bytes())])
}

fn zip_parts(parts: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        zip.start_file(*name, SimpleFileOptions::default())
            .expect("start");
        zip.write_all(bytes).expect("tulis");
    }
    zip.finish().expect("finish").into_inner()
}

fn expected(dir: &Path) -> (usize, BTreeMap<String, u32>) {
    let text = std::fs::read_to_string(dir.join("expected.json")).expect("expected");
    let value: serde_json::Value = serde_json::from_str(&text).expect("json");
    let blocks = value["blocks"].as_u64().expect("blocks") as usize;
    let losses = value["losses"]
        .as_object()
        .expect("losses")
        .iter()
        .map(|(key, count)| (key.clone(), count.as_u64().expect("angka") as u32))
        .collect();
    (blocks, losses)
}

#[test]
fn corpus_v1_matches_expected_blocks_and_losses() {
    let mut cases = 0;
    for entry in std::fs::read_dir(corpus_dir()).expect("corpus") {
        let dir = entry.expect("entri").path();
        if !dir.is_dir() {
            continue;
        }
        cases += 1;
        let imported = read(&pack(&dir)).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        let (blocks, losses) = expected(&dir);
        assert_eq!(imported.document.blocks.len(), blocks, "{}", dir.display());
        assert_eq!(imported.losses, losses, "{}", dir.display());
    }
    assert_eq!(cases, 4, "empat kasus corpus v1 diharapkan");
}

#[test]
fn corpus_round_trip_keeps_the_model_and_writes_no_losses() {
    for entry in std::fs::read_dir(corpus_dir()).expect("corpus") {
        let dir = entry.expect("entri").path();
        if !dir.is_dir() {
            continue;
        }
        let first = read(&pack(&dir)).expect("impor");
        let bytes = write(&first.document).expect("ekspor");
        let second = read(&bytes).expect("impor ulang");
        assert_eq!(second.document, first.document, "{}", dir.display());
        assert!(
            second.losses.is_empty(),
            "{}: {:?}",
            dir.display(),
            second.losses
        );
    }
}

#[test]
fn export_is_deterministic() {
    let dir = corpus_dir().join("tables");
    let document = read(&pack(&dir)).expect("impor").document;
    assert_eq!(write(&document).expect("a"), write(&document).expect("b"));
}

#[test]
fn bytes_that_are_not_zip_are_rejected() {
    assert!(matches!(
        read(b"bukan zip sama sekali"),
        Err(DocxError::NotZip(_))
    ));
}

#[test]
fn missing_document_part_is_reported() {
    let bytes = zip_parts(&[("word/other.xml", b"<x/>".to_vec())]);
    assert!(matches!(
        read(&bytes),
        Err(DocxError::MissingPart("word/document.xml"))
    ));
}

#[test]
fn doctype_is_rejected_before_any_entity_expansion() {
    let document = "<?xml version=\"1.0\"?><!DOCTYPE w:document [<!ENTITY e \"x\">]><w:document xmlns:w=\"u\"><w:body/></w:document>";
    let bytes = zip_parts(&[("word/document.xml", document.as_bytes().to_vec())]);
    assert!(matches!(read(&bytes), Err(DocxError::Dtd)));
}

#[test]
fn deep_nesting_is_bounded() {
    let body = "<w:x>".repeat(300) + &"</w:x>".repeat(300);
    let bytes = package_with_body(&body);
    assert!(matches!(read(&bytes), Err(DocxError::TooDeep(256))));
}

#[test]
fn part_larger_than_limit_is_rejected_by_declared_and_actual_size() {
    let bytes = package_with_body(&"<w:p/>".repeat(200));
    let limits = Limits {
        max_part_bytes: 512,
        ..Limits::default()
    };
    assert!(matches!(
        read_with(&bytes, limits),
        Err(DocxError::PartTooLarge { .. })
    ));
}

#[test]
fn huge_inflated_part_is_rejected_with_default_limit() {
    // 65 MiB teks kosong di dalam body. Terkompresi kecil, tapi melewati batas 64 MiB.
    let filler = "a".repeat(65 * 1024 * 1024);
    let bytes = package_with_body(&filler);
    assert!(matches!(read(&bytes), Err(DocxError::PartTooLarge { .. })));
}

#[test]
fn too_many_zip_entries_are_rejected() {
    let bytes = zip_parts(&[
        ("a", b"1".to_vec()),
        ("b", b"2".to_vec()),
        ("c", b"3".to_vec()),
    ]);
    let limits = Limits {
        max_entries: 2,
        ..Limits::default()
    };
    assert!(matches!(
        read_with(&bytes, limits),
        Err(DocxError::TooManyEntries(3, 2))
    ));
}

#[test]
fn large_document_reads_within_limits() {
    let body: String = (0..20_000)
        .map(|i| format!("<w:p><w:r><w:t>paragraf {i}</w:t></w:r></w:p>"))
        .collect();
    let imported = read(&package_with_body(&body)).expect("impor besar");
    assert_eq!(imported.document.blocks.len(), 20_000);
}

#[test]
fn write_rejects_models_that_break_the_rules() {
    use plaesy_domain_document::{Block, Document, Paragraph, ParagraphStyle};
    let doc = Document {
        blocks: vec![Block::Paragraph(Paragraph {
            style: ParagraphStyle::Heading(9),
            runs: vec![],
        })],
    };
    assert!(matches!(write(&doc), Err(DocxError::Model(_))));
}

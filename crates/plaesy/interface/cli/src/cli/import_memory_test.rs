use super::*;
use std::fs;
use tempfile::TempDir;

#[test]
fn entries_are_split_on_the_section_sign_line_and_empties_are_dropped() {
    let text = "satu baris\n§\nentri kedua\nlanjutan\n§\n\n§\nketiga";
    let entries = parse("memory", text);
    let bodies: Vec<&str> = entries.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(
        bodies,
        vec!["satu baris", "entri kedua\nlanjutan", "ketiga"]
    );
    assert!(entries.iter().all(|e| e.kind == "memory"));
}

#[test]
fn entries_are_redacted_like_chat_imports() {
    let entries = parse("user", "pakai sk-abcdefghijklmnop1234 untuk akses");
    assert_eq!(entries[0].text, "pakai [REDACTED] untuk akses");
}

#[test]
fn title_is_the_first_line_and_key_is_stable_for_the_same_text() {
    let entry = Entry {
        kind: "memory",
        text: "baris pertama\nbaris dua".to_owned(),
    };
    assert_eq!(entry.title(), "baris pertama");
    let again = Entry {
        kind: "user",
        text: "baris pertama\nbaris dua".to_owned(),
    };
    assert_eq!(entry.key(), again.key(), "the key depends on the text only");
    let other = Entry {
        kind: "memory",
        text: "lain".to_owned(),
    };
    assert_ne!(entry.key(), other.key());
}

#[test]
fn both_hermes_files_are_read_and_a_missing_file_contributes_nothing() {
    let home = TempDir::new().expect("home");
    fs::write(
        home.path().join("MEMORY.md"),
        "catatan satu\n§\ncatatan dua",
    )
    .expect("write");
    let entries = read_hermes(home.path());
    assert_eq!(entries.len(), 2, "USER.md is missing and must add nothing");
    assert!(entries.iter().all(|e| e.kind == "memory"));
}

#[test]
fn a_dry_run_lists_entries_and_writes_nothing() {
    let home = TempDir::new().expect("home");
    fs::write(home.path().join("USER.md"), "saya suka ringkas").expect("write");
    let written = run_import(home.path(), false).expect("dry run");
    assert_eq!(written, 0);
}

#[test]
fn an_empty_hermes_folder_reports_nothing_to_import() {
    let home = TempDir::new().expect("home");
    assert_eq!(run_import(home.path(), true).expect("import"), 0);
}

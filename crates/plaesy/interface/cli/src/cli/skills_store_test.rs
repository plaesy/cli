use super::*;
use std::fs;
use tempfile::TempDir;

fn store() -> TempDir {
    tempfile::tempdir().expect("tempdir")
}

#[test]
fn names_must_be_plain_lowercase_identifiers() {
    assert!(valid_name("tinjau-kode"));
    assert!(valid_name("a_1"));
    assert!(!valid_name(""));
    assert!(!valid_name("../rahasia"));
    assert!(!valid_name("Besar"));
    assert!(!valid_name("-awal"));
    assert!(!valid_name("ada spasi"));
    assert!(!valid_name(&"a".repeat(MAX_NAME_CHARS + 1)));
}

#[test]
fn save_then_read_then_list_round_trips() {
    let dir = store();
    save(
        dir.path(),
        "tinjau",
        "---\ndescription: Tinjau perubahan kode\n---\n# Tinjau\nIsi.",
    )
    .expect("save");
    assert!(read(dir.path(), "tinjau").expect("read").contains("Isi."));
    let items = list(dir.path()).expect("list");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "tinjau");
    assert_eq!(items[0].description, "Tinjau perubahan kode");
}

#[test]
fn description_falls_back_to_the_first_text_line() {
    assert_eq!(describe("# Judul\n\nBaris pertama."), "Baris pertama.");
}

#[test]
fn blank_and_oversized_content_is_refused_and_nothing_is_written() {
    let dir = store();
    assert!(matches!(
        save(dir.path(), "kosong", "   \n"),
        Err(SkillError::Invalid(_))
    ));
    let big = "x".repeat(MAX_SKILL_BYTES + 1);
    assert!(matches!(
        save(dir.path(), "besar", &big),
        Err(SkillError::Invalid(_))
    ));
    assert!(list(dir.path()).expect("list").is_empty());
}

#[test]
fn traversal_and_bad_names_never_touch_the_disk() {
    let dir = store();
    let inner = dir.path().join("toko");
    fs::create_dir_all(&inner).expect("mkdir");
    assert!(matches!(
        save(&inner, "../luar", "isi"),
        Err(SkillError::Invalid(_))
    ));
    assert!(matches!(
        read(&inner, "../luar"),
        Err(SkillError::Invalid(_))
    ));
    assert!(matches!(
        delete(&inner, "../toko"),
        Err(SkillError::Invalid(_))
    ));
    assert!(!dir.path().join("luar").exists());
}

#[test]
fn delete_removes_the_skill_and_missing_skill_is_not_found() {
    let dir = store();
    save(dir.path(), "hapus", "isi").expect("save");
    delete(dir.path(), "hapus").expect("delete");
    assert!(list(dir.path()).expect("list").is_empty());
    assert_eq!(delete(dir.path(), "hapus"), Err(SkillError::NotFound));
    assert_eq!(read(dir.path(), "hapus"), Err(SkillError::NotFound));
}

#[test]
fn folders_without_skill_md_are_not_listed() {
    let dir = store();
    fs::create_dir_all(dir.path().join("kosong")).expect("mkdir");
    save(dir.path(), "ada", "isi").expect("save");
    let names: Vec<String> = list(dir.path())
        .expect("list")
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(names, vec!["ada".to_owned()]);
}

#[test]
fn a_missing_store_lists_nothing_and_has_no_index_block() {
    let dir = store();
    let missing = dir.path().join("belum-ada");
    assert!(list(&missing).expect("list").is_empty());
    assert_eq!(index_block(&missing), None);
}

#[test]
fn index_block_names_each_skill_without_its_body() {
    let dir = store();
    save(
        dir.path(),
        "satu",
        "---\ndescription: Pertama\n---\nRahasia isi.",
    )
    .expect("save");
    let block = index_block(dir.path()).expect("block");
    assert!(block.contains("- satu: Pertama"));
    assert!(
        !block.contains("Rahasia isi."),
        "bodies stay out of the prompt"
    );
}

#[cfg(unix)]
#[test]
fn symlinked_skills_are_skipped_and_never_deleted() {
    let dir = store();
    let outside = store();
    fs::write(outside.path().join("SKILL.md"), "rahasia").expect("write");
    std::os::unix::fs::symlink(outside.path(), dir.path().join("tautan")).expect("link");
    assert!(list(dir.path()).expect("list").is_empty());
    assert!(matches!(
        delete(dir.path(), "tautan"),
        Err(SkillError::Invalid(_))
    ));
    assert!(outside.path().join("SKILL.md").exists());
}

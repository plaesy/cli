use super::*;
use std::fs;
use tempfile::TempDir;

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

#[test]
fn claude_keeps_text_turns_and_drops_tools_sidechains_and_meta() {
    let transcript = lines(
        r##"{"type":"user","cwd":"C:/proj","message":{"role":"user","content":"halo"}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":"hmm"},{"type":"text","text":"Jawab."},{"type":"tool_use","name":"Read"}]}}
{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"isi"}]}}
{"type":"user","isSidechain":true,"message":{"role":"user","content":"subagen"}}
{"type":"user","isMeta":true,"message":{"role":"user","content":"meta"}}
{"type":"user","message":{"role":"user","content":"<command-name>/clear</command-name>"}}
not json"##,
    );
    let out = convert_claude(&transcript);
    assert_eq!(
        out.turns,
        vec![
            ("user".to_owned(), "halo".to_owned()),
            ("assistant".to_owned(), "Jawab.".to_owned())
        ]
    );
    assert_eq!(out.project.as_deref(), Some("C:/proj"));
}

#[test]
fn codex_keeps_user_and_assistant_text_and_drops_injected_context() {
    let transcript = lines(
        r##"{"type":"session_meta","payload":{"id":"s1","cwd":"C:/repo"}}
{"type":"response_item","payload":{"type":"message","role":"developer","content":[{"type":"input_text","text":"aturan sistem"}]}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"# AGENTS.md instructions for x"}]}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"perbaiki bug"}]}}
{"type":"response_item","payload":{"type":"function_call","name":"shell"}}
{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Sudah."}]}}"##,
    );
    let out = convert_codex(&transcript);
    assert_eq!(
        out.turns,
        vec![
            ("user".to_owned(), "perbaiki bug".to_owned()),
            ("assistant".to_owned(), "Sudah.".to_owned())
        ]
    );
    assert_eq!(out.project.as_deref(), Some("C:/repo"));
}

#[test]
fn redaction_masks_token_shapes_and_secret_assignments() {
    assert_eq!(
        redact("pakai sk-abcdefghijklmnop1234 sekarang"),
        "pakai [REDACTED] sekarang"
    );
    assert_eq!(
        redact("token ghp_abcdefghijklmnopqrst."),
        "token [REDACTED]."
    );
    assert_eq!(
        redact("API_KEY=supersecretvalue ok"),
        "API_KEY=[REDACTED] ok"
    );
    assert_eq!(
        redact("password=abc"),
        "password=abc",
        "short values are left alone"
    );
    assert_eq!(redact("satu\nsk-abcdefghijklmnop1234"), "satu\n[REDACTED]");
    assert_eq!(redact("biasa saja"), "biasa saja");
}

fn write(path: &std::path::Path, body: &str) {
    fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
    fs::write(path, body).expect("write");
}

#[test]
fn scan_lists_both_sources_and_import_writes_a_resumable_chat() {
    let home = TempDir::new().expect("home");
    let claude = home.path().join("claude");
    let codex = home.path().join("codex");
    let chats = home.path().join("repo").join(".plaesy").join("chats");

    write(
        &claude.join("C--proj").join("sess-a.jsonl"),
        "{\"type\":\"user\",\"cwd\":\"C:/proj\",\"message\":{\"role\":\"user\",\"content\":\"tulis tes\"}}\n\
         {\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"Baik.\"}]}}\n",
    );
    write(
        &claude.join("C--proj").join("sess-bg.jsonl"),
        "{\"type\":\"user\",\"cwd\":\"C:/x/background-tasks/title-1\",\"message\":{\"role\":\"user\",\"content\":\"judul\"}}\n",
    );
    write(
        &claude.join("C--proj").join("sess-empty.jsonl"),
        "{\"type\":\"queue-operation\",\"sessionId\":\"x\"}\n",
    );
    write(
        &codex.join("2026").join("12").join("19").join("rollout-2026-12-19-abc.jsonl"),
        "{\"type\":\"session_meta\",\"payload\":{\"id\":\"c1\",\"cwd\":\"C:/repo\"}}\n\
         {\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"jelaskan kode\"}]}}\n",
    );

    let found = scan(&claude, &codex);
    let ids: Vec<(Source, String)> = found.iter().map(|f| (f.source, f.id.clone())).collect();
    assert_eq!(
        found.len(),
        2,
        "a session with no user text is not listed: {ids:?}"
    );
    assert!(ids.contains(&(Source::Claude, "sess-a".to_owned())));
    assert!(found
        .iter()
        .any(|f| f.source == Source::Codex && f.preview == "jelaskan kode"));

    let path = import(Source::Claude, "sess-a", &claude, &codex, &chats).expect("import");
    assert_eq!(
        path.file_name().expect("name").to_string_lossy(),
        "import-claude-sess-a.jsonl"
    );
    let turns = chat_history::load(&path).expect("load");
    assert_eq!(
        turns,
        vec![
            ("user".to_owned(), "tulis tes".to_owned()),
            ("assistant".to_owned(), "Baik.".to_owned())
        ]
    );
    // The source file is untouched.
    assert!(
        fs::read_to_string(claude.join("C--proj").join("sess-a.jsonl"))
            .expect("read")
            .contains("tulis tes")
    );
}

#[test]
fn importing_an_unknown_or_empty_session_is_refused() {
    let home = TempDir::new().expect("home");
    let claude = home.path().join("claude");
    let codex = home.path().join("codex");
    let chats = home.path().join("chats");
    write(
        &claude.join("p").join("kosong.jsonl"),
        "{\"type\":\"queue-operation\"}\n",
    );

    let missing =
        import(Source::Claude, "tidak-ada", &claude, &codex, &chats).expect_err("unknown");
    assert!(missing.contains("tidak ditemukan"), "{missing}");
    assert!(!chats.exists(), "a refused import writes nothing");
}

#[test]
fn source_names_are_parsed_strictly() {
    assert_eq!(Source::parse("claude"), Some(Source::Claude));
    assert_eq!(Source::parse("codex"), Some(Source::Codex));
    assert_eq!(Source::parse("cursor"), None);
}

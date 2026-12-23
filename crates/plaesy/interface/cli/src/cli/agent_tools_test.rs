use super::*;
use tempfile::TempDir;

fn workspace() -> (TempDir, Sandbox) {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("a.txt"), "isi a").expect("write a");
    fs::create_dir(dir.path().join("sub")).expect("mkdir");
    fs::write(dir.path().join("sub").join("b.md"), "isi b").expect("write b");
    let sandbox = Sandbox::new(dir.path()).expect("sandbox");
    (dir, sandbox)
}

#[test]
fn read_file_returns_text_inside_the_workspace() {
    let (_dir, sandbox) = workspace();
    assert_eq!(
        sandbox.run("read_file", &json!({ "path": "a.txt" })),
        Ok("isi a".to_owned())
    );
    assert_eq!(
        sandbox.run("read_file", &json!({ "path": "sub/b.md" })),
        Ok("isi b".to_owned())
    );
}

#[test]
fn read_file_refuses_paths_that_leave_the_workspace() {
    let (dir, sandbox) = workspace();
    // A file outside the root must stay unreachable through any spelling.
    let outside = dir
        .path()
        .parent()
        .expect("parent")
        .join("plaesy-outside-probe.txt");
    fs::write(&outside, "rahasia").ok();
    for path in [
        "../plaesy-outside-probe.txt",
        "sub/../../plaesy-outside-probe.txt",
    ] {
        let err = sandbox
            .run("read_file", &json!({ "path": path }))
            .expect_err("must be refused");
        assert!(err.contains("keluar") || err.contains("relatif"), "{err}");
    }
    let absolute = outside.to_string_lossy().into_owned();
    assert!(sandbox
        .run("read_file", &json!({ "path": absolute }))
        .is_err());
    fs::remove_file(&outside).ok();
}

#[test]
fn read_file_reports_missing_and_directory_targets() {
    let (_dir, sandbox) = workspace();
    assert!(sandbox
        .run("read_file", &json!({ "path": "tidak-ada.txt" }))
        .expect_err("missing")
        .contains("tidak ditemukan"));
    assert!(sandbox
        .run("read_file", &json!({ "path": "sub" }))
        .expect_err("dir")
        .contains("list_dir"));
    assert!(sandbox.run("read_file", &json!({})).is_err());
}

#[test]
fn read_file_cuts_long_files_and_says_so() {
    let (dir, sandbox) = workspace();
    fs::write(
        dir.path().join("besar.txt"),
        "x".repeat(MAX_READ_BYTES + 10),
    )
    .expect("write");
    let text = sandbox
        .run("read_file", &json!({ "path": "besar.txt" }))
        .expect("read");
    assert!(
        text.contains("terpotong"),
        "{}",
        &text[text.len().saturating_sub(80)..]
    );
    assert!(text.len() < MAX_READ_BYTES + 80);
}

#[test]
fn list_dir_marks_folders_and_lists_the_root_by_default() {
    let (_dir, sandbox) = workspace();
    assert_eq!(
        sandbox.run("list_dir", &json!({})),
        Ok("a.txt\nsub/".to_owned())
    );
    assert_eq!(
        sandbox.run("list_dir", &json!({ "path": "sub" })),
        Ok("b.md".to_owned())
    );
    assert!(sandbox
        .run("list_dir", &json!({ "path": "a.txt" }))
        .is_err());
}

#[test]
fn unknown_tools_are_refused() {
    let (_dir, sandbox) = workspace();
    assert!(sandbox
        .run("delete_all", &json!({ "path": "a.txt" }))
        .expect_err("unknown")
        .contains("tidak dikenal"));
}

#[test]
fn tool_specs_mark_the_writing_and_terminal_tools_as_needing_approval() {
    let specs = tool_specs();
    let names: Vec<&str> = specs.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "read_file",
            "list_dir",
            "update_plan",
            "update_queue",
            "write_file",
            "terminal"
        ]
    );
    let approval: Vec<bool> = specs.iter().map(|t| t.requires_approval).collect();
    assert_eq!(approval, vec![false, false, false, false, true, true]);
}

#[test]
fn web_fetch_is_opt_in_for_agent_tools() {
    let (_dir, sandbox) = workspace();
    assert!(sandbox
        .run("web_fetch", &json!({ "url": "https://example.com" }))
        .expect_err("web must be disabled by default")
        .contains("web tidak diaktifkan"));

    let web_specs = tool_specs_with_web(true);
    assert!(web_specs.iter().any(|tool| tool.name == "web_fetch"));
    assert!(
        !web_specs
            .iter()
            .find(|tool| tool.name == "web_fetch")
            .expect("web tool")
            .requires_approval
    );
}

#[test]
fn web_fetch_refuses_unsafe_urls_before_network_access() {
    let (_dir, sandbox) = workspace();
    let sandbox = sandbox.with_web(true);
    let error = sandbox
        .run("web_fetch", &json!({ "url": "http://203.0.113.5/" }))
        .expect_err("public HTTP must be refused");
    assert!(!error.is_empty());
}

#[test]
fn web_search_is_included_only_when_web_is_enabled_and_rejects_blank_queries() {
    let (_dir, sandbox) = workspace();
    assert!(sandbox
        .run("web_search", &json!({ "query": "rust" }))
        .expect_err("web search must be disabled")
        .contains("web tidak diaktifkan"));
    assert!(sandbox
        .with_web(true)
        .run("web_search", &json!({ "query": "   " }))
        .expect_err("blank query")
        .contains("query kosong"));
    assert!(tool_specs_with_web(true)
        .iter()
        .any(|tool| tool.name == "web_search"));
}

#[test]
fn write_file_creates_and_replaces_a_file_inside_the_workspace() {
    let (dir, sandbox) = workspace();
    let made = sandbox.run(
        "write_file",
        &json!({ "path": "baru.txt", "content": "satu" }),
    );
    assert_eq!(made, Ok("ditulis 4 byte ke baru.txt".to_owned()));
    assert_eq!(
        fs::read_to_string(dir.path().join("baru.txt")).expect("file"),
        "satu"
    );

    sandbox
        .run(
            "write_file",
            &json!({ "path": "sub/b.md", "content": "dua" }),
        )
        .expect("replace");
    assert_eq!(
        fs::read_to_string(dir.path().join("sub").join("b.md")).expect("file"),
        "dua"
    );
}

#[test]
fn write_file_refuses_paths_outside_the_workspace_and_missing_parents() {
    let (dir, sandbox) = workspace();
    let outside = dir
        .path()
        .parent()
        .expect("parent")
        .join("plaesy-write-probe.txt");
    for path in ["../plaesy-write-probe.txt", "/tmp/x.txt", "tidak-ada/x.txt"] {
        let err = sandbox
            .run("write_file", &json!({ "path": path, "content": "x" }))
            .expect_err("must be refused");
        assert!(
            err.contains("keluar") || err.contains("relatif") || err.contains("induk"),
            "{path}: {err}"
        );
    }
    assert!(!outside.exists());
}

#[test]
fn write_file_refuses_directories_oversized_content_and_missing_content() {
    let (_dir, sandbox) = workspace();
    assert!(sandbox
        .run("write_file", &json!({ "path": "sub", "content": "x" }))
        .expect_err("dir")
        .contains("folder"));
    let big = "x".repeat(MAX_WRITE_BYTES + 1);
    assert!(sandbox
        .run(
            "write_file",
            &json!({ "path": "besar.txt", "content": big })
        )
        .expect_err("big")
        .contains("terlalu besar"));
    assert!(sandbox
        .run("write_file", &json!({ "path": "c.txt" }))
        .is_err());
}

#[test]
fn approval_summary_names_the_file_and_its_size() {
    let text = approval_summary("write_file", &json!({ "path": "a.txt", "content": "abc" }));
    assert_eq!(text, "Tulis file a.txt (3 byte)");
}

#[test]
fn terminal_runs_in_the_workspace_and_reports_the_exit_code() {
    let (dir, sandbox) = workspace();
    fs::write(dir.path().join("penanda.txt"), "x").expect("marker");
    let mut lines = Vec::new();
    let out = sandbox
        .run_terminal(&json!({ "command": "dir /b penanda.txt" }), &mut |l| {
            lines.push(l.to_owned())
        })
        .expect("runs");
    assert!(out.starts_with("exit 0"), "{out}");
    assert!(out.contains("penanda.txt"), "{out}");
    assert!(lines.iter().any(|l| l.contains("penanda.txt")), "{lines:?}");
}

#[test]
fn terminal_reports_a_failing_exit_code_without_erroring() {
    let (_dir, sandbox) = workspace();
    let out = sandbox
        .run_terminal(&json!({ "command": "exit 3" }), &mut |_| {})
        .expect("the tool itself succeeds");
    assert!(out.starts_with("exit 3"), "{out}");
}

#[test]
fn terminal_kills_a_command_that_passes_its_deadline() {
    let (_dir, sandbox) = workspace();
    let long = if cfg!(windows) {
        "ping -n 30 127.0.0.1 > nul"
    } else {
        "sleep 30"
    };
    let err = sandbox
        .run_terminal(&json!({ "command": long, "timeout_secs": 1 }), &mut |_| {})
        .expect_err("must time out");
    assert!(err.contains("batas waktu 1 detik"), "{err}");
}

#[test]
fn terminal_cuts_long_output_and_says_so() {
    let (_dir, sandbox) = workspace();
    let out = sandbox
        .run_terminal(&json!({ "command": if cfg!(windows) { "for /L %i in (1,1,4000) do @echo xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx" } else { "yes xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx | head -n 4000" } }), &mut |_| {})
        .expect("runs");
    assert!(out.contains("[terpotong"), "missing cut note");
    assert!(out.len() < MAX_TERMINAL_OUTPUT_BYTES + 200, "{}", out.len());
}

#[test]
fn terminal_does_not_pass_provider_keys_to_the_command() {
    let (_dir, sandbox) = workspace();
    std::env::set_var("ANTHROPIC_API_KEY", "sk-tes-bocor");
    let probe = if cfg!(windows) {
        "echo [%ANTHROPIC_API_KEY%]"
    } else {
        "echo [$ANTHROPIC_API_KEY]"
    };
    let out = sandbox
        .run_terminal(&json!({ "command": probe }), &mut |_| {})
        .expect("runs");
    std::env::remove_var("ANTHROPIC_API_KEY");
    assert!(!out.contains("sk-tes-bocor"), "key leaked: {out}");
}

#[test]
fn terminal_refuses_empty_or_overlong_commands() {
    let (_dir, sandbox) = workspace();
    assert!(sandbox
        .run_terminal(&json!({ "command": "   " }), &mut |_| {})
        .is_err());
    let long = "x".repeat(MAX_COMMAND_CHARS + 1);
    assert!(sandbox
        .run_terminal(&json!({ "command": long }), &mut |_| {})
        .expect_err("long")
        .contains("terlalu panjang"));
}

#[test]
fn terminal_tool_needs_approval_and_summarizes_the_command() {
    let spec = tool_specs()
        .into_iter()
        .find(|t| t.name == "terminal")
        .expect("terminal tool");
    assert!(spec.requires_approval);
    assert_eq!(
        approval_summary("terminal", &json!({ "command": "cargo test" })),
        "Jalankan perintah: cargo test"
    );
}

#[test]
fn checklist_accepts_trimmed_items_with_known_statuses() {
    let items = checklist(&json!({
        "items": [
            { "text": "  Baca file  ", "status": "done" },
            { "text": "Tulis ringkasan", "status": "in_progress" }
        ]
    }))
    .expect("valid list");
    assert_eq!(items[0], json!({ "text": "Baca file", "status": "done" }));
    assert_eq!(items[1]["status"], "in_progress");
}

#[test]
fn checklist_refuses_empty_unknown_or_too_long_items() {
    assert!(checklist(&json!({ "items": [] })).is_err());
    assert!(checklist(&json!({ "items": [{ "text": "x", "status": "maybe" }] })).is_err());
    assert!(checklist(&json!({ "items": [{ "text": "   ", "status": "done" }] })).is_err());
    let long = "a".repeat(MAX_ITEM_CHARS + 1);
    assert!(checklist(&json!({ "items": [{ "text": long, "status": "done" }] })).is_err());
    let many: Vec<Value> = (0..=MAX_CHECKLIST_ITEMS)
        .map(|n| json!({ "text": format!("langkah {n}"), "status": "pending" }))
        .collect();
    assert!(checklist(&json!({ "items": many })).is_err());
}

#[test]
fn restore_puts_back_the_old_bytes_and_removes_a_new_file() {
    let (dir, sandbox) = workspace();
    let existing = json!({ "path": "a.txt", "content": "baru" });
    let before = sandbox.snapshot(&existing).expect("snapshot");
    assert_eq!(before.previous.as_deref(), Some(b"isi a".as_slice()));
    sandbox.run("write_file", &existing).expect("write");
    assert_eq!(
        fs::read_to_string(dir.path().join("a.txt")).expect("read"),
        "baru"
    );
    sandbox.restore(&before).expect("restore");
    assert_eq!(
        fs::read_to_string(dir.path().join("a.txt")).expect("read"),
        "isi a"
    );

    let created = json!({ "path": "baru.txt", "content": "halo" });
    let none = sandbox.snapshot(&created).expect("snapshot new");
    assert_eq!(none.previous, None);
    sandbox.run("write_file", &created).expect("write new");
    sandbox.restore(&none).expect("restore new");
    assert!(!dir.path().join("baru.txt").exists());
}

#[test]
fn snapshot_refuses_a_path_outside_the_workspace() {
    let (_dir, sandbox) = workspace();
    assert!(sandbox
        .snapshot(&json!({ "path": "../rahasia.txt" }))
        .is_err());
}

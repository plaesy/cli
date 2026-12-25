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
            "search_files",
            "list_dir",
            "update_plan",
            "update_queue",
            "write_file",
            "terminal"
        ]
    );
    let approval: Vec<bool> = specs.iter().map(|t| t.requires_approval).collect();
    assert_eq!(
        approval,
        vec![false, false, false, false, false, true, true]
    );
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
fn web_extract_is_opt_in_and_bounds_url_count() {
    let (_dir, sandbox) = workspace();
    assert!(sandbox
        .run("web_extract", &json!({ "urls": ["https://example.com"] }))
        .expect_err("web must be disabled by default")
        .contains("web tidak diaktifkan"));
    let sandbox = sandbox.with_web(true);
    let six = json!({ "urls": vec!["https://a.test"; 6] });
    assert!(sandbox
        .run("web_extract", &six)
        .expect_err("more than five URLs must be refused")
        .contains("1 sampai 5"));
    assert!(sandbox.run("web_extract", &json!({ "urls": [] })).is_err());
    assert!(tool_specs_with_web(true)
        .iter()
        .any(|tool| tool.name == "web_extract" && !tool.requires_approval));
}

#[test]
fn head_tail_chars_keeps_head_and_tail_within_budget() {
    assert_eq!(head_tail_chars("abc", 10), "abc");
    let text: String = ('a'..='z').cycle().take(100).collect();
    let cut = head_tail_chars(&text, 20);
    assert!(cut.starts_with(&text[..10]));
    assert!(cut.ends_with(&text[90..]));
    assert!(cut.contains("terpotong 80 karakter"));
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
fn bounded_reader_stops_after_limit_plus_one_bytes() {
    let input = vec![b'x'; MAX_WEB_FETCH_BYTES * 8];
    let captured =
        read_bounded(std::io::Cursor::new(input), MAX_WEB_FETCH_BYTES).expect("bounded read");
    assert_eq!(captured.len(), MAX_WEB_FETCH_BYTES + 1);
}

#[test]
fn bounded_drain_consumes_all_bytes_but_keeps_only_limit_plus_one() {
    let input = vec![b'x'; MAX_WEB_FETCH_BYTES * 8];
    let mut reader = std::io::Cursor::new(input);
    let captured = read_bounded_and_drain(&mut reader, MAX_WEB_FETCH_BYTES).expect("bounded drain");
    assert_eq!(captured.len(), MAX_WEB_FETCH_BYTES + 1);
    assert_eq!(reader.position(), (MAX_WEB_FETCH_BYTES * 8) as u64);
}

#[test]
fn utf8_truncation_respects_byte_limit_and_character_boundary() {
    let mut text = "é".repeat(MAX_WEB_FETCH_BYTES / 2 + 1);
    assert!(truncate_utf8_bytes(&mut text, MAX_WEB_FETCH_BYTES));
    assert_eq!(text.len(), MAX_WEB_FETCH_BYTES);
    assert!(text.is_char_boundary(text.len()));

    assert!(!truncate_utf8_bytes(&mut text, MAX_WEB_FETCH_BYTES));
    assert!(truncate_utf8_bytes(&mut text, 3));
    assert_eq!(text, "é");
}

#[test]
fn web_search_output_uses_stderr_only_for_failed_empty_stdout() {
    assert_eq!(
        format_web_search_output(true, b"results", b"diagnostic"),
        "results"
    );
    assert_eq!(
        format_web_search_output(false, b"  \n", b"search failed"),
        "search failed"
    );
    assert_eq!(
        format_web_search_output(false, b"partial", b"error"),
        "partial"
    );
}

#[test]
fn web_search_output_marks_only_selected_truncated_stream() {
    let stderr = vec![b'x'; MAX_WEB_FETCH_BYTES + 1];
    let output = format_web_search_output(false, b"\n", &stderr);
    assert!(output.starts_with(&"x".repeat(MAX_WEB_FETCH_BYTES)));
    assert!(output.ends_with("\n…[terpotong]"));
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
    let (command, expected) = if cfg!(windows) {
        ("dir /b penanda.txt", "penanda.txt")
    } else {
        ("ls -1 penanda.txt", "penanda.txt")
    };
    let mut lines = Vec::new();
    let out = sandbox
        .run_terminal(&json!({ "command": command }), &mut |l| {
            lines.push(l.to_owned())
        })
        .expect("runs");
    assert!(out.starts_with("exit 0"), "{out}");
    assert!(out.contains(expected), "{out}");
    assert!(lines.iter().any(|l| l.contains(expected)), "{lines:?}");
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
fn terminal_line_reader_caps_each_line_and_continues_after_overflow() {
    let (tx, rx) = std::sync::mpsc::channel();
    let input = format!("{}\nnext\n", "x".repeat(MAX_TERMINAL_OUTPUT_BYTES * 2));
    spawn_line_reader(std::io::Cursor::new(input.into_bytes()), tx)
        .join()
        .expect("reader");
    let first = rx.recv().expect("first line");
    let second = rx.recv().expect("next line");
    assert!(first.len() <= MAX_TERMINAL_OUTPUT_BYTES);
    assert!(first.ends_with("…[baris terpotong]"));
    assert_eq!(second, "next");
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
fn terminal_caps_cumulative_stream_callback_output() {
    let (_dir, sandbox) = workspace();
    let command = if cfg!(windows) {
        "for /L %i in (1,1,1000) do @echo xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
    } else {
        "yes xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx | head -n 1000"
    };
    let mut streamed = String::new();
    sandbox
        .run_terminal(&json!({ "command": command }), &mut |line| {
            streamed.push_str(line);
        })
        .expect("runs");
    assert!(streamed.len() <= MAX_TERMINAL_OUTPUT_BYTES);
    assert!(streamed.contains("[stream terpotong"));
}

#[test]
fn terminal_redacts_provider_keys_and_generic_secret_patterns_from_both_outputs() {
    let (_dir, sandbox) = workspace();
    std::env::set_var("ANTHROPIC_API_KEY", "sk-tes-bocor");
    let probe = if cfg!(windows) {
        "echo sk-tes-bocor password=hunter2"
    } else {
        "printf '%s\\n' 'sk-tes-bocor password=hunter2'"
    };
    let mut streamed = String::new();
    let out = sandbox
        .run_terminal(&json!({ "command": probe }), &mut |line| {
            streamed.push_str(line)
        })
        .expect("runs");
    std::env::remove_var("ANTHROPIC_API_KEY");
    for (text, label) in [(&out, "final output"), (&streamed, "stream output")] {
        assert!(
            !text.contains("sk-tes-bocor"),
            "key leaked in {label}: {text}"
        );
        assert!(
            !text.contains("hunter2"),
            "password leaked in {label}: {text}"
        );
        assert!(text.contains("[REDACTED:ANTHROPIC_API_KEY]"), "{text}");
        assert!(text.contains("[REDACTED:password]"), "{text}");
    }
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

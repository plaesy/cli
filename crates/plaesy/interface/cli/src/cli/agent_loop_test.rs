use super::*;
use plaesy_loop::delegate::tool_turn::TurnReply;
use plaesy_loop::delegate::{DelegateError, ProviderReply};
use std::collections::VecDeque;
use std::fs;
use std::sync::Mutex;
use tempfile::TempDir;

/// Replies from a script, and records what each call was given.
struct Scripted {
    replies: Mutex<VecDeque<Result<TurnReply, String>>>,
    seen: Mutex<Vec<Vec<TurnMessage>>>,
}

impl Scripted {
    fn new(replies: Vec<Result<TurnReply, String>>) -> Self {
        Self {
            replies: Mutex::new(replies.into()),
            seen: Mutex::new(Vec::new()),
        }
    }
}

impl Provider for Scripted {
    fn name(&self) -> &str {
        "scripted"
    }
    fn complete(&self, _req: &Request) -> Result<ProviderReply, DelegateError> {
        Err(DelegateError::terminal("not used".to_owned()))
    }
    fn complete_turn(
        &self,
        messages: &[TurnMessage],
        _tools: &[plaesy_loop::delegate::tool_turn::ToolSpec],
        _req: &Request,
        _thinking_budget: Option<u32>,
    ) -> Result<TurnReply, DelegateError> {
        self.seen.lock().expect("seen").push(messages.to_vec());
        match self.replies.lock().expect("replies").pop_front() {
            Some(Ok(reply)) => Ok(reply),
            Some(Err(text)) => Err(DelegateError::terminal(text)),
            None => Err(DelegateError::terminal("script exhausted".to_owned())),
        }
    }
}

fn text_reply(text: &str) -> TurnReply {
    TurnReply {
        blocks: vec![Block::Text(text.to_owned())],
        stop_reason: "end_turn".to_owned(),
        input_tokens: None,
        output_tokens: None,
    }
}

fn call_reply(id: &str, name: &str, input: Value) -> TurnReply {
    call_replies(&[(id, name, input)])
}

fn call_replies(calls: &[(&str, &str, Value)]) -> TurnReply {
    TurnReply {
        blocks: calls
            .iter()
            .map(|(id, name, input)| Block::ToolUse {
                id: (*id).to_owned(),
                name: (*name).to_owned(),
                input: input.clone(),
            })
            .collect(),
        stop_reason: "tool_use".to_owned(),
        input_tokens: None,
        output_tokens: None,
    }
}

#[test]
fn multiple_tool_calls_in_one_reply_return_all_results() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![
        Ok(call_replies(&[
            ("t1", "read_file", json!({ "path": "a.txt" })),
            ("t2", "list_dir", json!({})),
        ])),
        Ok(text_reply("Selesai.")),
    ]);
    let (result, events) = run_collecting(&provider, &sandbox);

    assert_eq!(result, Ok("Selesai.".to_owned()));
    let names: Vec<&str> = events.iter().map(|(kind, _)| kind.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "chat.tool_call",
            "chat.tool_call",
            "chat.tool_result",
            "chat.sources",
            "chat.tool_result",
        ]
    );
    let seen = provider.seen.lock().expect("seen");
    let result_blocks = &seen[1].last().expect("tool results").blocks;
    assert_eq!(result_blocks.len(), 2);
    assert!(matches!(
        &result_blocks[0],
        Block::ToolResult { tool_use_id, content, is_error: false }
            if tool_use_id == "t1" && content == "isi a"
    ));
    assert!(matches!(
        &result_blocks[1],
        Block::ToolResult { tool_use_id, content, is_error: false }
            if tool_use_id == "t2" && content.contains("a.txt")
    ));
}

#[test]
fn read_only_calls_run_concurrently_and_return_results_in_provider_order() {
    let (dir, sandbox) = workspace();
    fs::write(dir.path().join("b.txt"), "isi b").expect("write second file");
    let provider = Scripted::new(vec![
        Ok(call_replies(&[
            ("t1", "read_file", json!({ "path": "a.txt" })),
            ("t2", "read_file", json!({ "path": "b.txt" })),
        ])),
        Ok(text_reply("Selesai.")),
    ]);
    let (result, events) = run_collecting(&provider, &sandbox);
    assert_eq!(result, Ok("Selesai.".to_owned()));
    let names: Vec<&str> = events.iter().map(|(kind, _)| kind.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "chat.tool_call",
            "chat.tool_call",
            "chat.tool_result",
            "chat.sources",
            "chat.tool_result",
            "chat.sources",
        ]
    );
    let seen = provider.seen.lock().expect("seen");
    let result_blocks = &seen[1].last().expect("tool results").blocks;
    assert!(matches!(
        &result_blocks[0],
        Block::ToolResult { tool_use_id, content, is_error: false }
            if tool_use_id == "t1" && content == "isi a"
    ));
    assert!(matches!(
        &result_blocks[1],
        Block::ToolResult { tool_use_id, content, is_error: false }
            if tool_use_id == "t2" && content == "isi b"
    ));
    let calls: Vec<&str> = events
        .iter()
        .filter(|(kind, _)| kind == "chat.tool_call")
        .map(|(_, data)| data["call_id"].as_str().expect("call id"))
        .collect();
    assert_eq!(calls, vec!["t1", "t2"]);
}

#[test]
fn parallel_read_runner_overlaps_workers_and_preserves_call_order() {
    let calls = vec![
        ("one".to_owned(), "read_file".to_owned(), json!(1)),
        ("two".to_owned(), "list_dir".to_owned(), json!(2)),
    ];
    let entered = std::sync::atomic::AtomicUsize::new(0);
    let both_entered = std::sync::Barrier::new(2);
    let outcomes = run_parallel_reads(&calls, |_, input| {
        entered.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        both_entered.wait();
        Ok(input.to_string())
    });
    assert_eq!(entered.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(outcomes, vec![Ok("1".to_owned()), Ok("2".to_owned())]);
}

#[test]
fn oversized_tool_reply_is_refused_before_any_call_runs() {
    let (dir, sandbox) = workspace();
    let calls: Vec<(String, String, Value)> = (0..=MAX_CALLS_PER_REPLY)
        .map(|index| {
            (
                format!("id-{index}"),
                "write_file".to_owned(),
                json!({ "path": "a.txt", "content": "changed" }),
            )
        })
        .collect();
    let reply = TurnReply {
        blocks: calls
            .iter()
            .map(|(id, name, input)| Block::ToolUse {
                id: id.clone(),
                name: name.clone(),
                input: input.clone(),
            })
            .collect(),
        stop_reason: "tool_use".to_owned(),
        input_tokens: None,
        output_tokens: None,
    };
    let provider = Scripted::new(vec![Ok(reply)]);
    let mut events = Vec::new();
    let error = run(
        &provider,
        Some(&sandbox),
        "write many files",
        Duration::from_secs(5),
        None,
        &mut |kind, data| events.push((kind.to_owned(), data)),
        &mut |_| true,
    )
    .expect_err("over-limit reply refused");

    assert_eq!(
        error,
        "balasan memuat lebih dari 10 panggilan tool; tidak ada yang dijalankan"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("a.txt")).expect("unchanged file"),
        "isi a"
    );
    assert!(!events.iter().any(|(kind, _)| kind == "chat.tool_call"));
}

#[test]
fn empty_tool_call_id_is_refused_before_any_call_runs() {
    let (dir, sandbox) = workspace();
    let provider = Scripted::new(vec![Ok(call_reply(
        "  ",
        "write_file",
        json!({ "path": "a.txt", "content": "changed" }),
    ))]);
    let error = run(
        &provider,
        Some(&sandbox),
        "write file",
        Duration::from_secs(5),
        None,
        &mut |_, _| {},
        &mut |_| true,
    )
    .expect_err("empty ID refused");

    assert_eq!(
        error,
        "balasan memuat ID panggilan tool kosong; tidak ada yang dijalankan"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("a.txt")).expect("unchanged file"),
        "isi a"
    );
}

#[test]
fn duplicate_tool_call_ids_are_refused_before_any_call_runs() {
    let (dir, sandbox) = workspace();
    let reply = TurnReply {
        blocks: (0..2)
            .map(|_| Block::ToolUse {
                id: "duplicate".to_owned(),
                name: "write_file".to_owned(),
                input: json!({ "path": "a.txt", "content": "changed" }),
            })
            .collect(),
        stop_reason: "tool_use".to_owned(),
        input_tokens: None,
        output_tokens: None,
    };
    let provider = Scripted::new(vec![Ok(reply)]);
    let error = run(
        &provider,
        Some(&sandbox),
        "write same file twice",
        Duration::from_secs(5),
        None,
        &mut |_, _| {},
        &mut |_| true,
    )
    .expect_err("duplicate IDs refused");

    assert_eq!(
        error,
        "balasan memuat ID panggilan tool duplikat; tidak ada yang dijalankan"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("a.txt")).expect("unchanged file"),
        "isi a"
    );
}

#[test]
fn mutating_batch_calls_preserve_serial_order_and_visibility() {
    let (dir, sandbox) = workspace();
    let provider = Scripted::new(vec![
        Ok(call_replies(&[
            (
                "write",
                "write_file",
                json!({ "path": "a.txt", "content": "first" }),
            ),
            ("read", "read_file", json!({ "path": "a.txt" })),
        ])),
        Ok(text_reply("Selesai.")),
    ]);
    let mut events = Vec::new();
    let result = run(
        &provider,
        Some(&sandbox),
        "tulis lalu baca a.txt",
        Duration::from_secs(5),
        None,
        &mut |kind, data| events.push((kind.to_owned(), data)),
        &mut |_| true,
    );

    assert_eq!(result, Ok("Selesai.".to_owned()));
    assert_eq!(
        fs::read_to_string(dir.path().join("a.txt")).expect("written file"),
        "first"
    );
    let seen = provider.seen.lock().expect("seen");
    let result_blocks = &seen[1].last().expect("tool results").blocks;
    assert!(matches!(
        &result_blocks[0],
        Block::ToolResult { tool_use_id, is_error: false, .. } if tool_use_id == "write"
    ));
    assert!(matches!(
        &result_blocks[1],
        Block::ToolResult { tool_use_id, content, is_error: false }
            if tool_use_id == "read" && content == "first"
    ));
}

fn web_enabled_workspace() -> (TempDir, Sandbox) {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("a.txt"), "isi a").expect("write");
    let sandbox = Sandbox::new(dir.path()).expect("sandbox").with_web(true);
    (dir, sandbox)
}

#[test]
fn parallel_batch_gate_allows_web_search_only_when_web_is_enabled() {
    let (_dir, sandbox) = workspace();
    let (_web_dir, web_sandbox) = web_enabled_workspace();
    let search = vec![(
        "s".to_owned(),
        "web_search".to_owned(),
        json!({"query":"q"}),
    )];
    let mixed = vec![
        (
            "r".to_owned(),
            "read_file".to_owned(),
            json!({"path":"a.txt"}),
        ),
        (
            "s".to_owned(),
            "web_search".to_owned(),
            json!({"query":"q"}),
        ),
    ];
    let unknown = vec![("x".to_owned(), "unknown".to_owned(), json!({}))];

    let fetch = vec![(
        "f".to_owned(),
        "web_fetch".to_owned(),
        json!({"url":"https://example.com"}),
    )];
    assert!(!can_parallelize_reads(&search, Some(&sandbox)));
    assert!(!can_parallelize_reads(&fetch, Some(&sandbox)));
    assert!(can_parallelize_reads(&search, Some(&web_sandbox)));
    assert!(can_parallelize_reads(&fetch, Some(&web_sandbox)));
    assert!(can_parallelize_reads(&mixed, Some(&web_sandbox)));
    assert!(!can_parallelize_reads(&unknown, Some(&web_sandbox)));
    assert!(!can_parallelize_reads(&search, None));
}

fn workspace() -> (TempDir, Sandbox) {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("a.txt"), "isi a").expect("write");
    let sandbox = Sandbox::new(dir.path()).expect("sandbox");
    (dir, sandbox)
}

fn run_collecting(
    provider: &dyn Provider,
    sandbox: &Sandbox,
) -> (Result<String, String>, Vec<(String, Value)>) {
    let mut events = Vec::new();
    let result = run(
        provider,
        Some(sandbox),
        "baca a.txt",
        Duration::from_secs(5),
        None,
        &mut |kind, data| {
            events.push((kind.to_owned(), data));
        },
        &mut |_| false,
    );
    (result, events)
}

#[test]
fn a_tool_call_runs_the_tool_and_feeds_the_result_back() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![
        Ok(call_reply("t1", "read_file", json!({ "path": "a.txt" }))),
        Ok(text_reply("Isinya: isi a.")),
    ]);
    let (result, events) = run_collecting(&provider, &sandbox);

    assert_eq!(result, Ok("Isinya: isi a.".to_owned()));
    let names: Vec<&str> = events.iter().map(|(kind, _)| kind.as_str()).collect();
    assert_eq!(
        names,
        vec!["chat.tool_call", "chat.tool_result", "chat.sources"]
    );
    assert_eq!(events[0].1["name"], "read_file");
    assert_eq!(events[0].1["input"]["path"], "a.txt");
    assert_eq!(events[1].1["ok"], true);
    assert_eq!(events[1].1["output"], "isi a");

    let seen = provider.seen.lock().expect("seen");
    assert_eq!(seen.len(), 2);
    let last = seen[1].last().expect("tool results turn");
    assert_eq!(last.role, "user");
    assert_eq!(
        last.blocks[0],
        Block::ToolResult {
            tool_use_id: "t1".to_owned(),
            content: "isi a".to_owned(),
            is_error: false,
        }
    );
}

#[test]
fn a_failing_tool_is_reported_as_an_error_result_not_a_turn_failure() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![
        Ok(call_reply(
            "t2",
            "read_file",
            json!({ "path": "../rahasia" }),
        )),
        Ok(text_reply("Maaf, file itu di luar folder kerja.")),
    ]);
    let (result, events) = run_collecting(&provider, &sandbox);

    assert!(result.is_ok(), "{result:?}");
    assert_eq!(events[1].1["ok"], false);
    let seen = provider.seen.lock().expect("seen");
    let Block::ToolResult { is_error, .. } = &seen[1].last().expect("results").blocks[0] else {
        panic!("expected a tool result");
    };
    assert!(is_error);
}

#[test]
fn a_turn_without_tools_is_a_plain_answer() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![Ok(text_reply("Halo."))]);
    let (result, events) = run_collecting(&provider, &sandbox);
    assert_eq!(result, Ok("Halo.".to_owned()));
    assert!(events.is_empty());
}

#[test]
fn an_endless_tool_loop_stops_at_the_round_limit() {
    let (_dir, sandbox) = workspace();
    let replies = (0..MAX_ROUNDS + 2)
        .map(|i| Ok(call_reply(&format!("t{i}"), "list_dir", json!({}))))
        .collect();
    let provider = Scripted::new(replies);
    let (result, _events) = run_collecting(&provider, &sandbox);
    assert_eq!(
        result,
        Err(format!("batas {MAX_ROUNDS} langkah tool tercapai"))
    );
    assert_eq!(provider.seen.lock().expect("seen").len(), MAX_ROUNDS);
}

#[test]
fn a_provider_failure_ends_the_turn_with_its_message() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![Err("kunci salah".to_owned())]);
    let (result, events) = run_collecting(&provider, &sandbox);
    assert!(result.expect_err("fails").contains("kunci salah"));
    assert!(events.is_empty());
}

#[test]
fn an_empty_answer_is_an_error() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![Ok(text_reply("   "))]);
    let (result, _events) = run_collecting(&provider, &sandbox);
    assert_eq!(result, Err("balasan model kosong".to_owned()));
}

#[test]
fn long_tool_output_is_previewed_but_the_model_gets_the_full_text() {
    let (dir, sandbox) = workspace();
    fs::write(
        dir.path().join("panjang.txt"),
        "y".repeat(PREVIEW_CHARS + 500),
    )
    .expect("write");
    let provider = Scripted::new(vec![
        Ok(call_reply(
            "t3",
            "read_file",
            json!({ "path": "panjang.txt" }),
        )),
        Ok(text_reply("ok")),
    ]);
    let (_result, events) = run_collecting(&provider, &sandbox);
    let preview = events[1].1["output"].as_str().expect("preview");
    assert!(preview.ends_with('…'));
    assert!(preview.chars().count() == PREVIEW_CHARS + 1);
    let seen = provider.seen.lock().expect("seen");
    let Block::ToolResult { content, .. } = &seen[1].last().expect("results").blocks[0] else {
        panic!("expected a tool result");
    };
    assert!(content.chars().count() > PREVIEW_CHARS);
}

#[test]
fn reasoning_is_reported_before_the_answer_and_not_mixed_into_it() {
    let (_dir, sandbox) = workspace();
    let thinking_then_answer = TurnReply {
        blocks: vec![
            Block::Thinking {
                text: "cukup jawab langsung".to_owned(),
                signature: "sig-2".to_owned(),
            },
            Block::Text("Halo.".to_owned()),
        ],
        stop_reason: "end_turn".to_owned(),
        input_tokens: None,
        output_tokens: None,
    };
    let provider = Scripted::new(vec![Ok(thinking_then_answer)]);
    let (result, events) = run_collecting(&provider, &sandbox);

    assert_eq!(result, Ok("Halo.".to_owned()));
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "chat.reasoning");
    assert_eq!(events[0].1["text"], "cukup jawab langsung");
}

/// Result of a turn: the outcome, the events emitted, and every approval the loop asked for.
type ApprovalRun = (Result<String, String>, Vec<(String, Value)>, Vec<Value>);

/// Runs a turn and records every approval the loop asked for. `answer` is the user's decision.
fn run_with_approval(provider: &dyn Provider, sandbox: &Sandbox, answer: bool) -> ApprovalRun {
    let mut events = Vec::new();
    let asked = std::cell::RefCell::new(Vec::new());
    let result = run(
        provider,
        Some(sandbox),
        "tulis nota",
        Duration::from_secs(5),
        None,
        &mut |kind, data| events.push((kind.to_owned(), data)),
        &mut |request| {
            asked.borrow_mut().push(request);
            answer
        },
    );
    (result, events, asked.into_inner())
}

#[test]
fn an_approved_write_runs_and_the_user_sees_what_was_asked() {
    let (dir, sandbox) = workspace();
    let provider = Scripted::new(vec![
        Ok(call_reply(
            "w1",
            "write_file",
            json!({ "path": "nota.txt", "content": "halo" }),
        )),
        Ok(text_reply("Sudah ditulis.")),
    ]);
    let (result, events, asked) = run_with_approval(&provider, &sandbox, true);

    assert_eq!(result, Ok("Sudah ditulis.".to_owned()));
    assert_eq!(
        fs::read_to_string(dir.path().join("nota.txt")).expect("file"),
        "halo"
    );
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["name"], "write_file");
    assert_eq!(asked[0]["call_id"], "w1");
    assert_eq!(asked[0]["summary"], "Tulis file nota.txt (4 byte)");
    let result_event = events
        .iter()
        .find(|(kind, _)| kind == "chat.tool_result")
        .expect("result event");
    assert_eq!(result_event.1["ok"], true);
}

#[test]
fn a_denied_write_never_touches_the_disk_and_the_model_is_told() {
    let (dir, sandbox) = workspace();
    let provider = Scripted::new(vec![
        Ok(call_reply(
            "w2",
            "write_file",
            json!({ "path": "nota.txt", "content": "halo" }),
        )),
        Ok(text_reply("Baik, tidak saya tulis.")),
    ]);
    let (result, events, asked) = run_with_approval(&provider, &sandbox, false);

    assert_eq!(result, Ok("Baik, tidak saya tulis.".to_owned()));
    assert!(!dir.path().join("nota.txt").exists());
    assert_eq!(asked.len(), 1);
    assert_eq!(events.last().expect("result event").1["ok"], false);
    let seen = provider.seen.lock().expect("seen");
    let Block::ToolResult {
        content, is_error, ..
    } = &seen[1].last().expect("results").blocks[0]
    else {
        panic!("expected a tool result");
    };
    assert!(is_error);
    assert_eq!(content, "ditolak pengguna");
}

#[test]
fn read_tools_never_ask_for_approval() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![
        Ok(call_reply("r1", "read_file", json!({ "path": "a.txt" }))),
        Ok(text_reply("ok")),
    ]);
    let (result, _events, asked) = run_with_approval(&provider, &sandbox, false);
    assert_eq!(result, Ok("ok".to_owned()));
    assert!(asked.is_empty(), "{asked:?}");
}

#[test]
fn a_plan_update_emits_the_checklist_without_approval() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![
        Ok(call_reply(
            "p1",
            "update_plan",
            json!({ "items": [
                { "text": "Baca file", "status": "done" },
                { "text": "Tulis ringkasan", "status": "in_progress" }
            ] }),
        )),
        Ok(text_reply("Selesai.")),
    ]);
    let (result, events) = run_collecting(&provider, &sandbox);

    assert_eq!(result, Ok("Selesai.".to_owned()));
    let names: Vec<&str> = events.iter().map(|(kind, _)| kind.as_str()).collect();
    assert_eq!(
        names,
        vec!["chat.tool_call", "chat.plan", "chat.tool_result"]
    );
    assert_eq!(events[1].1["items"][1]["status"], "in_progress");
    assert_eq!(events[2].1["ok"], true);
}

#[test]
fn an_invalid_queue_update_is_reported_and_emits_no_checklist() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![
        Ok(call_reply(
            "q1",
            "update_queue",
            json!({ "items": [{ "text": "x", "status": "maybe" }] }),
        )),
        Ok(text_reply("Coba lagi nanti.")),
    ]);
    let (_result, events) = run_collecting(&provider, &sandbox);

    let names: Vec<&str> = events.iter().map(|(kind, _)| kind.as_str()).collect();
    assert_eq!(names, vec!["chat.tool_call", "chat.tool_result"]);
    assert_eq!(events[1].1["ok"], false);
}

#[test]
fn a_reply_with_usage_emits_the_context_size_before_its_tool_calls() {
    let (_dir, sandbox) = workspace();
    let mut with_usage = call_reply("c1", "read_file", json!({ "path": "a.txt" }));
    with_usage.input_tokens = Some(120);
    with_usage.output_tokens = Some(7);
    let provider = Scripted::new(vec![Ok(with_usage), Ok(text_reply("Selesai."))]);
    let (_result, events) = run_collecting(&provider, &sandbox);

    let names: Vec<&str> = events.iter().map(|(kind, _)| kind.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "chat.context",
            "chat.tool_call",
            "chat.tool_result",
            "chat.sources"
        ]
    );
    assert_eq!(events[0].1["input_tokens"], 120);
    assert_eq!(events[0].1["output_tokens"], 7);
}

#[test]
fn a_reply_without_usage_emits_no_context_event() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![Ok(text_reply("Halo."))]);
    let (_result, events) = run_collecting(&provider, &sandbox);
    assert!(events.iter().all(|(kind, _)| kind != "chat.context"));
}

#[test]
fn a_read_names_its_source_once_and_a_write_names_the_changed_file() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![
        Ok(call_reply("r1", "read_file", json!({ "path": "a.txt" }))),
        Ok(call_reply("r2", "read_file", json!({ "path": "a.txt" }))),
        Ok(call_reply(
            "w1",
            "write_file",
            json!({ "path": "nota.txt", "content": "halo" }),
        )),
        Ok(text_reply("Selesai.")),
    ]);
    let mut events = Vec::new();
    let result = run(
        &provider,
        Some(&sandbox),
        "baca lalu tulis",
        Duration::from_secs(5),
        None,
        &mut |kind, data| events.push((kind.to_owned(), data)),
        &mut |_| true,
    );

    assert_eq!(result, Ok("Selesai.".to_owned()));
    let sources: Vec<&Value> = events
        .iter()
        .filter(|(k, _)| k == "chat.sources")
        .map(|(_, d)| d)
        .collect();
    assert_eq!(
        sources.len(),
        1,
        "a repeated read must not repeat the source"
    );
    assert_eq!(sources[0]["items"], json!(["a.txt"]));
    let changes: Vec<&Value> = events
        .iter()
        .filter(|(k, _)| k == "chat.file_changes")
        .map(|(_, d)| d)
        .collect();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0]["items"], json!(["nota.txt"]));
}

#[test]
fn a_failed_read_names_no_source() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![
        Ok(call_reply(
            "r1",
            "read_file",
            json!({ "path": "tidak-ada.txt" }),
        )),
        Ok(text_reply("Tidak ada.")),
    ]);
    let (_result, events) = run_collecting(&provider, &sandbox);
    assert!(events.iter().all(|(kind, _)| kind != "chat.sources"));
}

#[test]
fn a_long_terminal_preview_keeps_its_end_where_the_summary_is() {
    let long = format!("{}\ntest result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.1s", "x".repeat(10_000));
    let preview = preview_tail(&long);
    assert!(preview.chars().count() < long.chars().count());
    assert!(
        preview.ends_with("finished in 0.1s"),
        "summary cut: {preview}"
    );
    assert!(preview.starts_with("xxx"));
}

#[test]
fn a_short_terminal_output_is_shown_whole() {
    assert_eq!(preview_tail("halo"), "halo");
}

#[test]
fn a_write_keeps_the_bytes_it_replaced_once_per_path() {
    let (dir, sandbox) = workspace();
    let provider = Scripted::new(vec![
        Ok(call_reply(
            "w1",
            "write_file",
            json!({ "path": "a.txt", "content": "satu" }),
        )),
        Ok(call_reply(
            "w2",
            "write_file",
            json!({ "path": "a.txt", "content": "dua" }),
        )),
        Ok(text_reply("Selesai.")),
    ]);
    let mut snapshots = Vec::new();
    let result = run_with_snapshots(
        &provider,
        Some(&sandbox),
        "tulis",
        Duration::from_secs(5),
        None,
        &mut |_, _| {},
        &mut |_| true,
        &mut snapshots,
        None,
    );

    assert_eq!(result, Ok("Selesai.".to_owned()));
    assert_eq!(
        fs::read_to_string(dir.path().join("a.txt")).expect("read"),
        "dua"
    );
    assert_eq!(
        snapshots.len(),
        1,
        "a second write to the same path must not add a snapshot"
    );
    assert_eq!(snapshots[0].previous.as_deref(), Some(b"isi a".as_slice()));
}

#[test]
fn personality_is_added_after_the_base_instructions() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![Ok(text_reply("Baik."))]);
    let result = run_with_personality(
        &provider,
        Some(&sandbox),
        "halo",
        Duration::from_secs(5),
        None,
        &mut |_, _| {},
        &mut |_| true,
        Some("Gaya dan peran tambahan dari pengguna: Jawab singkat dan ramah."),
    );
    assert_eq!(result, Ok("Baik.".to_owned()));
    let seen = provider.seen.lock().expect("seen");
    let system = system_text_of(&seen[0][0]);
    assert!(
        system.starts_with("Anda asisten di aplikasi Plaesy."),
        "base instructions must stay first"
    );
    assert!(system.ends_with("Gaya dan peran tambahan dari pengguna: Jawab singkat dan ramah."));
}

#[test]
fn blank_personality_leaves_the_system_message_unchanged() {
    let (_dir, sandbox) = workspace();
    let provider = Scripted::new(vec![Ok(text_reply("Baik."))]);
    let _ = run_with_personality(
        &provider,
        Some(&sandbox),
        "halo",
        Duration::from_secs(5),
        None,
        &mut |_, _| {},
        &mut |_| true,
        Some("   "),
    );
    let seen = provider.seen.lock().expect("seen");
    assert!(!system_text_of(&seen[0][0]).contains("Gaya dan peran"));
}

/// Teks pertama dari pesan sistem.
fn system_text_of(message: &TurnMessage) -> String {
    message
        .blocks
        .iter()
        .find_map(|block| match block {
            Block::Text(text) => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

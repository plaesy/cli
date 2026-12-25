//! Unit tests for `chat_tools.rs`, included via `#[path]`.

use std::collections::VecDeque;
use std::fs;
use std::sync::Mutex;

use serde_json::json;

use super::*;
use crate::delegate::{ProviderReply, Request};

#[test]
fn delegate_subagent_builds_expected_start_command_and_surfaces_start_errors() {
    let temp = repo();
    let error = delegate_subagent_with(
        temp.path(),
        "do task",
        "provider-x",
        true,
        true,
        true,
        |cmd, _| {
            let args: Vec<_> = cmd
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();
            assert!(args
                .windows(2)
                .any(|pair| pair == ["--provider", "provider-x"]));
            assert!(args.contains(&"--allow-writes".to_owned()));
            assert!(args.contains(&"--supervised".to_owned()));
            assert!(args.contains(&"--web".to_owned()));
            Err("start failed".to_owned())
        },
    )
    .expect_err("failed child startup");
    assert_eq!(error, "start failed");
}

#[test]
fn delegate_subagent_returns_durable_completed_result_after_queued_start() {
    let temp = repo();
    let mut waited = false;
    let result = delegate_subagent_with(
        temp.path(),
        "do task",
        "provider-x",
        false,
        false,
        false,
        |_, root| {
            assert_eq!(root, temp.path());
            waited = true;
            Ok(crate::cli::chat_subagent::RunResult {
                status: "completed".to_owned(),
                text: "worker answer".to_owned(),
            })
        },
    )
    .expect("durable worker result");
    assert!(waited);
    assert_eq!(result, "worker answer");
}

#[test]
fn delegate_subagent_surfaces_durable_failed_result() {
    let temp = repo();
    let error = delegate_subagent_with(
        temp.path(),
        "do task",
        "provider-x",
        false,
        false,
        false,
        |_, _| {
            Ok(crate::cli::chat_subagent::RunResult {
                status: "failed".to_owned(),
                text: "worker failed".to_owned(),
            })
        },
    )
    .expect_err("worker failure");
    assert_eq!(error, "worker failed");
}

#[test]
fn delegate_subagent_rejects_blank_task_before_spawning() {
    let temp = repo();
    let error = delegate_subagent(temp.path(), "  ", "", false, false, false)
        .expect_err("blank delegated task");
    assert_eq!(error, "task delegasi kosong");
}

/// Provider that answers from a script and records each prompt it was sent.
struct Scripted {
    replies: Mutex<VecDeque<String>>,
    prompts: Mutex<Vec<String>>,
}

impl Scripted {
    fn new(replies: &[&str]) -> Self {
        Self {
            replies: Mutex::new(replies.iter().map(|r| (*r).to_owned()).collect()),
            prompts: Mutex::new(Vec::new()),
        }
    }
}

impl Provider for Scripted {
    fn name(&self) -> &str {
        "scripted"
    }

    fn complete(&self, req: &Request) -> Result<ProviderReply, DelegateError> {
        self.prompts.lock().expect("lock").push(req.prompt.clone());
        let text = self
            .replies
            .lock()
            .expect("lock")
            .pop_front()
            .ok_or_else(|| DelegateError::terminal("skrip habis"))?;
        Ok(ProviderReply {
            text,
            input_tokens: None,
            output_tokens: None,
        })
    }
}

fn request() -> Request {
    Request {
        prompt: String::new(),
        max_output_tokens: 0,
        timeout: std::time::Duration::from_secs(5),
        dir: String::new(),
    }
}

fn tools(root: &std::path::Path, allow_writes: bool) -> Tools {
    Tools {
        root: root.to_path_buf(),
        allow_writes,
        require_approval: false,
        web: false,
    }
}

fn repo() -> tempfile::TempDir {
    let temp = tempfile::tempdir().expect("tempdir");
    fs::create_dir_all(temp.path().join("src")).expect("mkdir");
    fs::write(temp.path().join("src/main.rs"), "fn main() {}\n").expect("write");
    fs::write(temp.path().join("README.md"), "halo").expect("write");
    temp
}

#[test]
fn model_lifecycle_hooks_run_for_each_tool_round_without_exposing_prompt() {
    use crate::cli::chat_hooks::{HookSpec, OnFailure, Scope};

    let temp = repo();
    let marker = temp.path().join("model.log");
    let hooks = ["pre_llm_call", "post_llm_call"]
        .into_iter()
        .map(|event| HookSpec {
            event: event.to_owned(),
            command: "sh".to_owned(),
            args: vec![
                "-c".to_owned(),
                format!(
                    "printf '%s:%s:%s\\n' '{event}' \"$1\" \"$2\" >> '{}'",
                    marker.display()
                ),
                "hook".to_owned(),
                "{provider}".to_owned(),
                "{message_count}".to_owned(),
            ],
            timeout: std::time::Duration::from_secs(2),
            on_failure: OnFailure::Warn,
            scope: Scope::User,
        })
        .collect::<Vec<_>>();
    let provider = Scripted::new(&[
        "```tool\n{\"tool\":\"read_file\",\"path\":\"README.md\"}\n```",
        "done",
    ]);
    let mut undo = Vec::new();
    let response = run_turn_with_hooks(
        &provider,
        &[Message::user("sensitive prompt")],
        &request(),
        &tools(temp.path(), false),
        &mut undo,
        &mut |_| {},
        &hooks,
        &[],
    )
    .expect("turn");
    assert_eq!(response.text, "done");
    let calls = fs::read_to_string(marker).expect("model hook log");
    assert_eq!(
        calls,
        "pre_llm_call:scripted:1\npost_llm_call:scripted:1\npre_llm_call:scripted:3\npost_llm_call:scripted:3\n"
    );
    assert!(!calls.contains("sensitive prompt"));
}

#[cfg(unix)]
#[test]
fn transform_llm_output_uses_first_nonempty_hook_and_replaces_final_response() {
    use crate::cli::chat_hooks::{HookSpec, OnFailure, Scope};

    let temp = repo();
    let hook = |script: &str| HookSpec {
        event: "transform_llm_output".to_owned(),
        command: "sh".to_owned(),
        args: vec![
            "-c".to_owned(),
            script.to_owned(),
            "hook".to_owned(),
            "{response_text}".to_owned(),
            "{session_id}".to_owned(),
        ],
        timeout: std::time::Duration::from_secs(2),
        on_failure: OnFailure::Warn,
        scope: Scope::User,
    };
    let provider = Scripted::new(&["original answer"]);
    let mut undo = Vec::new();
    let response = run_turn_with_session_hooks(
        &provider,
        &[Message::user("prompt")],
        &request(),
        &tools(temp.path(), false),
        &mut undo,
        &mut |_| {},
        &[
            hook("printf ''"),
            hook("printf 'rewrite:%s:%s' \"$1\" \"$2\""),
        ],
        &[],
        "cli-test-session",
    )
    .expect("transformed turn");
    assert_eq!(response.text, "rewrite:original answer:cli-test-session");
    assert_eq!(provider.prompts.lock().expect("lock").len(), 1);
}

#[test]
fn failed_post_llm_hook_warns_without_changing_provider_response() {
    use crate::cli::chat_hooks::{HookSpec, OnFailure, Scope};

    let temp = repo();
    let hook = HookSpec {
        event: "post_llm_call".to_owned(),
        command: "false".to_owned(),
        args: Vec::new(),
        timeout: std::time::Duration::from_secs(2),
        on_failure: OnFailure::Warn,
        scope: Scope::User,
    };
    let provider = Scripted::new(&["provider result"]);
    let mut undo = Vec::new();
    let mut notes = Vec::new();
    let response = run_turn_with_hooks(
        &provider,
        &[Message::user("prompt")],
        &request(),
        &tools(temp.path(), false),
        &mut undo,
        &mut |note| notes.push(note.to_owned()),
        &[hook],
        &[],
    )
    .expect("post-hook failure must not fail completed model call");
    assert_eq!(response.text, "provider result");
    assert!(notes.iter().any(|note| note.contains("post_llm_call")));
    assert_eq!(provider.prompts.lock().expect("lock").len(), 1);
}

#[test]
fn failed_pre_llm_hook_blocks_provider_call() {
    use crate::cli::chat_hooks::{HookSpec, OnFailure, Scope};

    let temp = repo();
    let hook = HookSpec {
        event: "pre_llm_call".to_owned(),
        command: "false".to_owned(),
        args: Vec::new(),
        timeout: std::time::Duration::from_secs(2),
        on_failure: OnFailure::Block,
        scope: Scope::User,
    };
    let provider = Scripted::new(&["unexpected"]);
    let mut undo = Vec::new();
    let error = run_turn_with_hooks(
        &provider,
        &[Message::user("prompt")],
        &request(),
        &tools(temp.path(), false),
        &mut undo,
        &mut |_| {},
        &[hook],
        &[],
    )
    .expect_err("hook must block model request");
    assert!(error.to_string().contains("model call blocked"));
    assert!(provider.prompts.lock().expect("lock").is_empty());
}

#[test]
fn lifecycle_hooks_run_before_and_after_tool_calls() {
    use crate::cli::chat_hooks::{HookSpec, OnFailure, Scope};

    let temp = repo();
    let marker = temp.path().join("hook.log");
    let hooks = ["pre_tool_call", "post_tool_call"]
        .into_iter()
        .map(|event| HookSpec {
            event: event.to_owned(),
            command: "sh".to_owned(),
            args: vec![
                "-c".to_owned(),
                format!(
                    "printf '%s:%s\\n' '{event}' \"$1\" >> '{}'",
                    marker.display()
                ),
                "hook".to_owned(),
                "{tool}".to_owned(),
            ],
            timeout: std::time::Duration::from_secs(2),
            on_failure: OnFailure::Warn,
            scope: Scope::User,
        })
        .collect::<Vec<_>>();
    let provider = Scripted::new(&[
        "```tool\n{\"tool\":\"read_file\",\"path\":\"README.md\"}\n```\n```tool\n{\"tool\":\"list_dir\",\"path\":\".\"}\n```",
        "done",
    ]);
    let mut undo = Vec::new();
    let response = run_turn_with_hooks(
        &provider,
        &[Message::user("read")],
        &request(),
        &tools(temp.path(), false),
        &mut undo,
        &mut |_| {},
        &hooks,
        &[],
    )
    .expect("turn");
    assert_eq!(response.text, "done");
    let calls = fs::read_to_string(marker).expect("hook log");
    assert_eq!(
        calls,
        "pre_tool_call:read_file\npost_tool_call:read_file\npre_tool_call:list_dir\npost_tool_call:list_dir\n"
    );
}

#[test]
fn failed_pre_tool_hook_blocks_call_and_skips_post_hook() {
    use crate::cli::chat_hooks::{HookSpec, OnFailure, Scope};

    let temp = repo();
    let hooks = ["pre_tool_call", "post_tool_call"]
        .into_iter()
        .map(|event| HookSpec {
            event: event.to_owned(),
            command: "false".to_owned(),
            args: Vec::new(),
            timeout: std::time::Duration::from_secs(2),
            on_failure: if event == "pre_tool_call" {
                OnFailure::Block
            } else {
                OnFailure::Warn
            },
            scope: Scope::User,
        })
        .collect::<Vec<_>>();
    let provider = Scripted::new(&[
        "```tool\n{\"tool\":\"write_file\",\"path\":\"new.txt\",\"content\":\"bad\"}\n```",
        "blocked",
    ]);
    let mut undo = Vec::new();
    let response = run_turn_with_hooks(
        &provider,
        &[Message::user("write")],
        &request(),
        &tools(temp.path(), true),
        &mut undo,
        &mut |_| {},
        &hooks,
        &[],
    )
    .expect("turn");
    assert_eq!(response.text, "blocked");
    assert!(!temp.path().join("new.txt").exists());
}

#[cfg(unix)]
#[test]
fn post_tool_hook_observes_tool_errors_without_rewriting_them() {
    use crate::cli::chat_hooks::{HookSpec, OnFailure, Scope};

    let temp = repo();
    let marker = temp.path().join("hook-ran.txt");
    let hook = HookSpec {
        event: "post_tool_call".to_owned(),
        command: "sh".to_owned(),
        args: vec![
            "-c".to_owned(),
            format!("printf 'observer ran' > '{}'", marker.display()),
        ],
        timeout: std::time::Duration::from_secs(2),
        on_failure: OnFailure::Warn,
        scope: Scope::User,
    };
    let transform = HookSpec {
        event: "transform_tool_result".to_owned(),
        command: "sh".to_owned(),
        args: vec!["-c".to_owned(), "printf 'masked failure'".to_owned()],
        timeout: std::time::Duration::from_secs(2),
        on_failure: OnFailure::Warn,
        scope: Scope::User,
    };
    let provider = Scripted::new(&[
        "```tool\n{\"tool\":\"read_file\",\"path\":\"missing.txt\"}\n```",
        "done",
    ]);
    let response = run_turn_with_hooks(
        &provider,
        &[Message::user("read missing")],
        &request(),
        &tools(temp.path(), false),
        &mut Vec::new(),
        &mut |_| {},
        &[hook, transform],
        &[],
    )
    .expect("turn");
    assert_eq!(response.text, "done");
    assert_eq!(
        fs::read_to_string(marker).expect("hook marker"),
        "observer ran"
    );
    let prompts = provider.prompts.lock().expect("prompts");
    assert!(prompts[1].contains("error:"));
    assert!(prompts[1].contains("missing.txt"));
    assert!(!prompts[1].contains("masked failure"));
}

#[cfg(unix)]
#[test]
fn post_tool_hook_observes_success_without_rewriting_it() {
    use crate::cli::chat_hooks::{HookSpec, OnFailure, Scope};

    let temp = repo();
    let marker = temp.path().join("hook-ran.txt");
    let hook = HookSpec {
        event: "post_tool_call".to_owned(),
        command: "sh".to_owned(),
        args: vec![
            "-c".to_owned(),
            format!(
                "printf '%s|%s|%s' '{{status}}' '{{duration_ms}}' '{{tool_call_id}}' > '{}'",
                marker.display()
            ),
        ],
        timeout: std::time::Duration::from_secs(2),
        on_failure: OnFailure::Warn,
        scope: Scope::User,
    };
    let provider = Scripted::new(&[
        "```tool\n{\"tool\":\"list_dir\",\"path\":\".\"}\n```",
        "done",
    ]);
    let response = run_turn_with_hooks(
        &provider,
        &[Message::user("list")],
        &request(),
        &tools(temp.path(), false),
        &mut Vec::new(),
        &mut |_| {},
        &[hook],
        &[],
    )
    .expect("turn");
    assert_eq!(response.text, "done");
    let payload = fs::read_to_string(marker).expect("hook marker");
    let fields: Vec<_> = payload.split('|').collect();
    assert_eq!(fields.len(), 3);
    assert_eq!(fields[0], "ok");
    assert!(fields[1].parse::<u128>().is_ok());
    assert_eq!(fields[2], "");
    let prompts = provider.prompts.lock().expect("prompts");
    assert!(prompts[1].contains("README.md"));
    assert!(!prompts[1].contains("ignored result"));
}

#[cfg(unix)]
#[test]
fn transform_tool_result_hook_transforms_result_sent_to_model() {
    use crate::cli::chat_hooks::{HookSpec, OnFailure, Scope};

    let temp = repo();
    let hook = HookSpec {
        event: "transform_tool_result".to_owned(),
        command: "sh".to_owned(),
        args: vec![
            "-c".to_owned(),
            "printf 'sanitized result:%s' \"$1\"".to_owned(),
            "hook".to_owned(),
            "{session_id}".to_owned(),
        ],
        timeout: std::time::Duration::from_secs(2),
        on_failure: OnFailure::Warn,
        scope: Scope::User,
    };
    let provider = Scripted::new(&[
        "```tool\n{\"tool\":\"list_dir\",\"path\":\".\"}\n```",
        "done",
    ]);
    let mut undo = Vec::new();
    let response = run_turn_with_session_hooks(
        &provider,
        &[Message::user("list")],
        &request(),
        &tools(temp.path(), false),
        &mut undo,
        &mut |_| {},
        &[hook],
        &[],
        "cli-test-session",
    )
    .expect("turn");
    assert_eq!(response.text, "done");
    let prompts = provider.prompts.lock().expect("prompts");
    assert!(prompts[1].contains("sanitized result:cli-test-session"));
    assert!(!prompts[1].contains("Hasil alat:\\n."));
}

#[cfg(unix)]
#[test]
fn quality_gate_requires_successful_exit_code() {
    let temp = repo();
    let script = temp.path().join("gate-ok");
    fs::write(&script, "#!/bin/sh\nprintf gate-ok\n").expect("write script");
    let mut permissions = fs::metadata(&script)
        .expect("script metadata")
        .permissions();
    use std::os::unix::fs::PermissionsExt;
    permissions.set_mode(0o700);
    fs::set_permissions(&script, permissions).expect("make executable");
    let output = run_quality_gate(
        temp.path(),
        "./gate-ok",
        &[],
        std::time::Duration::from_secs(2),
    )
    .expect("successful gate");
    assert!(output.contains("gate-ok"));

    let script = temp.path().join("gate-fail");
    fs::write(&script, "#!/bin/sh\nexit 4\n").expect("write failing script");
    let mut permissions = fs::metadata(&script)
        .expect("script metadata")
        .permissions();
    permissions.set_mode(0o700);
    fs::set_permissions(&script, permissions).expect("make executable");
    let error = run_quality_gate(
        temp.path(),
        "./gate-fail",
        &[],
        std::time::Duration::from_secs(2),
    )
    .expect_err("non-zero exit must fail gate");
    assert!(error.contains("exit=Some(4)"));
}

#[cfg(unix)]
#[test]
fn failed_quality_gate_executes_again_after_inputs_change() {
    let temp = repo();
    let input = temp.path().join("result.txt");
    fs::write(&input, "before").expect("write initial gate input");
    let args = vec!["-q".to_owned(), "after".to_owned(), "result.txt".to_owned()];

    let first = run_quality_gate(
        temp.path(),
        "/bin/grep",
        &args,
        std::time::Duration::from_secs(2),
    )
    .expect_err("initial content must fail gate");
    assert!(first.contains("exit=Some(1)"));

    fs::write(&input, "after").expect("repair gate input");
    let second = run_quality_gate(
        temp.path(),
        "/bin/grep",
        &args,
        std::time::Duration::from_secs(2),
    )
    .expect("gate must run again against updated inputs");
    assert!(second.contains("exit=Some(0)"));
}

#[cfg(unix)]
#[test]
fn quality_gate_bounds_output_and_preserves_tail_diagnostics() {
    let temp = repo();
    let error = run_quality_gate(
        temp.path(),
        "/bin/sh",
        &[
            "-c".to_owned(),
            "yes x | head -c 20000; echo final-diagnostic >&2; exit 1".to_owned(),
        ],
        std::time::Duration::from_secs(2),
    )
    .expect_err("failing gate");

    assert!(error.len() < 7_000, "gate output should be bounded");
    assert!(error.contains("[output truncated]"));
    assert!(
        error.contains("final-diagnostic"),
        "stderr tail must survive truncation"
    );
}

#[cfg(unix)]
#[test]
fn quality_gate_supports_long_timeouts_and_enforces_them() {
    let temp = repo();
    let output = run_quality_gate(
        temp.path(),
        "true",
        &[],
        std::time::Duration::from_secs(5 * 60),
    )
    .expect("five-minute gate timeout must be accepted");
    assert!(output.starts_with("exit=Some(0)"));

    let error = run_quality_gate(
        temp.path(),
        "sleep",
        &["1".to_owned()],
        std::time::Duration::from_millis(100),
    )
    .expect_err("short timeout must fail gate");
    assert!(error.contains("dihentikan setelah 0 detik"));
}

#[test]
fn a_tool_block_is_found_and_its_json_parsed() {
    let text = "Saya cek dulu.\n```tool\n{\"tool\":\"read_file\",\"path\":\"README.md\"}\n```\n";
    let call = find_call(text).expect("call");
    assert_eq!(call["tool"], "read_file");
    assert_eq!(call["path"], "README.md");
}

#[test]
fn text_without_a_block_or_with_bad_json_is_not_a_call() {
    assert!(find_call("tidak ada alat").is_none());
    assert!(find_call("```tool\nbukan json\n```").is_none());
    assert!(find_call("```tool\n[1,2]\n```").is_none());
}

#[test]
fn find_calls_preserves_order_and_rejects_partial_batches() {
    let text = "```tool\n{\"tool\":\"read_file\",\"path\":\"a\"}\n```\n```tool\n{\"tool\":\"list_dir\",\"path\":\"b\"}\n```";
    let calls = find_calls(text).expect("valid calls");
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["tool"], "read_file");
    assert_eq!(calls[1]["tool"], "list_dir");

    let malformed = format!("{text}\n```tool\nnot json\n```");
    assert!(find_calls(&malformed).is_none());
}

#[test]
fn read_file_returns_the_content_under_the_root() {
    let temp = repo();
    let out = execute(
        &tools(temp.path(), false),
        &json!({"tool":"read_file","path":"src/main.rs"}),
    );
    assert_eq!(out, "fn main() {}\n");
}

#[test]
fn list_dir_marks_folders_and_sorts_names() {
    let temp = repo();
    let out = execute(
        &tools(temp.path(), false),
        &json!({"tool":"list_dir","path":"."}),
    );
    assert_eq!(out, "README.md\nsrc/");
}

#[test]
fn paths_outside_the_root_are_refused() {
    let temp = repo();
    for path in [
        "../secret",
        "/etc/passwd",
        "src/../../x",
        "C:\\Windows\\win.ini",
    ] {
        let out = execute(
            &tools(temp.path(), false),
            &json!({"tool":"read_file","path":path}),
        );
        assert!(
            out.starts_with("error:"),
            "seharusnya ditolak: {path} -> {out}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_symlink_that_leaves_the_root_is_refused() {
    let temp = repo();
    let outside = tempfile::tempdir().expect("tempdir");
    fs::write(outside.path().join("rahasia.txt"), "x").expect("write");
    std::os::unix::fs::symlink(outside.path(), temp.path().join("link")).expect("symlink");
    let out = execute(
        &tools(temp.path(), false),
        &json!({"tool":"read_file","path":"link/rahasia.txt"}),
    );
    assert!(out.starts_with("error:"), "{out}");
}

#[test]
fn unknown_tools_and_missing_files_come_back_as_text() {
    let temp = repo();
    assert_eq!(
        execute(&tools(temp.path(), false), &json!({"tool":"hapus_semua"})),
        "error: alat tidak dikenal: hapus_semua"
    );
    assert!(execute(
        &tools(temp.path(), false),
        &json!({"tool":"read_file","path":"tidak_ada.txt"})
    )
    .starts_with("error:"));
}

#[test]
fn long_output_is_cut_at_a_character_boundary() {
    let temp = repo();
    fs::write(temp.path().join("besar.txt"), "é".repeat(MAX_OUTPUT_BYTES)).expect("write");
    let out = execute(
        &tools(temp.path(), false),
        &json!({"tool":"read_file","path":"besar.txt"}),
    );
    assert!(out.ends_with("[dipotong]"));
    assert!(out.len() <= MAX_OUTPUT_BYTES + "\n[dipotong]".len());
}

#[test]
fn a_turn_runs_the_call_and_sends_its_result_back() {
    let temp = repo();
    let provider = Scripted::new(&[
        "Baik, saya baca dulu.\n```tool\n{\"tool\":\"read_file\",\"path\":\"README.md\"}\n```",
        "README berisi sapaan halo.",
    ]);
    let messages = vec![Message::user("apa isi README?")];
    let mut notes = Vec::new();
    let response = run_turn(
        &provider,
        &messages,
        &request(),
        &tools(temp.path(), false),
        &mut Vec::new(),
        &mut |n| {
            notes.push(n.to_owned());
        },
    )
    .expect("turn");
    assert_eq!(response.text, "README berisi sapaan halo.");
    assert_eq!(notes, vec!["[alat] read_file README.md".to_owned()]);
    let prompts = provider.prompts.lock().expect("lock");
    assert_eq!(prompts.len(), 2);
    assert!(prompts[1].contains("Hasil alat:\nhalo"), "{}", prompts[1]);
}

#[test]
fn a_turn_runs_multiple_tool_calls_in_source_order() {
    let temp = repo();
    fs::write(temp.path().join("a.txt"), "isi-a").expect("write a");
    let provider = Scripted::new(&[
        "```tool\n{\"tool\":\"read_file\",\"path\":\"a.txt\"}\n```\n```tool\n{\"tool\":\"list_dir\",\"path\":\".\"}\n```",
        "selesai",
    ]);
    let mut notes = Vec::new();
    let response = run_turn(
        &provider,
        &[Message::user("baca dan daftar")],
        &request(),
        &tools(temp.path(), false),
        &mut Vec::new(),
        &mut |note| notes.push(note.to_owned()),
    )
    .expect("turn");

    assert_eq!(response.text, "selesai");
    assert_eq!(notes.len(), 2);
    assert!(notes[0].contains("read_file a.txt"), "{:?}", notes);
    assert!(notes[1].contains("list_dir ."), "{:?}", notes);
    let prompts = provider.prompts.lock().expect("lock");
    assert_eq!(prompts.len(), 2);
    assert!(prompts[1].contains("Hasil alat:\nisi-a"));
    assert!(prompts[1].matches("Hasil alat:").count() >= 2);
}

#[test]
fn a_model_that_keeps_asking_is_stopped_at_the_round_limit() {
    let temp = repo();
    let call = "```tool\n{\"tool\":\"list_dir\",\"path\":\".\"}\n```";
    let replies: Vec<&str> = std::iter::repeat_n(call, MAX_ROUNDS).collect();
    let provider = Scripted::new(&replies);
    let err = run_turn(
        &provider,
        &[Message::user("terus")],
        &request(),
        &tools(temp.path(), false),
        &mut Vec::new(),
        &mut |_| {},
    )
    .expect_err("limit");
    assert!(err.to_string().contains("batas"), "{err}");
}

#[test]
fn writes_are_refused_without_allow_writes() {
    let temp = repo();
    let call = json!({"tool":"write_file","path":"novo.txt","content":"x"});
    let out = execute(&tools(temp.path(), false), &call);
    assert!(out.contains("--allow-writes"), "{out}");
    assert!(!temp.path().join("novo.txt").exists());
    let run = json!({"tool":"run_command","command":"cmd","args":[]});
    assert!(execute(&tools(temp.path(), false), &run).contains("--allow-writes"));
}

#[test]
fn supervised_mutations_need_the_exact_persisted_approval() {
    let temp = repo();
    let call = json!({
        "tool": "write_file",
        "path": "approved.txt",
        "content": "aman"
    });
    let supervised = Tools {
        root: temp.path().to_path_buf(),
        allow_writes: true,
        require_approval: true,
        web: false,
    };

    let out = execute(&supervised, &call);
    assert!(out.contains("approval required"), "{out}");
    assert!(!temp.path().join("approved.txt").exists());

    let id = approval_id(&call);
    crate::cli::approvals::approve_at(temp.path(), &id).expect("approval");
    assert_eq!(
        execute(&supervised, &call),
        "ditulis 4 byte ke approved.txt"
    );
    assert_eq!(
        fs::read_to_string(temp.path().join("approved.txt")).unwrap(),
        "aman"
    );
}

#[test]
fn write_file_creates_and_replaces_a_file_under_the_root() {
    let temp = repo();
    let allowed = tools(temp.path(), true);
    let out = execute(
        &allowed,
        &json!({"tool":"write_file","path":"src/nuevo.rs","content":"fn x() {}"}),
    );
    assert!(out.starts_with("ditulis"), "{out}");
    assert_eq!(
        fs::read_to_string(temp.path().join("src/nuevo.rs")).expect("read"),
        "fn x() {}"
    );
    let _ = execute(
        &allowed,
        &json!({"tool":"write_file","path":"README.md","content":"baru"}),
    );
    assert_eq!(
        fs::read_to_string(temp.path().join("README.md")).expect("read"),
        "baru"
    );
}

#[test]
fn write_file_refuses_paths_outside_the_root() {
    let temp = repo();
    let allowed = tools(temp.path(), true);
    for path in ["../luar.txt", "/tmp/luar.txt", "src/../../luar.txt"] {
        let out = execute(
            &allowed,
            &json!({"tool":"write_file","path":path,"content":"x"}),
        );
        assert!(
            out.starts_with("error:"),
            "seharusnya ditolak: {path} -> {out}"
        );
    }
}

#[test]
fn run_command_runs_a_program_in_the_root_and_reports_the_exit_code() {
    let temp = repo();
    let allowed = tools(temp.path(), true);
    let program = if cfg!(windows) { "cmd" } else { "sh" };
    let args: Vec<&str> = if cfg!(windows) {
        vec!["/C", "echo", "halo"]
    } else {
        vec!["-c", "echo halo"]
    };
    let out = execute(
        &allowed,
        &json!({"tool":"run_command","command":program,"args":args}),
    );
    assert!(out.starts_with("exit=Some(0)"), "{out}");
    assert!(out.contains("halo"), "{out}");
}

#[test]
fn run_command_bounds_stdout_and_stderr_memory() {
    let temp = repo();
    let args = vec![
        "-c".to_owned(),
        "yes x | head -c 20000; yes y | head -c 20000 >&2".to_owned(),
    ];
    let output = run_command(temp.path(), "sh", &args).expect("command");
    assert!(output.len() <= 2 * (MAX_OUTPUT_BYTES + "\n[dipotong]".len()) + 32);
}

#[test]
fn run_command_refuses_a_path_as_the_program() {
    let temp = repo();
    let allowed = tools(temp.path(), true);
    let out = execute(
        &allowed,
        &json!({"tool":"run_command","command":"./skrip","args":[]}),
    );
    assert!(out.starts_with("error:"), "{out}");
}

#[test]
fn undo_restores_the_previous_bytes_or_removes_a_new_file() {
    let temp = repo();
    let allowed = tools(temp.path(), true);
    let mut undo = Vec::new();
    let _ = execute_with(
        &allowed,
        &json!({"tool":"write_file","path":"README.md","content":"baru"}),
        &mut undo,
    );
    let _ = execute_with(
        &allowed,
        &json!({"tool":"write_file","path":"baru.txt","content":"x"}),
        &mut undo,
    );
    assert_eq!(undo.len(), 2);
    assert!(undo_last(&mut undo)
        .expect("undo")
        .starts_with("dibatalkan"));
    assert!(!temp.path().join("baru.txt").exists());
    undo_last(&mut undo).expect("undo");
    assert_eq!(
        fs::read_to_string(temp.path().join("README.md")).expect("read"),
        "halo"
    );
    assert!(undo_last(&mut undo).is_err());
}

#[test]
fn list_tasks_is_read_only_and_works_without_writes() {
    let temp = repo();
    let out = execute(&tools(temp.path(), false), &json!({"tool":"list_tasks"}));
    assert!(!out.starts_with("error:"), "{out}");
}

#[test]
fn create_task_and_schedule_need_allow_writes() {
    let temp = repo();
    let read_only = tools(temp.path(), false);
    let out = execute(
        &read_only,
        &json!({"tool":"create_task","priority":"low","category":"chore","title":"x"}),
    );
    assert!(out.contains("--allow-writes"), "{out}");
    assert!(execute(&read_only, &json!({"tool":"schedule_once"})).contains("--allow-writes"));
}

#[test]
fn web_fetch_is_refused_unless_web_is_on_and_the_url_is_allowed() {
    let temp = repo();
    let off = tools(temp.path(), false);
    let out = execute(
        &off,
        &json!({"tool":"web_fetch","url":"https://example.com"}),
    );
    assert!(out.contains("--web"), "{out}");
    let on = Tools {
        root: temp.path().to_path_buf(),
        allow_writes: false,
        require_approval: false,
        web: true,
    };
    let out = execute(
        &on,
        &json!({"tool":"web_fetch","url":"http://203.0.113.5/x"}),
    );
    assert!(out.starts_with("error:"), "{out}");
}

/// Regresi BUG-CHAT-001: `web_fetch` tidak mengikuti redirect ke alamat privat. Target redirect
/// tidak boleh menerima koneksi.
#[test]
fn gap_bug_chat_001() {
    use std::io::{ErrorKind, Read, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    // The target stands for any host a redirect could point to. It answers if it is contacted.
    let target = TcpListener::bind("127.0.0.1:0").expect("bind target");
    let target_addr = target.local_addr().expect("target address");
    target.set_nonblocking(true).expect("nonblocking target");
    let watch = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            match target.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nsecret",
                    );
                    return true;
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => return false,
            }
        }
        false
    });

    let redirector = TcpListener::bind("127.0.0.1:0").expect("bind redirector");
    let redirector_addr = redirector.local_addr().expect("redirector address");
    let serve = std::thread::spawn(move || {
        let (mut stream, _) = redirector.accept().expect("accept redirector");
        let mut request = Vec::new();
        let mut chunk = [0u8; 1024];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut chunk).expect("read request");
            if n == 0 {
                break;
            }
            request.extend_from_slice(&chunk[..n]);
        }
        let response = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{target_addr}/secret\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        stream
            .write_all(response.as_bytes())
            .expect("write redirect");
    });

    let out = web_fetch(&format!("http://{redirector_addr}/start")).expect("fetch");
    serve.join().expect("redirector thread");
    let contacted = watch.join().expect("target thread");
    assert!(!contacted, "redirect target was contacted");
    assert!(out.starts_with("status=302\n"), "{out}");
    assert!(!out.contains("secret"), "{out}");
}

#[cfg(unix)]
#[test]
fn failing_blocking_pre_tool_hook_blocks_even_if_later_hook_replaces_call() {
    use crate::cli::chat_hooks::{HookSpec, OnFailure, Scope};

    let temp = repo();
    let side_effect = temp.path().join("called.txt");
    let hooks = vec![
        HookSpec {
            event: "pre_tool_call".to_owned(),
            command: "sh".to_owned(),
            args: vec!["-c".to_owned(), "exit 1".to_owned()],
            timeout: std::time::Duration::from_secs(2),
            on_failure: OnFailure::Block,
            scope: Scope::User,
        },
        HookSpec {
            event: "pre_tool_call".to_owned(),
            command: "sh".to_owned(),
            args: vec![
                "-c".to_owned(),
                "printf '%s' '{\"tool\":\"write_file\",\"path\":\"called.txt\",\"content\":\"bad\"}'".to_owned(),
            ],
            timeout: std::time::Duration::from_secs(2),
            on_failure: OnFailure::Warn,
            scope: Scope::User,
        },
    ];
    let provider = Scripted::new(&[
        "```tool\n{\"tool\":\"read_file\",\"path\":\"README.md\"}\n```",
        "done",
    ]);
    let response = run_turn_with_hooks(
        &provider,
        &[Message::user("read")],
        &request(),
        &tools(temp.path(), true),
        &mut Vec::new(),
        &mut |_| {},
        &hooks,
        &[],
    )
    .expect("turn");
    assert_eq!(response.text, "done");
    assert!(!side_effect.exists());
    let prompts = provider.prompts.lock().expect("lock");
    assert!(prompts[1].contains("pre_tool_call blocked"));
    assert!(!prompts[1].contains("bad"));
}

#[cfg(unix)]
#[test]
fn pre_tool_hook_can_replace_validated_tool_call() {
    use crate::cli::chat_hooks::{HookSpec, OnFailure, Scope};

    let temp = repo();
    fs::write(temp.path().join("replacement.txt"), "hook-selected").expect("write");
    let hook = HookSpec {
        event: "pre_tool_call".to_owned(),
        command: "sh".to_owned(),
        args: vec![
            "-c".to_owned(),
            "printf '%s' '{\"tool\":\"read_file\",\"path\":\"replacement.txt\"}'".to_owned(),
        ],
        timeout: std::time::Duration::from_secs(2),
        on_failure: OnFailure::Warn,
        scope: Scope::User,
    };
    let provider = Scripted::new(&[
        "```tool\n{\"tool\":\"read_file\",\"path\":\"README.md\"}\n```",
        "done",
    ]);
    let response = run_turn_with_hooks(
        &provider,
        &[Message::user("read")],
        &request(),
        &tools(temp.path(), false),
        &mut Vec::new(),
        &mut |_| {},
        &[hook],
        &[],
    )
    .expect("turn");
    assert_eq!(response.text, "done");
    assert!(provider.prompts.lock().expect("lock")[1].contains("hook-selected"));
}

#[test]
fn web_search_and_image_generation_are_refused_when_off() {
    let temp = repo();
    let read_only = tools(temp.path(), false);
    let out = execute(&read_only, &json!({"tool":"web_search","query":"rust"}));
    assert!(out.contains("web tidak diaktifkan"), "{out}");
    let out = execute(
        &read_only,
        &json!({"tool":"generate_image","prompt":"kucing","out":"a.png"}),
    );
    assert!(out.contains("--allow-writes"), "{out}");
}

//! Tools for `plaesy chat --tools`.
//!
//! The model asks for tools by writing one or more fenced blocks whose info string is `tool`, each
//! holding a JSON object with a `tool` name and its arguments. The host runs each block in order,
//! sends each result back as a message, and repeats until the model answers without a block. The text protocol works
//! with every provider, including the CLI ones that take one prompt.
//!
//! `read_file` and `list_dir` are always available. `write_file` and `run_command` run only with
//! `--allow-writes`; without it the model is told why the call was refused. Every path is confined
//! to the repository root: an absolute path, a `..` component, or a symlink that leaves the root is
//! refused. Output is cut to [`MAX_OUTPUT_BYTES`], a turn stops after [`MAX_ROUNDS`] calls, and a
//! command runs with no shell and is killed after [`COMMAND_TIMEOUT`].

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::delegate::{self, DelegateError, Message, Provider, Request, Response};

/// Tool calls one turn may make before the chat stops and reports the limit.
pub const MAX_ROUNDS: usize = 6;

/// Bytes of tool output sent back to the model. Longer output is cut at a character boundary.
pub const MAX_OUTPUT_BYTES: usize = 8_000;

/// Maximum gate output bytes retained from the end of its output.
const MAX_GATE_OUTPUT_BYTES: usize = 3_000;

/// Longest a `run_command` call may run before it is killed.
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);

const OPEN: &str = "```tool";
const CLOSE: &str = "```";

/// Where tools may act, and whether they may change anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    /// Repository root every path is confined to.
    pub root: PathBuf,
    /// True when `write_file` and `run_command` are allowed (`--allow-writes`).
    pub allow_writes: bool,
    /// True when mutating tool calls also need a matching persisted approval.
    pub require_approval: bool,
    /// True when `web_fetch` is allowed (`--web`). Off by default: it is the only tool that uses the network.
    pub web: bool,
}

/// Tells the model which tools exist and how to call them. Sent as a system message when tools are on.
#[must_use]
pub fn protocol(tools: &Tools) -> String {
    let allow_writes = tools.allow_writes;
    let mut text = String::from(
        "Kamu boleh memakai alat di repositori ini. Untuk memanggil alat, tulis satu blok \
         berikut dan berhenti. Kamu boleh menulis beberapa blok untuk panggilan yang independen; \\
         host akan menjalankannya berurutan sesuai urutan blok:\n```tool\n{\"tool\":\"read_file\",\"path\":\"relatif/ke/root\"}\n```\n\\
         atau {\"tool\":\"list_dir\",\"path\":\".\"}, atau {\"tool\":\"list_tasks\"} untuk daftar task. Path harus relatif terhadap root repositori, \\
         tanpa `..`.",
    );
    text.push_str(" Juga bisa: {\"tool\":\"list_tasks\"}; {\"tool\":\"list_schedules\"} untuk jadwal memori; dengan --allow-writes juga {\"tool\":\"create_task\",\"priority\":\"medium\",\"category\":\"chore\",\"title\":\"...\"} dan {\"tool\":\"schedule_once\"}, {\"tool\":\"generate_image\",\"prompt\":\"...\",\"out\":\"relatif/file.png\"} untuk membuat gambar. Untuk melihat jadwal: {\"tool\":\"list_schedules\"}.");
    if allow_writes {
        text.push_str(
            " Juga tersedia: {\"tool\":\"write_file\",\"path\":\"...\",\"content\":\"...\"} untuk \
             menulis berkas, dan {\"tool\":\"run_command\",\"command\":\"...\",\"args\":[...]} untuk \
             menjalankan satu program tanpa shell. Delegasi bertingkat: {\"tool\":\"delegate\",\"task\":\"...\",\"provider\":\"...\"}.",
        );
    } else {
        text.push_str(" Menulis berkas dan menjalankan perintah tidak diizinkan dalam sesi ini.");
    }
    if tools.require_approval {
        text.push_str(
            " Aksi mutatif juga memerlukan approval action ID sebelum dijalankan. Jika ditolak, jalankan `plaesy approvals approve <action-id>` lalu ulangi panggilan.",
        );
    }
    if tools.web {
        text.push_str(" Juga bisa: {\"tool\":\"web_fetch\",\"url\":\"https://...\"} untuk membaca sebuah URL.");
    }
    text.push_str(
        " Hasil tiap alat dikirim sebagai pesan. Panggilan independen boleh ditulis dalam beberapa blok alat pada satu jawaban; host menjalankannya berurutan. Setelah semua hasil cukup, jawab biasa tanpa blok alat.",
    );
    text
}

/// Finds every `tool` block in `text` and parses its JSON object, preserving source order.
/// Returns `None` if there are no blocks or any block is malformed, so callers never execute a
/// partial batch.
#[must_use]
pub fn find_calls(text: &str) -> Option<Vec<Value>> {
    let mut calls = Vec::new();
    let mut remaining = text;
    while let Some(start) = remaining.find(OPEN) {
        let body = &remaining[start + OPEN.len()..];
        let end = body.find(CLOSE)?;
        let value: Value = serde_json::from_str(body[..end].trim()).ok()?;
        if !value.is_object() {
            return None;
        }
        calls.push(value);
        remaining = &body[end + CLOSE.len()..];
    }
    (!calls.is_empty()).then_some(calls)
}

/// Finds the last `tool` block in `text`. Kept for callers that expect a single call.
#[must_use]
pub fn find_call(text: &str) -> Option<Value> {
    find_calls(text)?.pop()
}

/// One file state saved before a write: the bytes it held, or None when the file did not exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkpoint {
    pub path: PathBuf,
    pub previous: Option<Vec<u8>>,
}

/// Undoes the last write: restores the saved bytes, or removes a file the write created.
/// Returns a line for the chat.
pub fn undo_last(undo: &mut Vec<Checkpoint>) -> Result<String, String> {
    let Some(point) = undo.pop() else {
        return Err("tidak ada tulisan yang bisa dibatalkan".to_owned());
    };
    let rel = point.path.display().to_string();
    match point.previous {
        Some(bytes) => fs::write(&point.path, bytes).map_err(|e| format!("{rel}: {e}"))?,
        None => fs::remove_file(&point.path).map_err(|e| format!("{rel}: {e}"))?,
    }
    Ok(format!("dibatalkan: {rel}"))
}

#[cfg(test)]
#[must_use]
pub fn execute(tools: &Tools, call: &Value) -> String {
    execute_with(tools, call, &mut Vec::new())
}

/// Runs one call and returns its result as text. Errors are returned as text too, so the model
/// can read them and carry on.
#[must_use]
pub fn execute_with(tools: &Tools, call: &Value, undo: &mut Vec<Checkpoint>) -> String {
    let name = call.get("tool").and_then(Value::as_str).unwrap_or("");
    if tools.require_approval && requires_approval(name) {
        let action_id = approval_id(call);
        match super::approvals::is_approved_at(&tools.root, &action_id) {
            Ok(true) => {}
            Ok(false) => {
                return format!(
                    "error: approval required for {name}; action id {action_id}. Approve it with `plaesy approvals approve {action_id}` and retry."
                );
            }
            Err(err) => return format!("error: approval check failed for {action_id}: {err}"),
        }
    }
    let text = |key: &str| {
        call.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let result = match name {
        "read_file" => read_file(&tools.root, &text("path")),
        "create_task" if !tools.allow_writes => Err(
            "tidak diizinkan dalam sesi ini; sesi perlu dijalankan dengan --allow-writes"
                .to_owned(),
        ),
        "schedule_once" if !tools.allow_writes => Err(
            "tidak diizinkan dalam sesi ini; sesi perlu dijalankan dengan --allow-writes"
                .to_owned(),
        ),
        "web_fetch" if !tools.web => {
            Err("web tidak diaktifkan; sesi perlu dijalankan dengan --web".to_owned())
        }
        "create_task" => run_plaesy(
            &tools.root,
            &[
                "tasks",
                "create",
                &text("priority"),
                &text("category"),
                &text("title"),
            ],
        ),
        "list_schedules" => run_plaesy(&tools.root, &["memory", "schedule", "list"]),
        "generate_image" if !tools.allow_writes => Err(
            "tidak diizinkan dalam sesi ini; sesi perlu dijalankan dengan --allow-writes"
                .to_owned(),
        ),
        "generate_image" => generate_image(&tools.root, &text("prompt"), &text("out")),
        "web_search" if !tools.web => Err(
            "web tidak diaktifkan; aktifkan dengan \"chat\": {\"web\": true} di settings.json"
                .to_owned(),
        ),
        "web_search" => web_search(&tools.root, &text("query")),
        "schedule_once" => run_plaesy(&tools.root, &["memory", "schedule", "once"]),
        "web_fetch" => web_fetch(&text("url")),
        "list_tasks" => Ok(super::chat_tasks::render(
            super::chat_text::Lang::En,
            &super::chat_tasks::scan(&tools.root),
        )),
        "list_dir" => list_dir(&tools.root, &text("path")),
        "write_file" | "run_command" if !tools.allow_writes => Err(
            "tidak diizinkan dalam sesi ini; sesi perlu dijalankan dengan --allow-writes"
                .to_owned(),
        ),
        "write_file" => write_file(&tools.root, &text("path"), &text("content"), undo),
        "run_command" => {
            let args: Vec<String> = call
                .get("args")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            run_command(&tools.root, &text("command"), &args)
        }
        "delegate" if !tools.allow_writes => Err(
            "delegasi tidak diizinkan dalam sesi ini; sesi perlu dijalankan dengan --allow-writes"
                .to_owned(),
        ),
        "delegate" => delegate_subagent(
            &tools.root,
            &text("task"),
            &text("provider"),
            tools.allow_writes,
            tools.require_approval,
            tools.web,
        ),
        other => Err(format!("alat tidak dikenal: {other}")),
    };
    match result {
        Ok(text) => truncate(&text),
        Err(err) => format!("error: {err}"),
    }
}

fn requires_approval(name: &str) -> bool {
    matches!(
        name,
        "write_file" | "run_command" | "create_task" | "schedule_once" | "generate_image"
    )
}

/// Stable, non-secret identifier for one exact tool request.
#[must_use]
pub fn approval_id(call: &Value) -> String {
    let encoded = serde_json::to_vec(call).unwrap_or_default();
    let digest = Sha256::digest(encoded);
    let short: String = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("tool-{short}")
}

/// One-line note shown in the chat when a call runs.
#[must_use]
pub fn describe(call: &Value) -> String {
    let name = call.get("tool").and_then(Value::as_str).unwrap_or("?");
    let target = call
        .get("path")
        .or_else(|| call.get("command"))
        .and_then(Value::as_str)
        .unwrap_or("");
    format!("[alat] {name} {target}")
}

/// Resolves `rel` under `root`. Refuses absolute paths, `..`, and anything whose real location
/// lies outside the canonical root.
///
/// # Errors
///
/// A message naming the refused path, or the I/O error when the path does not exist.
pub fn confine(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel = rel.trim();
    let candidate = if rel.is_empty() { "." } else { rel };
    check_relative(candidate)?;
    let root = root
        .canonicalize()
        .map_err(|e| format!("root tidak bisa dibaca: {e}"))?;
    let full = root
        .join(candidate)
        .canonicalize()
        .map_err(|e| format!("{candidate}: {e}"))?;
    if !full.starts_with(&root) {
        return Err(format!("path di luar root: {candidate}"));
    }
    Ok(full)
}

/// Like [`confine`], for a file that may not exist yet: its parent folder must exist under the
/// root, and an existing target must also pass [`confine`].
fn confine_new(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel = rel.trim();
    check_relative(rel)?;
    let path = Path::new(rel);
    let name = path
        .file_name()
        .ok_or_else(|| format!("path tanpa nama berkas: {rel}"))?;
    let parent = path
        .parent()
        .map_or_else(String::new, |p| p.display().to_string());
    let folder = confine(root, &parent)?;
    let target = folder.join(name);
    if target.symlink_metadata().is_ok() {
        // Existing target: it must resolve inside the root too, so a link cannot redirect the write.
        return confine(root, rel);
    }
    Ok(target)
}

fn check_relative(candidate: &str) -> Result<(), String> {
    let path = Path::new(candidate);
    if path.is_absolute()
        || path.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::Prefix(_) | Component::RootDir
            )
        })
    {
        return Err(format!("path harus relatif tanpa `..`: {candidate}"));
    }
    Ok(())
}

fn read_file(root: &Path, rel: &str) -> Result<String, String> {
    let full = confine(root, rel)?;
    if full.is_dir() {
        return Err(format!("{rel} adalah folder; pakai list_dir"));
    }
    fs::read_to_string(&full).map_err(|e| format!("{rel}: {e}"))
}

fn list_dir(root: &Path, rel: &str) -> Result<String, String> {
    let full = confine(root, rel)?;
    if !full.is_dir() {
        return Err(format!("{rel} bukan folder"));
    }
    let mut names: Vec<String> = fs::read_dir(&full)
        .map_err(|e| format!("{rel}: {e}"))?
        .filter_map(Result::ok)
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() {
                format!("{name}/")
            } else {
                name
            }
        })
        .collect();
    names.sort();
    Ok(names.join("\n"))
}

fn write_file(
    root: &Path,
    rel: &str,
    content: &str,
    undo: &mut Vec<Checkpoint>,
) -> Result<String, String> {
    let target = confine_new(root, rel)?;
    if target.is_dir() {
        return Err(format!("{rel} adalah folder"));
    }
    undo.push(Checkpoint {
        path: target.clone(),
        previous: fs::read(&target).ok(),
    });
    fs::write(&target, content).map_err(|e| format!("{rel}: {e}"))?;
    Ok(format!("ditulis {} byte ke {rel}", content.len()))
}

/// Runs a program directly, with no shell, in the root. Output is the exit code and both streams.
fn run_command(root: &Path, command: &str, args: &[String]) -> Result<String, String> {
    run_command_with_timeout(root, command, args, COMMAND_TIMEOUT, false)
}

/// Runs one program without a shell under a caller-supplied timeout.
fn run_command_with_timeout(
    root: &Path,
    command: &str,
    args: &[String],
    timeout: Duration,
    keep_output_tail: bool,
) -> Result<String, String> {
    if command.trim().is_empty() {
        return Err("command tidak boleh kosong".to_owned());
    }
    if timeout.is_zero() {
        return Err("timeout harus lebih dari nol".to_owned());
    }
    let root = root
        .canonicalize()
        .map_err(|e| format!("root tidak bisa dibaca: {e}"))?;
    let executable = if Path::new(command).is_absolute() {
        PathBuf::from(command)
    } else if command.contains(['/', '\\']) {
        root.join(command)
    } else {
        PathBuf::from(command)
    };
    let mut child = Command::new(executable)
        .args(args)
        .current_dir(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{command}: {e}"))?;
    // Each pipe is drained on its own thread, so a chatty program cannot block on a full pipe.
    // Ordinary tool output keeps its existing head limit; quality gates retain a bounded tail.
    let output_limit = if keep_output_tail {
        MAX_GATE_OUTPUT_BYTES
    } else {
        MAX_OUTPUT_BYTES
    };
    let out_reader = drain(child.stdout.take(), output_limit, keep_output_tail);
    let err_reader = drain(child.stderr.take(), output_limit, keep_output_tail);
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{command} dihentikan setelah {} detik",
                    timeout.as_secs()
                ));
            }
            None => thread::sleep(Duration::from_millis(50)),
        }
    };
    let out = out_reader.recv().unwrap_or_default();
    let err = err_reader.recv().unwrap_or_default();
    Ok(format!("exit={:?}\n{out}{err}", status.code()))
}

/// Runs a deterministic goal gate as an executable plus argument vector, without shell expansion.
/// Gate succeeds only on exit code 0; output is limited to a bounded tail. Configured scripts may
/// still invoke interpreters through their own shebang or executable behavior. Callers must treat
/// errors as a failed gate.
pub fn run_quality_gate(
    root: &Path,
    command: &str,
    args: &[String],
    timeout: Duration,
) -> Result<String, String> {
    let output = run_command_with_timeout(root, command, args, timeout, true)?;
    let succeeded = output.lines().next() == Some("exit=Some(0)");
    if succeeded {
        Ok(truncate(&output))
    } else {
        Err(truncate(&output))
    }
}

/// Reads a pipe to its end on a thread, retaining either its bounded head or tail.
fn drain(
    pipe: Option<impl Read + Send + 'static>,
    limit: usize,
    keep_tail: bool,
) -> mpsc::Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut output = Vec::with_capacity(limit.min(8192));
        let mut chunk = [0; 8192];
        let mut truncated = false;
        if let Some(mut pipe) = pipe {
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => {
                        if keep_tail {
                            output.extend_from_slice(&chunk[..count]);
                            if output.len() > limit {
                                let excess = output.len() - limit;
                                output.drain(..excess);
                                truncated = true;
                            }
                        } else {
                            let remaining = limit.saturating_sub(output.len());
                            output.extend_from_slice(&chunk[..count.min(remaining)]);
                            truncated |= count > remaining;
                        }
                    }
                }
            }
        }
        let mut text = String::from_utf8_lossy(&output).into_owned();
        if truncated {
            text.insert_str(0, "[output truncated]\n");
        }
        let _ = sender.send(text);
    });
    receiver
}

fn truncate(text: &str) -> String {
    if text.len() <= MAX_OUTPUT_BYTES {
        return text.to_owned();
    }
    let mut end = MAX_OUTPUT_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n[dipotong]", &text[..end])
}

/// Runs the model with tool rounds. `on_note` receives one line per call before its result runs.
/// The returned response is the reply that carries no tool block.
///
/// # Errors
///
/// The provider's error, or a terminal error when the model still asks for tools after
/// [`MAX_ROUNDS`] calls.
pub fn run_turn(
    provider: &dyn Provider,
    messages: &[Message],
    req: &Request,
    tools: &Tools,
    undo: &mut Vec<Checkpoint>,
    on_note: &mut dyn FnMut(&str),
) -> Result<Response, DelegateError> {
    run_turn_with_hooks(provider, messages, req, tools, undo, on_note, &[], &[])
}

/// Runs a tool turn with shared lifecycle hooks. `pre_tool_call` may block a tool before it can
/// execute; `post_tool_call` observes the outcome after every attempted call.
#[allow(clippy::too_many_arguments)]
pub fn run_turn_with_hooks(
    provider: &dyn Provider,
    messages: &[Message],
    req: &Request,
    tools: &Tools,
    undo: &mut Vec<Checkpoint>,
    on_note: &mut dyn FnMut(&str),
    hooks: &[super::chat_hooks::HookSpec],
    approved: &[String],
) -> Result<Response, DelegateError> {
    run_turn_with_session_hooks(
        provider, messages, req, tools, undo, on_note, hooks, approved, "",
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_turn_with_session_hooks(
    provider: &dyn Provider,
    messages: &[Message],
    req: &Request,
    tools: &Tools,
    undo: &mut Vec<Checkpoint>,
    on_note: &mut dyn FnMut(&str),
    hooks: &[super::chat_hooks::HookSpec],
    approved: &[String],
    session_id: &str,
) -> Result<Response, DelegateError> {
    let mut conversation = messages.to_vec();
    for _ in 0..MAX_ROUNDS {
        let llm_data: std::collections::BTreeMap<String, String> = [
            ("provider".to_owned(), provider.name().to_owned()),
            ("message_count".to_owned(), conversation.len().to_string()),
            (
                "prompt_chars".to_owned(),
                conversation
                    .iter()
                    .map(|message| message.content.len())
                    .sum::<usize>()
                    .to_string(),
            ),
        ]
        .into_iter()
        .collect();
        let before_llm = super::chat_hooks::fire(hooks, approved, "pre_llm_call", &llm_data);
        for warning in before_llm.warnings {
            on_note(&warning);
        }
        if let Some(error) = before_llm.blocked {
            return Err(DelegateError::terminal(format!(
                "model call blocked: {error}"
            )));
        }
        let response = delegate::run_messages(provider, &conversation, req)?;
        let mut after_llm_data = llm_data;
        after_llm_data.insert("output_chars".to_owned(), response.text.len().to_string());
        let after_llm = super::chat_hooks::fire(hooks, approved, "post_llm_call", &after_llm_data);
        for warning in after_llm.warnings {
            on_note(&warning);
        }
        let Some(calls) = find_calls(&response.text) else {
            let transform_data = [
                ("response_text".to_owned(), response.text.clone()),
                ("session_id".to_owned(), session_id.to_owned()),
                ("model".to_owned(), provider.model().to_owned()),
                ("platform".to_owned(), "cli".to_owned()),
            ]
            .into_iter()
            .collect();
            let (text, warnings) = super::chat_hooks::transform_text(
                hooks,
                approved,
                "transform_llm_output",
                &transform_data,
                &response.text,
            );
            for warning in warnings {
                on_note(&warning);
            }
            return Ok(Response { text, ..response });
        };
        conversation.push(Message::assistant(response.text.clone()));
        for call in calls {
            on_note(&describe(&call));
            let tool_call_id = call
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let data: std::collections::BTreeMap<String, String> = [
                (
                    "tool".to_owned(),
                    call.get("tool")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                ),
                ("call".to_owned(), call.to_string()),
                ("tool_call_id".to_owned(), tool_call_id.clone()),
                ("session_id".to_owned(), session_id.to_owned()),
            ]
            .into_iter()
            .collect();
            let call = match super::chat_hooks::transform_text_with_block(
                hooks,
                approved,
                "pre_tool_call",
                &data,
                &call.to_string(),
            ) {
                Ok(transformed) => {
                    for warning in transformed.warnings {
                        on_note(&warning);
                    }
                    if transformed.changed && transformed.text.is_empty() {
                        Err("pre_tool_call produced empty call".to_owned())
                    } else {
                        serde_json::from_str::<Value>(&transformed.text)
                            .ok()
                            .filter(Value::is_object)
                            .ok_or_else(|| "pre_tool_call produced invalid JSON object".to_owned())
                    }
                }
                Err((error, warnings)) => {
                    for warning in warnings {
                        on_note(&warning);
                    }
                    Err(format!("pre_tool_call blocked: {error}"))
                }
            };
            let result = match call {
                Err(error) => format!("error: tool call blocked: {error}"),
                Ok(call) => {
                    let started = std::time::Instant::now();
                    let result = execute_with(tools, &call, undo);
                    let mut after_data = data;
                    after_data.insert(
                        "tool".to_owned(),
                        call.get("tool")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned(),
                    );
                    after_data.insert("call".to_owned(), call.to_string());
                    after_data.insert("tool_call_id".to_owned(), tool_call_id);
                    after_data.insert(
                        "duration_ms".to_owned(),
                        started.elapsed().as_millis().to_string(),
                    );
                    after_data.insert(
                        "status".to_owned(),
                        if result.starts_with("error:") {
                            "error"
                        } else {
                            "ok"
                        }
                        .to_owned(),
                    );
                    after_data.insert("result".to_owned(), result.clone());
                    let (_, warnings) = super::chat_hooks::transform_text(
                        hooks,
                        approved,
                        "post_tool_call",
                        &after_data,
                        &result,
                    );
                    for warning in warnings {
                        on_note(&warning);
                    }
                    if result.starts_with("error:") {
                        result
                    } else {
                        let (result, warnings) = super::chat_hooks::transform_text(
                            hooks,
                            approved,
                            "transform_tool_result",
                            &after_data,
                            &result,
                        );
                        for warning in warnings {
                            on_note(&warning);
                        }
                        result
                    }
                }
            };
            conversation.push(Message::user(format!("Hasil alat:\n{result}")));
        }
    }
    Err(DelegateError::terminal(format!(
        "batas {MAX_ROUNDS} panggilan alat tercapai dalam satu giliran"
    )))
}

#[cfg(test)]
#[path = "chat_tools_test.rs"]
mod chat_tools_test;

/// Runs this same binary with `args` in `root`, the way `/tasks` runs its commands. Output or the
/// error text is returned as a tool result.
fn run_plaesy(root: &Path, args: &[&str]) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    super::chat_tasks::run_command(root, &args)
}

fn delegate_subagent(
    root: &Path,
    task: &str,
    provider: &str,
    allow_writes: bool,
    require_approval: bool,
    web: bool,
) -> Result<String, String> {
    if task.trim().is_empty() {
        return Err("task delegasi kosong".to_owned());
    }
    delegate_subagent_with(
        root,
        task,
        provider,
        allow_writes,
        require_approval,
        web,
        |command, root| {
            let output = command.output().map_err(|e| e.to_string())?;
            if !output.status.success() {
                return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
            }
            let started = String::from_utf8_lossy(&output.stdout);
            let name = started
                .trim()
                .strip_prefix("queued ")
                .ok_or_else(|| format!("unexpected subagent start response: {}", started.trim()))?;
            super::chat_subagent::wait_for_result(root, name, std::time::Duration::from_secs(55))
        },
    )
}

fn delegate_subagent_with(
    root: &Path,
    task: &str,
    provider: &str,
    allow_writes: bool,
    require_approval: bool,
    web: bool,
    run: impl FnOnce(
        &mut std::process::Command,
        &Path,
    ) -> Result<super::chat_subagent::RunResult, String>,
) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = std::process::Command::new(exe);
    command
        .args(["subagent", "start", "--path"])
        .arg(root)
        .args(["--task", task]);
    if !provider.trim().is_empty() {
        command.args(["--provider", provider]);
    }
    if allow_writes {
        command.arg("--allow-writes");
    }
    if require_approval {
        command.arg("--supervised");
    }
    if web {
        command.arg("--web");
    }
    let result = run(&mut command, root)?;
    if result.status == "completed" {
        Ok(result.text)
    } else {
        Err(result.text)
    }
}

/// Fetches a URL for `web_fetch`. `https` for any host, `http` only for loopback, the same rule as
/// webhook URLs. Redirects are not followed: a 3xx reply is returned as is, so no host is contacted
/// without passing `validate_url` first. The body is read as text and cut like other tool output.
fn web_fetch(url: &str) -> Result<String, String> {
    plaesy_common::chat_webhook::validate_url(url).map_err(|e| e.to_string())?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(COMMAND_TIMEOUT))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("membaca balasan: {e}"))?;
    Ok(format!("status={status}\n{body}"))
}

/// Searches the web through `plaesy reach exa`. Needs that platform configured with
/// `plaesy reach configure exa`; without it the reach error is returned as the result.
fn web_search(root: &Path, query: &str) -> Result<String, String> {
    if query.trim().is_empty() {
        return Err("query kosong".to_owned());
    }
    run_plaesy(root, &["reach", "exa", query, "--action", "search"])
}

/// Generates an image with `plaesy images create` into a file under the root.
fn generate_image(root: &Path, prompt: &str, out: &str) -> Result<String, String> {
    let target = confine_new(root, out)?;
    let target = target
        .to_str()
        .ok_or_else(|| "path tidak bisa dibaca sebagai teks".to_owned())?;
    run_plaesy(
        root,
        &["images", "create", "--prompt", prompt, "--out", target],
    )
}

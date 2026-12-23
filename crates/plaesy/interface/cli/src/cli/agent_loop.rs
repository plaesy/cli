//! The agent loop: ask the model, run the tools it asks for, send the results back, and repeat
//! until it answers without a tool call. Each step is reported through `emit` as a `chat.*` event.

use std::time::Duration;

use plaesy_loop::delegate::tool_turn::{Block, TurnMessage};
use plaesy_loop::delegate::Provider;
use plaesy_loop::delegate::Request;
use serde_json::{json, Value};

use super::agent_tools::{approval_summary, checklist, tool_specs_with_web, Sandbox, Snapshot};

/// Most model calls in one turn. The turn fails after this many tool rounds.
pub const MAX_ROUNDS: usize = 8;
/// Longest tool output copied into an event. The model still gets the full result.
const PREVIEW_CHARS: usize = 2000;
/// Bagian awal dan akhir keluaran terminal yang ikut dalam pratinjau.
const PREVIEW_HEAD_CHARS: usize = 500;
const PREVIEW_TAIL_CHARS: usize = 1500;
const SYSTEM: &str = "Anda asisten di aplikasi Plaesy. Anda bisa membaca file dan daftar folder di \
folder kerja lewat tool. Gunakan tool bila perlu, lalu jawab dalam bahasa pengguna. Untuk tugas bertahap, catat rencana dengan update_plan dan \
perbarui statusnya. Untuk pekerjaan yang masih tersisa, gunakan update_queue. Bila jawaban memakai isi file yang dibaca, tulis path file itu di dalam kalimat dengan format [[path]], misalnya [[notas.txt]].";

/// Runs one user prompt through the model. With no sandbox the model gets no tools, and the turn is
/// a plain answer (optionally with reasoning when `thinking_budget` is set).
///
/// # Errors
///
/// The provider failed, the model returned nothing, or the turn hit [`MAX_ROUNDS`].
pub fn run(
    provider: &dyn Provider,
    sandbox: Option<&Sandbox>,
    prompt: &str,
    timeout: Duration,
    thinking_budget: Option<u32>,
    emit: &mut dyn FnMut(&str, Value),
    approve: &mut dyn FnMut(Value) -> bool,
) -> Result<String, String> {
    run_with_snapshots(
        provider,
        sandbox,
        prompt,
        timeout,
        thinking_budget,
        emit,
        approve,
        &mut Vec::new(),
        None,
    )
}

/// Sama seperti [`run`], dengan `personality` (instruksi tambahan: gaya, konteks proyek) di belakang instruksi sistem.
/// Instruksi sistem tidak pernah diganti, jadi aturan pemakaian tool tetap berlaku.
#[allow(clippy::too_many_arguments)]
pub fn run_with_personality(
    provider: &dyn Provider,
    sandbox: Option<&Sandbox>,
    prompt: &str,
    timeout: Duration,
    thinking_budget: Option<u32>,
    emit: &mut dyn FnMut(&str, Value),
    approve: &mut dyn FnMut(Value) -> bool,
    personality: Option<&str>,
) -> Result<String, String> {
    run_with_snapshots(
        provider,
        sandbox,
        prompt,
        timeout,
        thinking_budget,
        emit,
        approve,
        &mut Vec::new(),
        personality,
    )
}

/// Sama seperti [`run`], dan mengisi `snapshots` dengan isi file sebelum setiap tulisan yang
/// disetujui. Satu path hanya dicatat sekali, yaitu isi sebelum balasan ini mengubahnya.
#[allow(clippy::too_many_arguments)]
pub fn run_with_snapshots(
    provider: &dyn Provider,
    sandbox: Option<&Sandbox>,
    prompt: &str,
    timeout: Duration,
    thinking_budget: Option<u32>,
    emit: &mut dyn FnMut(&str, Value),
    approve: &mut dyn FnMut(Value) -> bool,
    snapshots: &mut Vec<Snapshot>,
    personality: Option<&str>,
) -> Result<String, String> {
    let request = Request {
        prompt: prompt.to_owned(),
        max_output_tokens: 1024,
        timeout,
        dir: String::new(),
    };
    let specs = if let Some(sandbox) = sandbox {
        tool_specs_with_web(sandbox.web_enabled())
    } else {
        Vec::new()
    };
    let system = match personality {
        Some(text) if !text.trim().is_empty() => format!("{SYSTEM}\n\n{}", text.trim()),
        _ => SYSTEM.to_owned(),
    };
    let mut messages = vec![TurnMessage::system(system), TurnMessage::user_text(prompt)];
    // File yang dibaca dan ditulis dalam balasan ini. Daftar lengkap dikirim ulang setiap bertambah.
    let mut sources: Vec<String> = Vec::new();
    let mut file_changes: Vec<String> = Vec::new();

    for _ in 0..MAX_ROUNDS {
        let reply = provider
            .complete_turn(&messages, &specs, &request, thinking_budget)
            .map_err(|e| {
                // Operator log only: provider details stay out of the client response.
                eprintln!("chat: balasan model gagal: {e}");
                e.to_string()
            })?;
        // Pemakaian token model untuk panggilan ini. Input adalah ukuran konteks saat ini; nilai
        // yang tidak dikirim provider dilewati.
        if let Some(input_tokens) = reply.input_tokens {
            emit(
                "chat.context",
                json!({ "input_tokens": input_tokens, "output_tokens": reply.output_tokens }),
            );
        }
        let calls: Vec<(String, String, Value)> = reply
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::ToolUse { id, name, input } => {
                    Some((id.clone(), name.clone(), input.clone()))
                }
                _ => None,
            })
            .collect();
        for block in &reply.blocks {
            if let Block::Thinking { text, .. } = block {
                emit("chat.reasoning", json!({ "text": text }));
            }
        }
        if calls.is_empty() {
            let text = reply.text();
            if text.trim().is_empty() {
                return Err("balasan model kosong".to_owned());
            }
            return Ok(text);
        }

        messages.push(TurnMessage {
            role: "assistant",
            blocks: reply.blocks.clone(),
        });
        let mut results = Vec::with_capacity(calls.len());
        for (id, name, input) in calls {
            emit(
                "chat.tool_call",
                json!({ "call_id": id, "name": name, "input": input }),
            );
            let needs_approval = specs
                .iter()
                .any(|spec| spec.name == name && spec.requires_approval);
            let approved = !needs_approval
                || approve(json!({
                    "call_id": id,
                    "name": name,
                    "input": input,
                    "summary": approval_summary(&name, &input),
                }));
            let outcome = match (approved, sandbox) {
                (false, _) => Err("ditolak pengguna".to_owned()),
                (true, _) if name == "update_plan" || name == "update_queue" => {
                    match checklist(&input) {
                        Ok(items) => {
                            let (kind, label) = if name == "update_plan" {
                                ("chat.plan", "Rencana")
                            } else {
                                ("chat.queue", "Antrean")
                            };
                            let count = items.len();
                            emit(kind, json!({ "items": items }));
                            Ok(format!("{label} diperbarui: {count} item."))
                        }
                        Err(reason) => Err(reason),
                    }
                }
                (true, Some(sandbox)) if name == "terminal" => {
                    sandbox.run_terminal(&input, &mut |line| {
                        emit(
                            "chat.terminal_output",
                            json!({ "call_id": id, "line": line }),
                        );
                    })
                }
                (true, Some(sandbox)) => {
                    if name == "write_file" {
                        if let Ok(snapshot) = sandbox.snapshot(&input) {
                            if !snapshots
                                .iter()
                                .any(|known| known.relative == snapshot.relative)
                            {
                                snapshots.push(snapshot);
                            }
                        }
                    }
                    sandbox.run(&name, &input)
                }
                (true, None) => Err("tool tidak tersedia di sesi ini".to_owned()),
            };
            let (content, is_error) = match outcome {
                Ok(text) => (text, false),
                Err(text) => (text, true),
            };
            emit(
                "chat.tool_result",
                json!({
                    "call_id": id,
                    "name": name,
                    "ok": !is_error,
                    "output": if name == "terminal" { preview_tail(&content) } else { preview(&content) },
                }),
            );
            if !is_error {
                match name.as_str() {
                    "read_file" => track_path(&input, &mut sources, "chat.sources", emit),
                    "write_file" => {
                        track_path(&input, &mut file_changes, "chat.file_changes", emit)
                    }
                    _ => {}
                }
            }
            results.push(Block::ToolResult {
                tool_use_id: id,
                content,
                is_error,
            });
        }
        messages.push(TurnMessage {
            role: "user",
            blocks: results,
        });
    }
    Err(format!("batas {MAX_ROUNDS} langkah tool tercapai"))
}

/// Menambahkan path sebuah tool yang berhasil ke `list` bila belum ada, lalu mengirim daftar lengkap.
fn track_path(
    input: &Value,
    list: &mut Vec<String>,
    kind: &str,
    emit: &mut dyn FnMut(&str, Value),
) {
    let Some(path) = input.get("path").and_then(Value::as_str) else {
        return;
    };
    if list.iter().any(|known| known == path) {
        return;
    }
    list.push(path.to_owned());
    emit(kind, json!({ "items": list }));
}

/// Pratinjau keluaran terminal: awal dan akhir. Ringkasan seperti `test result:` dicetak `cargo test`
/// di akhir keluaran, jadi bagian akhir tidak boleh terpotong. Model tetap menerima keluaran penuh.
fn preview_tail(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= PREVIEW_CHARS {
        return text.to_owned();
    }
    let head: String = chars[..PREVIEW_HEAD_CHARS].iter().collect();
    let tail: String = chars[chars.len() - PREVIEW_TAIL_CHARS..].iter().collect();
    format!("{head}\n…\n{tail}")
}

fn preview(text: &str) -> String {
    if text.chars().count() <= PREVIEW_CHARS {
        return text.to_owned();
    }
    let cut: String = text.chars().take(PREVIEW_CHARS).collect();
    format!("{cut}…")
}

#[cfg(test)]
#[path = "agent_loop_test.rs"]
mod agent_loop_test;

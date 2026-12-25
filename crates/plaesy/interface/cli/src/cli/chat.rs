//! `plaesy chat`: an interactive, multi-turn session with one configured provider.
//!
//! Provider calls are single-shot, so the transcript is rendered into each prompt. Switching
//! provider with `/provider <name>` keeps the transcript. Billable providers need `--confirm`.

use std::collections::VecDeque;
use std::error::Error;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

use super::chat_agents;
use super::chat_checkpoint;
use super::chat_context;
use super::chat_history;
use super::chat_hooks;
use super::chat_learn;
use super::chat_lsp;
use super::chat_mcp;
use super::chat_model;
use super::chat_pending;
use super::chat_plugins;
use super::chat_roles;
use super::chat_settings;
use super::chat_subagent;
use super::chat_tasks;
use super::chat_text::{self, Lang, Usage};
use super::chat_todo;
use super::chat_tools;
use super::chat_tui;
use super::CliResult;
use crate::config::delegate::DelegateConfig;
use crate::delegate::providers::Getenv;
use crate::delegate::{self, flatten, Message, Provider, Request};
use plaesy_common::trace;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Debug, clap::Args)]
pub struct Args {
    /// Configured provider name; default is the first enabled, non-billable provider
    #[arg(long, default_value = "")]
    pub provider: String,
    /// Allow a billable provider to run
    #[arg(long)]
    pub confirm: bool,
    /// Timeout per call, for example 120s
    #[arg(long, default_value = "120s")]
    pub timeout: String,
    /// Maximum output tokens per reply; 0 means the provider default
    #[arg(long, default_value_t = 0)]
    pub max_tokens: u32,
    /// This session's name on the relay. Overrides agent.name in settings.json, so two sessions can differ
    #[arg(long)]
    pub agent: Option<String>,
    /// Full-screen terminal view instead of the line prompt
    #[arg(long)]
    pub tui: bool,
    /// Role to start with: a name from `roles` in settings.json. Default: "default"
    #[arg(long)]
    pub role: Option<String>,
    /// Repository whose .plaesy/settings.json is read
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
    /// Vault where `/decision` notes are saved; default is the configured memory vault
    #[arg(long)]
    pub vault: Option<PathBuf>,
    /// Language for chat text: en or id. Default: "language" in ~/.plaesy/settings.json, then en
    #[arg(long)]
    pub lang: Option<String>,
    /// Turn off the tools the model may call (read_file, list_dir, list_tasks). They are on by default
    #[arg(long)]
    pub no_tools: bool,
    /// At the end, have the provider summarise the session and save the summary as a decision
    #[arg(long)]
    pub learn: bool,
    /// Do not save this session to `.plaesy/chats` when it ends
    #[arg(long)]
    pub no_save: bool,
    /// Start from a session saved under `.plaesy/chats`, by its file name
    #[arg(long)]
    pub resume: Option<String>,
    /// Let tools write files and run commands (`write_file`, `run_command`, `create_task`, `schedule_once`)
    #[arg(long)]
    pub allow_writes: bool,
    /// Require a persisted approval for each mutating tool request in addition to `--allow-writes`
    #[arg(long)]
    pub supervised: bool,
    /// Project id that scopes `/pending` and is set on `/ask` notes
    #[arg(long)]
    pub project: Option<String>,
}

/// A decision typed as `/decision <title> | <chosen> | <why>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub title: String,
    pub chosen: String,
    pub why: String,
}

/// Splits `<title> | <chosen> | <why>`. All three parts are required.
pub fn parse_decision(rest: &str) -> Result<Decision, Usage> {
    let parts: Vec<&str> = rest.split(" | ").map(str::trim).collect();
    match parts.as_slice() {
        [title, chosen, why] if ![title, chosen, why].iter().any(|p| p.is_empty()) => {
            Ok(Decision {
                title: (*title).to_owned(),
                chosen: (*chosen).to_owned(),
                why: (*why).to_owned(),
            })
        }
        _ => Err(Usage::Decision),
    }
}

/// Stable graph id for a decision. Built from the title and a time, so two decisions with the same
/// title get different ids. `--type decision` requires a non-empty id.
pub fn decision_id(title: &str, nanos: u128) -> String {
    let digest = Sha256::digest(format!("{title}\n{nanos}").as_bytes());
    let hex: String = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("decision-{hex}")
}

/// Arguments for `plaesy memory [--vault V] remember`. The note is a graph `decision` in the
/// `decisions` folder, so existing decision queries find it.
pub fn decision_args(decision: &Decision, vault: Option<&Path>, id: &str) -> Vec<String> {
    let mut args = vec!["memory".to_owned()];
    if let Some(vault) = vault {
        args.push("--vault".to_owned());
        args.push(vault.display().to_string());
    }
    args.extend([
        "remember".to_owned(),
        decision.title.clone(),
        decision_body(decision),
        "--folder".to_owned(),
        "decisions".to_owned(),
        "--type".to_owned(),
        "decision".to_owned(),
        "--status".to_owned(),
        "active".to_owned(),
        "--id".to_owned(),
        id.to_owned(),
    ]);
    args
}

/// Saves a decision by running this same binary's `memory remember`. Returns the command's
/// stdout on success, or its stderr on failure.
pub fn record_decision(decision: &Decision, vault: Option<&Path>) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let id = decision_id(&decision.title, nanos);
    let output = std::process::Command::new(exe)
        .args(decision_args(decision, vault, &id))
        .output()
        .map_err(|err| err.to_string())?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    // A running memory daemon owns this vault and refuses direct writes. Its service API is the
    // write path, so save through it.
    if stderr.contains("owns this vault") {
        return remember_via_daemon(decision, &id);
    }
    Err(stderr)
}

/// Saves a decision through the running memory daemon's MCP endpoint (`memory_remember`).
/// The URL defaults to `http://127.0.0.1:9123/mcp`; `PLAESY_MCP_URL` and `PLAESY_MCP_TOKEN`
/// override it.
fn remember_via_daemon(decision: &Decision, id: &str) -> Result<String, String> {
    let url = std::env::var("PLAESY_MCP_URL").unwrap_or_else(|_| DAEMON_MCP_URL.to_owned());
    let token = std::env::var("PLAESY_MCP_TOKEN")
        .ok()
        .filter(|value| !value.is_empty());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let send = |session: Option<&str>,
                message: serde_json::Value|
     -> Result<(Option<String>, Option<serde_json::Value>), String> {
        let mut request = agent
            .post(&url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        if let Some(session) = session {
            request = request.header("mcp-session-id", session);
        }
        if let Some(token) = &token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let mut response = request
            .send(message.to_string())
            .map_err(|err| format!("daemon tidak terjangkau di {url}: {err}"))?;
        let session_id = response
            .headers()
            .get("mcp-session-id")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
            .or_else(|| session.map(str::to_owned));
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|err| format!("membaca balasan daemon: {err}"))?;
        let payload = text
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .map(str::trim)
            .rfind(|data| !data.is_empty())
            .map(serde_json::from_str::<serde_json::Value>)
            .transpose()
            .map_err(|err| format!("balasan daemon tidak valid: {err}"))?;
        Ok((session_id, payload))
    };
    let (session, _) = send(
        None,
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-03-26", "capabilities": {},
            "clientInfo": {"name": "plaesy-chat", "version": env!("CARGO_PKG_VERSION")}}}),
    )?;
    let session = session.ok_or("daemon tidak mengembalikan sesi MCP")?;
    send(
        Some(&session),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )?;
    let (_, payload) = send(
        Some(&session),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
        "name": "memory_remember",
        "arguments": {
            "title": decision.title,
            "body": decision_body(decision),
            "folder": "decisions",
            "note_type": "decision",
            "status": "active",
            "id": id,
        }}}),
    )?;
    let result = payload
        .and_then(|value| value.get("result").cloned())
        .ok_or("daemon tidak mengembalikan hasil")?;
    let text = result["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    if result["isError"].as_bool().unwrap_or(false) {
        Err(text)
    } else {
        Ok(text)
    }
}

/// Default MCP endpoint of the memory daemon started with `memory serve --mcp --port 9123`.
const DAEMON_MCP_URL: &str = "http://127.0.0.1:9123/mcp";

/// Note body for a decision: the chosen option, and the reason when there is one.
fn decision_body(decision: &Decision) -> String {
    if decision.why.is_empty() {
        format!("statement: {}\n", decision.chosen)
    } else {
        format!("chosen: {}\n\nwhy: {}\n", decision.chosen, decision.why)
    }
}

/// Saves a parsed decision and returns a short confirmation.
pub type DecisionRecorder<'a> = dyn Fn(&Decision) -> Result<String, String> + 'a;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

/// Context window the meter measures against. Estimated, not read from the provider.
pub const CONTEXT_WINDOW_TOKENS: usize = 32_000;

/// Explicit operator override for the context window used by `/context` and auto-compaction.
pub const CONTEXT_WINDOW_ENV: &str = "PLAESY_CONTEXT_WINDOW_TOKENS";

/// Resolve a positive token-window override; malformed or zero values use the safe default.
/// Resolve context limit and source from one snapshot.
pub fn context_window_from(value: Option<&str>) -> (usize, &'static str) {
    value
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|tokens| *tokens > 0)
        .map_or((CONTEXT_WINDOW_TOKENS, "fallback"), |tokens| {
            (tokens, "pinned")
        })
}

/// Percent of the window at which the history is compacted before the next turn.
pub const AUTO_COMPACT_PERCENT: usize = 80;

/// Estimated tokens per named context category, in the order given. Zero rows are kept so an empty
/// category reads as measured, not missing.
pub fn context_categories(parts: &[(&str, String)]) -> Vec<(String, usize)> {
    parts
        .iter()
        .map(|(label, text)| ((*label).to_owned(), estimate_tokens(text)))
        .collect()
}

/// Rough token count: about four characters per token.
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

/// Current time as Unix seconds, or `0` when the clock is before the epoch.
#[must_use]
pub fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// `[HH:MM]` in local time for a Unix-seconds stamp. Empty when the stamp is unknown (`0`).
#[must_use]
pub fn hhmm_stamp(unix_secs: u64) -> String {
    if unix_secs == 0 {
        return String::new();
    }
    let Ok(secs) = i64::try_from(unix_secs) else {
        return String::new();
    };
    match chrono::DateTime::from_timestamp(secs, 0) {
        Some(time) => format!("[{}] ", time.with_timezone(&chrono::Local).format("%H:%M")),
        None => String::new(),
    }
}

/// Turns of one conversation, oldest first.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Transcript {
    turns: Vec<(Role, String)>,
    /// Unix seconds per turn, same length as `turns`. `0` means unknown (placeholder after a summary).
    at: Vec<u64>,
}

impl Transcript {
    pub fn push(&mut self, role: Role, text: impl Into<String>) {
        self.turns.push((role, text.into()));
        self.at.push(now_unix_secs());
    }

    pub fn clear(&mut self) {
        self.turns.clear();
        self.at.clear();
    }

    /// Unix seconds when turn `index` was added, or `0` when unknown.
    #[must_use]
    pub fn timestamp(&self, index: usize) -> u64 {
        self.at.get(index).copied().unwrap_or(0)
    }

    /// Removes the newest user turn and every turn after it. Returns whether a user turn was found.
    pub fn pop_last_exchange(&mut self) -> bool {
        match self.turns.iter().rposition(|(role, _)| *role == Role::User) {
            Some(index) => {
                self.turns.truncate(index);
                self.at.truncate(index);
                true
            }
            None => false,
        }
    }

    /// Replaces assistant/tool content in the oldest completed exchange; user turns stay verbatim.
    pub fn micro_compact_oldest_exchange(&mut self, summary: &str) -> bool {
        let (start, end) = match self.oldest_exchange_range() {
            Some(range) => range,
            None => return false,
        };
        if !self.turns[start..end]
            .iter()
            .any(|(role, text)| *role == Role::Assistant && !text.starts_with("Micro-summary:"))
        {
            return false;
        }
        let compacted = std::iter::once((Role::Assistant, format!("Micro-summary: {summary}")))
            .chain(
                self.turns[start..end]
                    .iter()
                    .filter(|(role, text)| {
                        *role == Role::Assistant && text.starts_with("Micro-summary:")
                    })
                    .map(|(role, text)| (*role, text.clone())),
            )
            .collect::<Vec<_>>();
        // Summary takes the oldest replaced turn's time; kept micro-summaries keep theirs.
        let mut stamps = vec![self.at[start]];
        stamps.extend(
            (start..end)
                .filter(|&i| {
                    self.turns[i].0 == Role::Assistant
                        && self.turns[i].1.starts_with("Micro-summary:")
                })
                .map(|i| self.at[i]),
        );
        self.turns.splice(start..end, compacted);
        self.at.splice(start..end, stamps);
        true
    }

    /// Range of oldest completed assistant exchange, excluding its user turn and next user turn.
    fn oldest_exchange_range(&self) -> Option<(usize, usize)> {
        let user = self
            .turns
            .iter()
            .position(|(role, _)| *role == Role::User)?;
        let start = user + 1;
        let end = self.turns[start..]
            .iter()
            .position(|(role, _)| *role == Role::User)
            .map(|offset| start + offset)?;
        (start < end).then_some((start, end))
    }

    fn messages_in_range(&self, start: usize, end: usize) -> Vec<Message> {
        self.turns[start..end]
            .iter()
            .map(|(role, text)| match role {
                Role::User => Message::user(text.clone()),
                Role::Assistant => Message::assistant(text.clone()),
            })
            .collect()
    }

    fn uncompacted_assistant_words(&self) -> usize {
        self.turns
            .iter()
            .filter(|(role, text)| *role == Role::Assistant && !text.starts_with("Micro-summary:"))
            .map(|(_, text)| text.split_whitespace().count())
            .sum()
    }

    /// Estimated tokens of every turn kept, for the context meter.
    pub fn estimated_tokens(&self) -> usize {
        self.turns
            .iter()
            .map(|(_, text)| estimate_tokens(text))
            .sum()
    }

    pub fn len(&self) -> usize {
        self.turns.len()
    }

    pub fn is_empty(&self) -> bool {
        self.turns.is_empty()
    }

    /// Every earlier turn as messages, oldest first, without a new user message.
    pub fn history(&self) -> Vec<Message> {
        self.turns
            .iter()
            .map(|(role, text)| match role {
                Role::User => Message::user(text.clone()),
                Role::Assistant => Message::assistant(text.clone()),
            })
            .collect()
    }

    /// The first `count` turns as messages, oldest first.
    pub fn head_history(&self, count: usize) -> Vec<Message> {
        let count = count.min(self.turns.len());
        self.turns[..count]
            .iter()
            .map(|(role, text)| match role {
                Role::User => Message::user(text.clone()),
                Role::Assistant => Message::assistant(text.clone()),
            })
            .collect()
    }

    /// Replaces the first `count` turns with the summary, and keeps the rest after it.
    pub fn replace_head(&mut self, count: usize, summary: &str) {
        let count = count.min(self.turns.len());
        let tail = self.turns.split_off(count);
        let tail_at = self.at.split_off(count);
        self.turns = vec![
            (Role::User, "Ringkasan percakapan sebelumnya:".to_owned()),
            (Role::Assistant, summary.to_owned()),
        ];
        self.turns.extend(tail);
        self.at = vec![0, 0];
        self.at.extend(tail_at);
    }

    /// Every earlier turn, then the new user message, oldest first.
    pub fn messages(&self, next_user: &str) -> Vec<Message> {
        let mut out: Vec<Message> = self
            .turns
            .iter()
            .map(|(role, text)| match role {
                Role::User => Message::user(text.clone()),
                Role::Assistant => Message::assistant(text.clone()),
            })
            .collect();
        out.push(Message::user(next_user));
        out
    }

    /// The flattened prompt for the next user message, as a completion-style provider sees it.
    /// Every turn as (role, text), oldest first; role is "user" or "assistant".
    pub fn pairs(&self) -> Vec<(String, String)> {
        self.turns
            .iter()
            .map(|(role, text)| {
                let role = match role {
                    Role::User => "user",
                    Role::Assistant => "assistant",
                };
                (role.to_owned(), text.clone())
            })
            .collect()
    }

    /// Rebuilds a transcript from saved (role, text) pairs.
    pub fn from_pairs(pairs: Vec<(String, String)>) -> Self {
        let turns: Vec<(Role, String)> = pairs
            .into_iter()
            .map(|(role, text)| {
                let role = if role == "user" {
                    Role::User
                } else {
                    Role::Assistant
                };
                (role, text)
            })
            .collect();
        let at: Vec<u64> = vec![0; turns.len()];
        Self { turns, at }
    }

    pub fn render(&self, next_user: &str) -> String {
        flatten(&self.messages(next_user))
    }
}

/// Turns kept verbatim after a compaction.
const KEEP_TAIL: usize = 4;

/// Assistant words accumulated before one older exchange is micro-compacted.
const MICRO_COMPACT_WORD_THRESHOLD: usize = 4_000;

/// Maximum number of provider continuations for one user turn. The goal stays active after the
/// limit so the user can inspect the state and continue manually, but a malformed or over-ambitious
/// goal can never create an unbounded billable loop.
const MAX_GOAL_CONTINUATIONS: usize = 3;
const GOAL_GATE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5 * 60);
const GOAL_CONTINUATION_PREFIX: &str = "\u{001e}";

/// Ask the provider whether the current goal is complete. Only an exact, first-line `COMPLETE` or
/// `CONTINUE` is actionable; everything else is treated as an inconclusive judge result and stops
/// automation. This fail-safe behavior prevents a normal assistant answer or a provider error from
/// accidentally becoming an autonomous loop.
fn run_goal_gates(settings: &ChatSettings, gates: &[chat_history::GoalGate]) -> Result<(), String> {
    if gates.is_empty() {
        return Ok(());
    }
    let tools = settings
        .tools
        .as_ref()
        .filter(|tools| tools.allow_writes)
        .ok_or_else(|| "quality gates require --tools --allow-writes".to_owned())?;
    for (index, gate) in gates.iter().enumerate() {
        chat_tools::run_quality_gate(&tools.root, &gate.command, &gate.args, GOAL_GATE_TIMEOUT)
            .map_err(|output| format!("gate {} ({}): {output}", index + 1, gate.command))?;
    }
    Ok(())
}

fn assess_goal(
    provider: &dyn Provider,
    transcript: &Transcript,
    goal: &str,
    settings: &ChatSettings,
) -> Result<bool, String> {
    let mut messages = vec![Message::system(
        "You are a strict goal-completion judge. Decide whether the goal is fully satisfied by the\
         conversation and its evidence. Reply with exactly one word on the first line: COMPLETE\
         only when the goal is fully done; otherwise CONTINUE. Do not explain your answer."
            .to_owned(),
    )];
    messages.push(Message::user(format!(
        "Goal:\n{goal}\n\nConversation:\n{}",
        transcript.render("")
    )));
    let request = Request {
        prompt: String::new(),
        max_output_tokens: 8,
        timeout: settings.timeout,
        dir: String::new(),
    };
    let response =
        delegate::run_messages(provider, &messages, &request).map_err(|err| err.to_string())?;
    match response.text.lines().next().map(str::trim) {
        Some("COMPLETE") => Ok(true),
        Some("CONTINUE") => Ok(false),
        other => Err(format!(
            "goal judge returned an invalid result: {:?}",
            other.unwrap_or_default()
        )),
    }
}

/// Replaces the transcript with one summary the provider writes. Shared by `/compact` and the
/// automatic compaction before a turn that would overflow the context meter.
fn compact_transcript(
    out: &mut impl Write,
    provider: &dyn Provider,
    transcript: &mut Transcript,
    settings: &ChatSettings,
) -> io::Result<()> {
    let lang = settings.lang;
    if transcript.is_empty() {
        return writeln!(out, "{}", chat_text::nothing_to_compact(lang));
    }
    let request = Request {
        prompt: String::new(),
        max_output_tokens: settings.max_tokens,
        timeout: settings.timeout,
        dir: String::new(),
    };
    // The newest turns stay verbatim, so the model keeps the exact wording of the last exchanges.
    let cut = if transcript.len() > KEEP_TAIL {
        transcript.len() - KEEP_TAIL
    } else {
        transcript.len()
    };
    let mut messages = vec![Message::system(
        "Ringkas percakapan berikut menjadi catatan singkat. Pertahankan fakta, \
         keputusan, dan langkah berikutnya. Jawab dalam bahasa percakapan."
            .to_owned(),
    )];
    messages.extend(transcript.head_history(cut));
    messages.push(Message::user("Ringkas percakapan di atas.".to_owned()));
    match delegate::run_messages(provider, &messages, &request) {
        Ok(response) => {
            transcript.replace_head(cut, &response.text);
            writeln!(out, "{}", chat_text::compacted(lang, cut))?;
            writeln!(out, "{}", response.text)
        }
        Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string())),
    }
}

/// Summarizes the oldest exchange while leaving the recent tail untouched.
fn micro_compact_transcript(
    out: &mut impl Write,
    provider: &dyn Provider,
    transcript: &mut Transcript,
    settings: &ChatSettings,
) -> io::Result<()> {
    let Some((start, end)) = transcript.oldest_exchange_range() else {
        return Ok(());
    };
    let request = Request {
        prompt: String::new(),
        max_output_tokens: settings.max_tokens,
        timeout: settings.timeout,
        dir: String::new(),
    };
    let mut messages = vec![Message::system(
        "Ringkas exchange assistant tertua menjadi catatan ringkas yang mempertahankan fakta, keputusan, dan tindakan penting. Kembalikan hanya catatan ringkasan.".to_owned(),
    )];
    messages.extend(transcript.messages_in_range(start, end));
    match delegate::run_messages(provider, &messages, &request) {
        Ok(response) if !response.text.trim().is_empty() => {
            if transcript.micro_compact_oldest_exchange(response.text.trim()) {
                writeln!(out, "Micro-compacted oldest assistant exchange.")?;
            }
            Ok(())
        }
        Ok(_) => Ok(()),
        Err(err) => writeln!(out, "{}", chat_text::error(settings.lang, &err.to_string())),
    }
}

/// Opens a provider by its configured name.
pub type ProviderOpener<'a> = dyn Fn(&str) -> Result<Box<dyn Provider>, String> + 'a;

/// Per-call limits for the provider.
#[derive(Debug, Clone)]
pub struct ChatSettings {
    pub timeout: Duration,
    pub max_tokens: u32,
    pub lang: Lang,
    /// User configuration directory containing `SOUL.md`.
    pub user_dir: PathBuf,
    /// Repository whose `.plaesy/tasks` folder `/tasks` shows.
    pub repo: PathBuf,
    /// True when stdin is a terminal, so `/tasks` and `/pending` may open a menu.
    pub interactive: bool,
    /// Hooks from the repository and the user, in configuration order.
    pub hooks: Vec<chat_hooks::HookSpec>,
    /// Stable identifier for this CLI session's lifecycle hooks.
    pub session_id: String,
    /// Fingerprints of repository hooks the owner approved.
    pub approved: Vec<String>,
    /// MCP servers from the repository and the user.
    pub mcp_servers: Vec<chat_mcp::McpServer>,
    /// Roles from the repository and the user.
    pub roles: Vec<chat_roles::Role>,
    /// The role to start with.
    pub role: String,
    /// Tools the model may call (`--tools`). None means the model gets no tools.
    pub tools: Option<chat_tools::Tools>,
    /// Folder where the session is saved when it ends. None means no saving.
    pub chats_dir: Option<PathBuf>,
    /// Folder for the checkpoint store. None uses the Plaesy data folder.
    pub checkpoint_dir: Option<PathBuf>,
    /// A saved session file to start from.
    pub resume: Option<PathBuf>,
    /// Save a summary of the session as a decision when it ends (`--learn`).
    pub learn: bool,
    /// Skill store, where roles find their skills.
    pub skills_dir: PathBuf,
    /// Plugins from the user folder and the repository.
    pub plugins: Vec<chat_plugins::Plugin>,
    /// This chat's name on the relay (`agent.name` in settings.json; default "chat").
    pub agent_name: String,
    /// Peer agents and sessions offered by `@` (`agent.peers` in settings.json).
    pub peers: Vec<String>,
    /// Provider `/advisor` asks (`chat.advisor` in settings.json).
    pub advisor: Option<String>,
    /// Providers `/council` asks, in configuration order.
    pub council: Vec<String>,
    /// Language servers for `/lsp` (`lsp.servers` in settings.json).
    pub lsp_servers: Vec<chat_lsp::Server>,
    /// Every provider registered in settings, in configuration order (`/providers`).
    pub providers: Vec<ProviderEntry>,
    /// Enable rolling micro-compaction; disabled by default because rewriting history breaks prompt-cache prefixes.
    /// Write a turn-end mark (a 0x1E byte) after each line is handled. The full-screen view uses it
    /// to show that a reply is still coming. The plain prompt leaves it off.
    pub turn_marks: bool,
}

/// Written after each handled line when `turn_marks` is on.
pub const TURN_MARK: u8 = 0x1e;

/// One registered provider, as listed by `/providers`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderEntry {
    pub name: String,
    pub enabled: bool,
    pub billable: bool,
}

/// One line typed at the prompt.
#[derive(Debug, PartialEq, Eq)]
pub enum Input {
    Empty,
    Exit,
    Clear,
    /// `/provider <name>`
    Provider(String),
    /// `/provider` with no name
    ProviderMissing,
    /// `/decision` followed by the raw `<title> | <chosen> | <why>` text
    Decision(String),
    /// `/decisions <teks>`: saves one statement as a decision, with no separate reason
    Decisions(String),
    /// `/ask` followed by the raw `<question> | <option> | ...` text
    Ask(String),
    /// `/pending`: list open questions
    Pending,
    /// `/tasks`: the task folders, as a menu in a terminal
    Tasks,
    /// `/mcp` lists servers; `/mcp call <server> <tool> <json>` calls an allowed tool
    Mcp(String),
    /// `/reload-mcp` reloads MCP server configuration for this session.
    ReloadMcp,
    /// `/role` lists roles; `/role <name>` switches to one
    Role(String),
    /// `/plugins` lists plugins and their commands
    Plugins,
    /// `/agent inbox|reply|ack` for messages to other agents, through the relay
    Agent(String),
    /// `@name <text>`: send a message to another agent or chat session, through the relay
    Mention(String, String),
    /// A bare `@`: pick a peer from the list, then type the message
    MentionMenu,
    /// `/plugin run <plugin> <command> [args...]`
    Plugin(String),
    /// `/pick` followed by the raw `<id> <number>` text
    Pick(String),
    /// `/goal` shows the session goal; `/goal <text>` sets it; `/goal clear` removes it
    Goal(String),
    /// `/goal resume` resumes the active goal after a continuation pause
    GoalResume,
    /// `/subgoal <criteria>` adds a completion criterion to the active goal
    Subgoal(String),
    /// `/goal gate add|list|remove|clear ...` configures deterministic goal checks
    GoalGate(String),
    /// `/compact` replaces the transcript with one summary written by the provider
    Compact,
    /// `/context` shows the estimated context used, as tokens and a percent of the window
    Context,
    /// `/context all` breaks the estimate down by category.
    ContextAll,
    /// `/history` prints turns in the current conversation.
    History,
    /// `/timestamps [on|off|status]` toggles `[HH:MM]` stamps on `/history` lines.
    Timestamps(String),
    /// `/undo [--force]`: restores the newest checkpoint of this chat.
    Undo(String),
    /// `/model`: the provider and model in use
    /// `/model [name]`: the model in use, or `/model <name>` to switch it for this provider
    Model(String),
    /// `/subagent <task>`: a separate run in its own git worktree (needs --tools --allow-writes)
    Subagent(String),
    /// `/resume [name | delete <name> | clear]`: list saved sessions, continue one, or delete them
    Resume(String),
    /// `/learn [save]`: propose lessons and a skill from this session; `save` keeps them
    Learn(String),
    /// `/skill [name|clear]`: load a skill into this session, or list the loaded ones
    Skill(String),
    /// `/bundle <name>` loads the named skill bundle into this session
    Bundle(String),
    /// `/find <text>`: search the saved sessions
    Find(String),
    /// `/todo [add|done|undone|rm|clear] ...`: the session checklist
    Todo(String),
    /// `/providers`: every registered provider, with the one in use marked
    Providers,
    /// `/debug`: what this session is running with, without secrets or transcript text
    Debug,
    /// `/version`: build version and host platform
    Version,
    /// `/lsp <definition|references|hover> <file>:<line>:<col>`, read-only
    Lsp(String),
    /// `/advisor <question>`: the advisor provider reviews the conversation and the question
    Advisor(String),
    /// `/council <question>`: every enabled provider answers the question on its own
    Council(String),
    Message(String),
}

fn session_skill_messages(skills: &[(String, String)]) -> Vec<Message> {
    skills
        .iter()
        .map(|(_, text)| Message::system(text.clone()))
        .collect()
}

/// Most skills a chat session may stack with `/skill`. Matches upstream `_MAX_STACKED_SKILLS`.
pub const MAX_STACKED_SKILLS: usize = 5;

/// Whether `/skill name` may add `name` to the session stack. Reloading a skill already stacked
/// always passes; a new name needs a free slot.
pub fn skill_stack_accepts(stack: &[(String, String)], name: &str) -> bool {
    stack.iter().any(|(existing, _)| existing == name) || stack.len() < MAX_STACKED_SKILLS
}

/// Consumes leading `/skill` tokens from a message. `load` returns a skill's text, or `None` when
/// the token is not a loadable skill; the first such token ends the run and stays in the
/// instruction. Duplicates end the run too, and the run stops at [`MAX_STACKED_SKILLS`].
pub fn split_stacked_skills(
    text: &str,
    mut load: impl FnMut(&str) -> Option<String>,
) -> (Vec<(String, String)>, &str) {
    let mut stack: Vec<(String, String)> = Vec::new();
    let mut rest = text.trim_start();
    while stack.len() < MAX_STACKED_SKILLS {
        let Some(token_and_tail) = rest.strip_prefix('/') else {
            break;
        };
        let (name, tail) = match token_and_tail.split_once(char::is_whitespace) {
            Some((name, tail)) => (name, tail),
            None => (token_and_tail, ""),
        };
        if name.is_empty() || stack.iter().any(|(existing, _)| existing == name) {
            break;
        }
        let Some(skill_text) = load(name) else {
            break;
        };
        stack.push((name.to_owned(), skill_text));
        rest = tail.trim_start();
    }
    (stack, rest.trim())
}

pub fn parse_input(line: &str) -> Input {
    let text = line.trim();
    if text.is_empty() {
        return Input::Empty;
    }
    match text {
        "/exit" | "/quit" => return Input::Exit,
        "/clear" => return Input::Clear,
        "/pending" => return Input::Pending,
        "/tasks" => return Input::Tasks,
        "/plugins" => return Input::Plugins,
        "/compact" => return Input::Compact,
        "/context" => return Input::Context,
        "/context all" => return Input::ContextAll,
        "/reload-mcp" => return Input::ReloadMcp,
        "/history" => return Input::History,
        "/timestamps" => return Input::Timestamps(String::new()),
        "/undo" => return Input::Undo(String::new()),
        "/model" => return Input::Model(String::new()),
        "/subagent" => return Input::Subagent(String::new()),
        "/resume" => return Input::Resume(String::new()),
        "/learn" => return Input::Learn(String::new()),
        "/skill" => return Input::Skill(String::new()),
        "/bundle" => return Input::Bundle(String::new()),
        "/find" => return Input::Find(String::new()),
        "/providers" => return Input::Providers,
        "/debug" => return Input::Debug,
        "/version" => return Input::Version,
        "/todo" => return Input::Todo(String::new()),
        "/goal resume" => return Input::GoalResume,
        "/goal" => return Input::Goal(String::new()),
        "/goal gate" => return Input::GoalGate(String::new()),
        "/subgoal" => return Input::Subgoal(String::new()),
        _ => {}
    }
    if let Some(rest) = text.strip_prefix("/resume ") {
        return Input::Resume(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/learn ") {
        return Input::Learn(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/model ") {
        return Input::Model(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/undo ") {
        return Input::Undo(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/subagent ") {
        return Input::Subagent(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/skill ") {
        return Input::Skill(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/bundle ") {
        return Input::Bundle(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/find ") {
        return Input::Find(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/todo ") {
        return Input::Todo(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/goal gate ") {
        return Input::GoalGate(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/goal ") {
        return Input::Goal(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/timestamps ") {
        return Input::Timestamps(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/subgoal ") {
        return Input::Subgoal(rest.trim().to_owned());
    }
    if let Some(rest) = text.strip_prefix("/lsp ") {
        return Input::Lsp(rest.trim().to_owned());
    }
    if text == "/advisor" {
        return Input::Advisor(String::new());
    }
    if let Some(rest) = text.strip_prefix("/advisor ") {
        return Input::Advisor(rest.trim().to_owned());
    }
    if text == "/council" {
        return Input::Council(String::new());
    }
    if let Some(rest) = text.strip_prefix("/council ") {
        return Input::Council(rest.trim().to_owned());
    }
    for (command, make) in [
        ("/ask", Input::Ask as fn(String) -> Input),
        ("/pick", Input::Pick as fn(String) -> Input),
        ("/mcp", Input::Mcp as fn(String) -> Input),
        ("/role", Input::Role as fn(String) -> Input),
        ("/plugin", Input::Plugin as fn(String) -> Input),
        ("/agent", Input::Agent as fn(String) -> Input),
    ] {
        if let Some(rest) = text
            .strip_prefix(command)
            .filter(|rest| rest.is_empty() || rest.starts_with(' '))
        {
            return make(rest.trim().to_owned());
        }
    }
    if let Some(rest) = text
        .strip_prefix("/provider")
        .filter(|rest| rest.is_empty() || rest.starts_with(' '))
    {
        let name = rest.trim();
        return if name.is_empty() {
            Input::ProviderMissing
        } else {
            Input::Provider(name.to_owned())
        };
    }
    if let Some(rest) = text
        .strip_prefix("/decision")
        .filter(|rest| rest.is_empty() || rest.starts_with(' '))
    {
        return Input::Decision(rest.trim().to_owned());
    }
    if let Some(rest) = text
        .strip_prefix("/decisions")
        .filter(|rest| rest.is_empty() || rest.starts_with(' '))
    {
        return Input::Decisions(rest.trim().to_owned());
    }
    if text == "@" {
        return Input::MentionMenu;
    }
    if let Some(rest) = text.strip_prefix('@') {
        let (name, body) = match rest.split_once(' ') {
            Some((name, body)) => (name, body.trim()),
            None => (rest, ""),
        };
        if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Input::Mention(name.to_owned(), body.to_owned());
        }
    }
    Input::Message(text.to_owned())
}

/// Opens a provider by name. Gating (enabled, billable) is checked by [`delegate::select`].
pub fn open_provider(
    cfg: &DelegateConfig,
    name: &str,
    confirm: bool,
    getenv: &Getenv,
) -> Result<Box<dyn Provider>, String> {
    // `name@model` opens the provider with another model id (`/model <name>`).
    let (base, model) = split_model(name);
    let mut entry = delegate::select(cfg, base, confirm)?;
    if let Some(model) = model {
        entry.model = model.to_owned();
    }
    delegate::build(&entry, Arc::clone(getenv)).map_err(|err| err.to_string())
}

/// First enabled, non-billable provider in config order.
pub fn default_provider(cfg: &DelegateConfig) -> Result<String, String> {
    cfg.providers
        .iter()
        .find(|p| p.enabled && !p.billable)
        .map(|p| p.name.clone())
        .ok_or_else(|| {
            "no enabled, non-billable provider; pass --provider (see delegate.providers in .plaesy/settings.json)"
                .to_owned()
        })
}

/// Splits `"<word> <rest>"`; both parts must be non-empty.
fn split_word(text: &str) -> Option<(&str, &str)> {
    let (head, tail) = text.trim().split_once(' ')?;
    let tail = tail.trim();
    (!head.is_empty() && !tail.is_empty()).then_some((head, tail))
}

/// `/agent`: messages to other agents through the relay. Incoming text is shown, never acted on.
fn agent_command(repo: &Path, from: &str, rest: &str) -> Result<String, String> {
    let usage = || chat_text::usage(Lang::En, Usage::Agent).to_owned();
    let inbox = || -> Result<Vec<chat_agents::Incoming>, String> {
        chat_agents::parse_inbox(&chat_agents::run_relay(
            repo,
            &chat_agents::inbox_args(from),
        )?)
    };
    let rest = rest.trim();
    if rest == "inbox" {
        return Ok(chat_agents::render_incoming(&inbox()?));
    }
    if let Some(ack) = rest.strip_prefix("ack ") {
        let id = ack.trim();
        chat_agents::run_relay(repo, &chat_agents::ack_args(id, from))?;
        return Ok(format!("acknowledged {id}"));
    }
    if let Some(send) = rest.strip_prefix("send ") {
        let (to, text) = split_word(send).ok_or_else(usage)?;
        chat_agents::check_outgoing(text, 1)?;
        let id = chat_agents::new_id(from, to, text, chat_agents::nanos_now());
        chat_agents::send_task(repo, from, to, &id, &chat_agents::encode(1, text))?;
        return Ok(format!("sent {id} to {to}"));
    }
    if let Some(reply) = rest.strip_prefix("reply ") {
        let (id, text) = split_word(reply).ok_or_else(usage)?;
        let incoming = inbox()?
            .into_iter()
            .find(|item| item.id == id)
            .ok_or_else(|| format!("no message {id}"))?;
        let depth = chat_agents::decode(&incoming.body).depth + 1;
        chat_agents::check_outgoing(text, depth)?;
        let new_id = chat_agents::new_id(from, &incoming.sender, text, chat_agents::nanos_now());
        chat_agents::send_task(
            repo,
            from,
            &incoming.sender,
            &new_id,
            &chat_agents::encode(depth, text),
        )?;
        return Ok(format!("replied {new_id} to {}", incoming.sender));
    }
    Err(usage())
}

/// Runs the hooks of one event, prints their warnings, and returns the reason when a hook blocked.
fn fire_and_print(
    out: &mut impl Write,
    settings: &ChatSettings,
    lang: Lang,
    event: &str,
    pairs: &[(&str, &str)],
) -> io::Result<Option<String>> {
    let data: BTreeMap<String, String> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    let outcome = chat_hooks::fire(&settings.hooks, &settings.approved, event, &data);
    for warning in &outcome.warnings {
        writeln!(out, "{}", chat_text::warning(lang, warning))?;
    }
    Ok(outcome.blocked)
}

/// Takes the next line to run. A steered line (one starting with `!`) goes first, and its `!` is
/// removed; otherwise the oldest line runs. The caller checks that the queue is not empty.
pub fn take_next(queue: &mut VecDeque<String>) -> String {
    match queue
        .iter()
        .position(|line| line.trim_start().starts_with('!'))
    {
        Some(index) => queue
            .remove(index)
            .unwrap_or_default()
            .trim_start()
            .trim_start_matches('!')
            .to_owned(),
        None => queue.pop_front().unwrap_or_default(),
    }
}

/// Prefer queued user input over automatic goal work; return whether selected line is automatic.
fn take_next_goal_or_user(
    queue: &mut VecDeque<String>,
    automatic_goal_turn: bool,
) -> (String, bool) {
    if automatic_goal_turn {
        if let Some(index) = queue
            .iter()
            .position(|line| !line.starts_with(GOAL_CONTINUATION_PREFIX))
        {
            return (queue.remove(index).unwrap_or_default(), false);
        }
    }
    (take_next(queue), automatic_goal_turn)
}

/// Brackets the token counts of one reply in a `--tui` stream: `USAGE_MARK input output USAGE_MARK`.
/// A count the provider does not report is written as `-`.
pub const USAGE_MARK: u8 = 0x1f;

/// Writes one reply's token counts for the `--tui` screen.
fn write_usage(out: &mut impl Write, response: &delegate::Response) -> io::Result<()> {
    let count = |n: Option<u64>| n.map_or_else(|| "-".to_owned(), |n| n.to_string());
    out.write_all(&[USAGE_MARK])?;
    write!(
        out,
        "{} {}",
        count(response.input_tokens),
        count(response.output_tokens)
    )?;
    out.write_all(&[USAGE_MARK])
}

/// Brackets the provider in use for the `--tui` status line: `STATE_MARK name TAB model STATE_MARK`.
pub const STATE_MARK: u8 = 0x1d;

/// Writes the provider in use for the `--tui` status line.
fn write_state(out: &mut impl Write, provider: &dyn Provider) -> io::Result<()> {
    out.write_all(&[STATE_MARK])?;
    write!(out, "{}\t{}", provider.name(), provider.model())?;
    out.write_all(&[STATE_MARK])
}

/// Writes the estimated context in use for the `--tui` status line: `STATE_MARK ctx N STATE_MARK`.
fn write_context(out: &mut impl Write, tokens: usize) -> io::Result<()> {
    out.write_all(&[STATE_MARK])?;
    write!(out, "ctx {tokens}")?;
    out.write_all(&[STATE_MARK])
}

/// The line that opens and closes a block of lines sent as one message.
pub const BLOCK_FENCE: &str = "\"\"\"";

/// Joins a block of lines between two `"""` fence lines into one message, so a message can span
/// several lines. Lines outside a block pass through unchanged.
#[derive(Debug, Default)]
pub struct BlockReader {
    open: Option<Vec<String>>,
}

impl BlockReader {
    /// Feeds one line; returns the message it completes, if any.
    pub fn push(&mut self, line: String) -> Option<String> {
        match self.open.as_mut() {
            None if line.trim() == BLOCK_FENCE => {
                self.open = Some(Vec::new());
                None
            }
            None => Some(line),
            Some(_) if line.trim() == BLOCK_FENCE => self.finish(),
            Some(lines) => {
                lines.push(line);
                None
            }
        }
    }

    /// Ends the input: a block still open at the end is sent as it is.
    pub fn finish(&mut self) -> Option<String> {
        self.open.take().map(|lines| lines.join("\n"))
    }
}

/// Runs the read-eval loop over `input`, writing replies and notices to `out`. A failed call is
/// reported and does not end the session or enter the transcript.
fn load_mcp_servers(repo: &Path, user_dir: &Path) -> Result<Vec<chat_mcp::McpServer>, String> {
    let repo_value = crate::config::project::read_project_value(repo)?;
    let user_value = crate::config::project::read_config_dir(user_dir)?;
    let mut servers = chat_mcp::parse_servers(&repo_value, chat_hooks::Scope::Repo)?;
    servers.extend(chat_mcp::parse_servers(
        &user_value,
        chat_hooks::Scope::User,
    )?);
    Ok(servers)
}

fn reload_mcp_servers(
    current: &mut Vec<chat_mcp::McpServer>,
    repo: &Path,
    user_dir: &Path,
) -> Result<usize, String> {
    let servers = load_mcp_servers(repo, user_dir)?;
    let count = servers.len();
    *current = servers;
    Ok(count)
}

pub fn converse(
    mut provider: Box<dyn Provider>,
    open: &ProviderOpener<'_>,
    record: &DecisionRecorder<'_>,
    pending: &dyn chat_pending::PendingStore,
    mut settings: ChatSettings,
    input: impl BufRead + Send + 'static,
    out: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    let lang = settings.lang;
    let mut active =
        chat_roles::find(&settings.roles, &settings.role).unwrap_or_else(|| chat_roles::Role {
            name: chat_roles::DEFAULT_ROLE.to_owned(),
            ..chat_roles::Role::default()
        });
    for warning in chat_roles::system_text(&active, &settings.skills_dir).1 {
        writeln!(out, "{}", chat_text::warning(lang, &warning))?;
    }
    let lifecycle_data = [("session_id", settings.session_id.as_str())];
    let _ = fire_and_print(out, &settings, lang, "session.start", &lifecycle_data)?;
    if settings.turn_marks {
        write_state(out, provider.as_ref())?;
    }
    let mut transcript = Transcript::default();
    // The session goal is persisted with the transcript so a resumed run can continue it.
    let mut goal: Option<String> = None;
    let mut goal_gates: Vec<chat_history::GoalGate> = Vec::new();
    let mut goal_complete = false;
    let mut goal_paused = false;
    // `/timestamps` toggles `[HH:MM]` on `/history`. Session-only; not saved with the chat.
    let mut show_timestamps = false;
    let mut session_name = settings
        .resume
        .as_ref()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned());
    if let Some(path) = &settings.resume {
        match chat_history::load_with_state(path) {
            Ok((turns, saved_goal, saved_gates)) => {
                writeln!(out, "resumed {} turns from {}", turns.len(), path.display())?;
                transcript = Transcript::from_pairs(turns);
                goal = saved_goal;
                goal_gates = saved_gates;
            }
            Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?,
        }
    }
    // Number of automatic continuations spawned by the current user turn.
    let mut goal_continuations = 0usize;
    // Files the model wrote with --allow-writes, newest last, so /undo can restore them.
    let mut checkpoints: Vec<chat_tools::Checkpoint> = Vec::new();
    // Shadow store for undo. A chat without folder data cannot record checkpoints, so its writes are refused.
    let checkpoint_store: Result<chat_checkpoint::Shadow, String> = match settings
        .checkpoint_dir
        .clone()
        .or_else(chat_settings::SettingsStore::default_dir)
    {
        Some(dir) => chat_checkpoint::Shadow::open(&dir),
        None => Err("folder data Plaesy tidak ditemukan".to_owned()),
    };
    let checkpoint_fallback = chat_history::new_name();
    // Retention runs once per chat start. A failure only keeps more checkpoints, never fewer, so it is ignored.
    if let (Ok(store), Some(tools)) = (&checkpoint_store, settings.tools.as_ref()) {
        let policy = settings
            .checkpoint_dir
            .clone()
            .or_else(chat_settings::SettingsStore::default_dir)
            .map(|dir| chat_settings::SettingsStore::new(dir).checkpoint_policy())
            .unwrap_or_default();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let _ = store.prune_all(&tools.root, &policy, now);
    }
    let mut todos = chat_todo::Todos::default();
    // Skills loaded with `/skill` for this session only: name and the text sent as a system message.
    let mut session_skills: Vec<(String, String)> = Vec::new();
    // The proposal from `/learn`, kept until `/learn save` or the next `/learn`.
    let mut pending_learn: Option<chat_learn::Proposal> = None;
    // A reader thread forwards lines as they arrive, so lines typed while a reply is running wait
    // in the queue. A line starting with `!` is steered: it runs next, ahead of the other queued lines.
    let (sender, receiver) = mpsc::channel::<io::Result<String>>();
    thread::spawn(move || {
        let mut blocks = BlockReader::default();
        for line in input.lines() {
            let message = match line {
                Ok(line) => match blocks.push(line) {
                    Some(message) => Ok(message),
                    None => continue,
                },
                Err(err) => Err(err),
            };
            if sender.send(message).is_err() {
                return;
            }
        }
        if let Some(message) = blocks.finish() {
            let _ = sender.send(Ok(message));
        }
    });
    let mut queue: VecDeque<String> = VecDeque::new();
    if goal.is_some() {
        queue.push_back(format!(
            "{GOAL_CONTINUATION_PREFIX}Resume the active session goal. Inspect the current state, take the next concrete action, and report evidence."
        ));
    }
    // Each user line ends with one TURN_MARK, written at the top of the next pass, once its goal
    // continuations (synthetic lines) have all run. A handler that skips the end of the loop with
    // `continue` still closes its line this way.
    let mut awaiting_mark = false;
    loop {
        let continuation_queued = queue
            .front()
            .is_some_and(|line| line.starts_with(GOAL_CONTINUATION_PREFIX));
        if awaiting_mark && !continuation_queued {
            awaiting_mark = false;
            if settings.turn_marks {
                write_context(out, transcript.estimated_tokens())?;
                out.write_all(&[TURN_MARK])?;
                out.flush()?;
            }
        }
        if queue.is_empty() {
            match receiver.recv() {
                Ok(line) => queue.push_back(line?),
                Err(_) => break,
            }
        }
        while let Ok(line) = receiver.try_recv() {
            queue.push_back(line?);
        }
        let waiting = queue.len() - 1;
        let automatic_goal_turn = queue
            .front()
            .is_some_and(|line| line.starts_with(GOAL_CONTINUATION_PREFIX))
            && !queue.iter().any(|line| line.trim_start().starts_with('!'));
        // A queued user message wins over the synthetic continuation.
        let (mut line, automatic_goal_turn) =
            take_next_goal_or_user(&mut queue, automatic_goal_turn);
        if goal_paused && !line.starts_with('/') {
            // Explicit user input resumes a paused goal; slash commands remain control-plane only.
            goal_paused = false;
            goal_continuations = 0;
        }
        if automatic_goal_turn {
            if let Some(stripped) = line.strip_prefix(GOAL_CONTINUATION_PREFIX) {
                line = stripped.to_owned();
            }
        }
        // Resolve environment override per turn: operators can adjust it during a live session.
        let context_override = std::env::var(CONTEXT_WINDOW_ENV).ok();
        let (context_window, context_source) = context_window_from(context_override.as_deref());
        // A synthetic continuation belongs to the user line that started the chain, so it does not
        // close one of its own.
        if !automatic_goal_turn {
            awaiting_mark = true;
        }
        if waiting > 0 {
            writeln!(out, "{}", chat_text::queued(lang, waiting))?;
        }
        // `/goal <objective>` starts work on the objective at once, as Claude Code, Codex, and Hermes
        // do: the objective is sent as this turn, and the judge after the turn decides on more work.
        let input = match parse_input(&line) {
            Input::Goal(objective) if !objective.is_empty() && objective != "clear" => {
                writeln!(out, "{}", chat_text::goal_set(lang, &objective))?;
                goal = Some(objective.clone());
                goal_complete = false;
                goal_continuations = 0;
                Input::Message(objective)
            }
            other => other,
        };
        match input {
            Input::Empty => {}
            Input::Exit => break,
            Input::Clear => {
                transcript.clear();
                let _ = fire_and_print(out, &settings, lang, "session.reset", &lifecycle_data)?;
                writeln!(out, "{}", chat_text::history_cleared(lang))?;
            }
            Input::ProviderMissing => writeln!(out, "{}", chat_text::usage(lang, Usage::Provider))?,
            Input::Provider(name) => match open(&name) {
                Ok(next) => {
                    provider = next;
                    if settings.turn_marks {
                        write_state(out, provider.as_ref())?;
                    }
                    writeln!(out, "{}", chat_text::provider_switched(lang, &name))?;
                }
                Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?,
            },
            Input::Ask(rest) => match chat_pending::parse_ask(&rest) {
                Ok((question, options)) => match pending.ask(&question, &options) {
                    Ok(id) => writeln!(
                        out,
                        "{}",
                        chat_text::question_proposed(lang, &id, &question)
                    )?,
                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?,
                },
                Err(kind) => writeln!(out, "{}", chat_text::usage(lang, kind))?,
            },
            Input::ReloadMcp => {
                match reload_mcp_servers(
                    &mut settings.mcp_servers,
                    &settings.repo,
                    &settings.user_dir,
                ) {
                    Ok(count) => writeln!(out, "MCP configuration reloaded: {count} server(s)")?,
                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                }
            }
            Input::Mcp(rest) => {
                let result = if rest.is_empty() {
                    Ok(chat_mcp::list_all(
                        &settings.mcp_servers,
                        &settings.approved,
                    ))
                } else if let Some(call_args) = rest.strip_prefix("call ") {
                    let mut parts = call_args.trim().splitn(3, ' ');
                    match (parts.next(), parts.next()) {
                        (Some(server), Some(tool)) if !server.is_empty() && !tool.is_empty() => {
                            let json = parts.next().unwrap_or("{}");
                            match serde_json::from_str::<serde_json::Value>(json) {
                                Ok(_) if !chat_roles::tool_allowed(&active, tool) => {
                                    Err(format!("role {} does not allow tool {tool}", active.name))
                                }
                                Ok(arguments) => chat_mcp::call(
                                    &settings.mcp_servers,
                                    &settings.approved,
                                    server,
                                    tool,
                                    arguments,
                                ),
                                Err(err) => Err(format!("arguments must be JSON: {err}")),
                            }
                        }
                        _ => Err(chat_text::usage(lang, Usage::Mcp).to_owned()),
                    }
                } else {
                    Err(chat_text::usage(lang, Usage::Mcp).to_owned())
                };
                match result {
                    Ok(text) => writeln!(out, "{text}")?,
                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                }
            }
            Input::Role(name) => {
                if name.is_empty() {
                    let mut names: Vec<String> =
                        settings.roles.iter().map(|r| r.name.clone()).collect();
                    if !names.iter().any(|n| n == chat_roles::DEFAULT_ROLE) {
                        names.insert(0, chat_roles::DEFAULT_ROLE.to_owned());
                    }
                    let listing: Vec<String> = names
                        .iter()
                        .map(|n| {
                            if *n == active.name {
                                format!("* {n}")
                            } else {
                                format!("  {n}")
                            }
                        })
                        .collect();
                    writeln!(
                        out,
                        "{}",
                        listing.join(
                            "
"
                        )
                    )?;
                } else {
                    match chat_roles::find(&settings.roles, &name) {
                        None => writeln!(
                            out,
                            "{}",
                            chat_text::error(lang, &format!("unknown role {name}"))
                        )?,
                        Some(next) => {
                            if let Some(provider_name) = next.provider.clone() {
                                match open(&provider_name) {
                                    Ok(new_provider) => provider = new_provider,
                                    Err(err) => {
                                        writeln!(out, "{}", chat_text::error(lang, &err))?;
                                        continue;
                                    }
                                }
                            }
                            for warning in chat_roles::system_text(&next, &settings.skills_dir).1 {
                                writeln!(out, "{}", chat_text::warning(lang, &warning))?;
                            }
                            writeln!(out, "role: {}", next.name)?;
                            active = next;
                        }
                    }
                }
            }
            Input::Agent(rest) => {
                match agent_command(&settings.repo, &settings.agent_name, &rest) {
                    Ok(text) => writeln!(out, "{text}")?,
                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                }
            }
            Input::Mention(to, body) => match agent_command(
                &settings.repo,
                &settings.agent_name,
                &format!("send {to} {body}"),
            ) {
                Ok(text) => writeln!(out, "{text}")?,
                Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
            },
            Input::MentionMenu => {
                if settings.peers.is_empty() {
                    writeln!(
                        out,
                        "{}",
                        chat_text::error(lang, "no peers; add agent.peers to settings.json")
                    )?;
                } else if !settings.interactive {
                    let listing: Vec<String> =
                        settings.peers.iter().map(|p| format!("@{p}")).collect();
                    writeln!(out, "{}", listing.join(", "))?;
                } else {
                    let labels: Vec<String> =
                        settings.peers.iter().map(|p| format!("@{p}")).collect();
                    match dialoguer::Select::new()
                        .with_prompt("@")
                        .items(&labels)
                        .default(0)
                        .interact_opt()
                    {
                        Ok(Some(index)) => {
                            let name = settings.peers[index].clone();
                            let prompt = format!("@{name}");
                            match dialoguer::Input::<String>::new()
                                .with_prompt(prompt)
                                .interact_text()
                            {
                                Ok(body) if !body.trim().is_empty() => {
                                    match agent_command(
                                        &settings.repo,
                                        &settings.agent_name,
                                        &format!("send {name} {}", body.trim()),
                                    ) {
                                        Ok(text) => writeln!(out, "{text}")?,
                                        Err(err) => {
                                            writeln!(out, "{}", chat_text::error(lang, &err))?
                                        }
                                    }
                                }
                                _ => writeln!(out, "{}", chat_text::cancelled(lang))?,
                            }
                        }
                        _ => writeln!(out, "{}", chat_text::cancelled(lang))?,
                    }
                }
            }
            Input::Plugins => writeln!(
                out,
                "{}",
                chat_plugins::list(&settings.plugins, &settings.approved)
            )?,
            Input::Plugin(rest) => {
                let words: Vec<&str> = rest.split_whitespace().collect();
                let result = match words.as_slice() {
                    ["run", plugin, command, args @ ..] => {
                        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
                        chat_plugins::run(
                            &settings.plugins,
                            &settings.approved,
                            plugin,
                            command,
                            &args,
                            settings.timeout,
                        )
                    }
                    _ => Err(chat_text::usage(lang, Usage::Plugin).to_owned()),
                };
                match result {
                    Ok(text) => writeln!(out, "{text}")?,
                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                }
            }
            Input::Tasks => {
                let result = if settings.interactive {
                    chat_tasks::menu(&settings.repo, lang)
                } else {
                    Ok((
                        chat_tasks::render(lang, &chat_tasks::scan(&settings.repo)),
                        None,
                    ))
                };
                match result {
                    Ok((text, change)) => {
                        writeln!(out, "{text}")?;
                        if let Some(change) = change {
                            // A task change is already on disk, so a hook can only warn here.
                            fire_and_print(
                                out,
                                &settings,
                                lang,
                                "task.changed",
                                &[
                                    ("id", change.id.as_str()),
                                    ("from", change.from.as_str()),
                                    ("to", change.to.as_str()),
                                ],
                            )?;
                        }
                    }
                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                }
            }
            Input::GoalResume => {
                if let Some(current_goal) = goal.as_deref() {
                    goal_complete = false;
                    goal_paused = false;
                    goal_continuations = 0;
                    queue.retain(|item| !item.starts_with(GOAL_CONTINUATION_PREFIX));
                    queue.push_front(format!(
                        "{GOAL_CONTINUATION_PREFIX}Resume working toward the session goal: {current_goal}. Inspect current state, take the next concrete action, and report evidence."
                    ));
                    writeln!(out, "goal resumed: {current_goal}")?;
                } else {
                    writeln!(out, "no active goal to resume")?;
                }
            }
            Input::Goal(rest) => {
                if rest.is_empty() {
                    let text = match &goal {
                        Some(current) => chat_text::goal_set(lang, current),
                        None => chat_text::goal_none(lang).to_owned(),
                    };
                    writeln!(out, "{text}")?;
                } else if rest == "clear" {
                    goal = None;
                    queue.retain(|item| !item.starts_with(GOAL_CONTINUATION_PREFIX));
                    goal_gates.clear();
                    goal_complete = false;
                    goal_paused = false;
                    goal_continuations = 0;
                    writeln!(out, "{}", chat_text::goal_cleared(lang))?;
                } else {
                    queue.retain(|item| !item.starts_with(GOAL_CONTINUATION_PREFIX));
                    goal = Some(rest.clone());
                    goal_gates.clear();
                    goal_complete = false;
                    goal_paused = false;
                    goal_continuations = 0;
                    writeln!(out, "{}", chat_text::goal_set(lang, &rest))?;
                    queue.push_back(rest);
                }
            }
            Input::GoalGate(action) => {
                let mut parts = action.split_whitespace();
                match parts.next() {
                    Some("add") if goal.is_none() => {
                        writeln!(out, "cannot add a goal gate without an active goal")?;
                    }
                    Some("add") => {
                        let Some(command) = parts.next() else {
                            writeln!(out, "usage: /goal gate add <command> [args...]")?;
                            continue;
                        };
                        goal_gates.push(chat_history::GoalGate {
                            command: command.to_owned(),
                            args: parts.map(str::to_owned).collect(),
                        });
                        goal_complete = false;
                        goal_continuations = 0;
                        writeln!(out, "goal gate added: {}", goal_gates.len())?;
                    }
                    Some("list") => {
                        if goal_gates.is_empty() {
                            writeln!(out, "no goal gates configured")?;
                        }
                        for (index, gate) in goal_gates.iter().enumerate() {
                            writeln!(
                                out,
                                "{}: {} {}",
                                index + 1,
                                gate.command,
                                gate.args.join(" ")
                            )?;
                        }
                    }
                    Some("remove") => {
                        let index = parts.next().and_then(|value| value.parse::<usize>().ok());
                        match index.filter(|value| *value > 0) {
                            Some(index) if index <= goal_gates.len() => {
                                goal_gates.remove(index - 1);
                                goal_complete = false;
                                goal_continuations = 0;
                                writeln!(out, "goal gate removed: {index}")?;
                            }
                            _ => writeln!(out, "usage: /goal gate remove <number>")?,
                        }
                    }
                    Some("clear") => {
                        if !goal_gates.is_empty() {
                            goal_gates.clear();
                            goal_complete = false;
                            goal_continuations = 0;
                        }
                        writeln!(out, "goal gates cleared")?;
                    }
                    _ => writeln!(out, "usage: /goal gate <add|list|remove|clear> ...")?,
                }
            }
            Input::Subgoal(criteria) => {
                if let Some(current) = goal.as_mut() {
                    let (objective, existing) = current.split_once("\n- ").map_or(
                        (current.as_str(), Vec::new()),
                        |(objective, rest)| {
                            (
                                objective,
                                rest.split("\n- ").map(str::to_owned).collect::<Vec<_>>(),
                            )
                        },
                    );
                    match criteria.split_whitespace().collect::<Vec<_>>().as_slice() {
                        [] => {
                            if existing.is_empty() {
                                writeln!(out, "no subgoal criteria configured")?;
                            }
                            for (index, item) in existing.iter().enumerate() {
                                writeln!(out, "{}: {item}", index + 1)?;
                            }
                        }
                        ["clear"] => {
                            if existing.is_empty() {
                                writeln!(out, "no subgoal criteria to clear")?;
                            } else {
                                *current = objective.to_owned();
                                goal_complete = false;
                                goal_continuations = 0;
                                writeln!(out, "goal criteria cleared")?;
                            }
                        }
                        ["remove", index] => {
                            match index
                                .parse::<usize>()
                                .ok()
                                .filter(|index| *index > 0 && *index <= existing.len())
                            {
                                Some(index) => {
                                    let removed = existing[index - 1].clone();
                                    let remaining = existing.into_iter().enumerate().filter_map(
                                        |(position, item)| (position + 1 != index).then_some(item),
                                    );
                                    *current = std::iter::once(objective.to_owned())
                                        .chain(remaining.map(|item| format!("- {item}")))
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    goal_complete = false;
                                    goal_continuations = 0;
                                    writeln!(out, "goal criterion removed: {removed}")?;
                                }
                                None => writeln!(out, "usage: /subgoal remove <number>")?,
                            }
                        }
                        _ if criteria.is_empty() => {
                            writeln!(out, "usage: /subgoal <criteria|remove <number>|clear>")?
                        }
                        _ => {
                            let item = criteria.trim().to_owned();
                            current.push_str("\n- ");
                            current.push_str(&item);
                            goal_complete = false;
                            goal_continuations = 0;
                            writeln!(out, "goal criterion added: {item}")?;
                        }
                    }
                } else {
                    writeln!(out, "set an active goal first with /goal <objective>")?;
                }
            }
            Input::Compact => {
                compact_transcript(out, provider.as_ref(), &mut transcript, &settings)?;
            }
            Input::Skill(arg) => {
                if arg.is_empty() {
                    if session_skills.is_empty() {
                        writeln!(out, "tidak ada skill tambahan")?;
                    }
                    for (name, _) in &session_skills {
                        writeln!(out, "{name}")?;
                    }
                } else if arg == "clear" {
                    session_skills.clear();
                    writeln!(out, "skill tambahan dihapus")?;
                } else {
                    if !skill_stack_accepts(&session_skills, &arg) {
                        writeln!(
                            out,
                            "skill tambahan maksimal {MAX_STACKED_SKILLS}; /skill clear dulu"
                        )?;
                    } else {
                        match chat_roles::load_skill(&settings.skills_dir, &arg) {
                            Ok(text) => {
                                session_skills.retain(|(name, _)| name != &arg);
                                session_skills.push((arg.clone(), text));
                                writeln!(out, "skill dimuat: {arg}")?;
                            }
                            Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                        }
                    }
                }
            }
            Input::Bundle(name) => {
                if name.is_empty() {
                    writeln!(out, "pakai: /bundle <nama>")?;
                    continue;
                }
                match super::skill_bundles::invocation(&settings.skills_dir, &name) {
                    Ok((text, loaded)) => {
                        let label = format!("bundle:{name}");
                        session_skills.retain(|(existing, _)| existing != &label);
                        session_skills.push((label, text));
                        let bundle = super::skill_bundles::load(&settings.skills_dir, &name)?;
                        for skill in bundle.skills.iter().filter(|skill| !loaded.contains(skill)) {
                            writeln!(out, "skill bundle dilewati: {skill}")?;
                        }
                        writeln!(out, "bundle dimuat: {name} ({})", loaded.join(", "))?;
                    }
                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                }
            }
            Input::Find(query) => {
                let hits = chat_history::search(&chat_history::dir(&settings.repo), &query);
                if hits.is_empty() {
                    writeln!(out, "tidak ada yang cocok")?;
                }
                for hit in hits {
                    writeln!(out, "{}:{}  {}", hit.file, hit.line, hit.snippet)?;
                }
            }
            Input::Todo(arg) => {
                let text = todos.apply(&arg);
                writeln!(out, "{text}")?;
            }
            Input::Subagent(task) if task == "list" => {
                let records = chat_subagent::list(&settings.repo).unwrap_or_default();
                if records.is_empty() {
                    writeln!(out, "tidak ada subagent")?;
                } else {
                    for record in records {
                        writeln!(
                            out,
                            "{}  {}  {}  {}",
                            record["name"].as_str().unwrap_or("?"),
                            record["status"].as_str().unwrap_or("?"),
                            record["worktree"].as_str().unwrap_or("?"),
                            record["task"].as_str().unwrap_or("?")
                        )?;
                    }
                }
            }
            Input::Subagent(task) => match settings.tools.clone() {
                Some(tools) if tools.allow_writes && !task.is_empty() => {
                    let name = chat_subagent::new_name();
                    let dest = chat_subagent::dir(&settings.repo).join(&name);
                    match chat_subagent::create_worktree(&settings.repo, &dest) {
                        Ok(()) => {
                            let _ = chat_subagent::record(
                                &settings.repo,
                                chat_subagent::RunRecord {
                                    name: name.clone(),
                                    task: task.clone(),
                                    status: "running".to_owned(),
                                    worktree: dest.clone(),
                                },
                            );
                            let sub = chat_tools::Tools {
                                root: dest.clone(),
                                allow_writes: true,
                                require_approval: tools.require_approval,
                                web: tools.web,
                            };
                            let messages = vec![
                                Message::system(chat_tools::protocol(&sub)),
                                Message::system(
                                    "Kerjakan tugas ini di worktree terpisah ini saja.".to_owned(),
                                ),
                                Message::user(task.clone()),
                            ];
                            let request = Request {
                                prompt: String::new(),
                                max_output_tokens: settings.max_tokens,
                                timeout: settings.timeout,
                                dir: String::new(),
                            };
                            let mut undo = Vec::new();
                            let mut notes = String::new();
                            let result = chat_tools::run_turn_with_session_hooks(
                                provider.as_ref(),
                                &messages,
                                &request,
                                &sub,
                                &mut undo,
                                &mut |note| {
                                    notes.push_str(note);
                                    notes.push('\n');
                                },
                                &settings.hooks,
                                &settings.approved,
                                &settings.session_id,
                            );
                            let _ = out.write_all(notes.as_bytes());
                            match result {
                                Ok(response) => {
                                    let _ = chat_subagent::record(
                                        &settings.repo,
                                        chat_subagent::RunRecord {
                                            name: name.clone(),
                                            task: task.clone(),
                                            status: "completed".to_owned(),
                                            worktree: dest.clone(),
                                        },
                                    );
                                    writeln!(
                                        out,
                                        "{}\n[worktree] {}",
                                        response.text.trim(),
                                        dest.display()
                                    )?
                                }
                                Err(err) => {
                                    let _ = chat_subagent::record(
                                        &settings.repo,
                                        chat_subagent::RunRecord {
                                            name: name.clone(),
                                            task: task.clone(),
                                            status: "failed".to_owned(),
                                            worktree: dest.clone(),
                                        },
                                    );
                                    writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?;
                                }
                            }
                        }
                        Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                    }
                }
                Some(_) if !task.is_empty() => {
                    writeln!(out, "subagen butuh --tools dan --allow-writes")?;
                }
                _ => writeln!(out, "pakai: /subagent <tugas>")?,
            },
            Input::Resume(arg) => {
                let dir = chat_history::dir(&settings.repo);
                if arg.is_empty() {
                    let saved = chat_history::list(&dir);
                    if saved.is_empty() {
                        writeln!(out, "tidak ada sesi tersimpan")?;
                    }
                    for item in saved {
                        writeln!(out, "{}  {} giliran  {}", item.name, item.turns, item.first)?;
                    }
                } else if let Some(name) = arg.strip_prefix("delete ") {
                    match chat_history::delete(&dir, name.trim()) {
                        Ok(()) => writeln!(out, "dihapus: {}", name.trim())?,
                        Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                    }
                } else if arg == "clear" {
                    match chat_history::clear(&dir) {
                        Ok(count) => writeln!(out, "{count} sesi dihapus")?,
                        Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                    }
                } else {
                    match chat_history::check_name(&arg) {
                        Ok(()) => match chat_history::load_with_state(&dir.join(&arg)) {
                            Ok((turns, saved_goal, saved_gates)) => {
                                let count = turns.len();
                                transcript = Transcript::from_pairs(turns);
                                goal = saved_goal;
                                goal_gates = saved_gates;
                                goal_complete = false;
                                goal_continuations = 0;
                                session_name = Some(arg.clone());
                                writeln!(out, "dilanjutkan dari {arg}: {count} giliran")?;
                            }
                            Err(err) => {
                                writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?
                            }
                        },
                        Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                    }
                }
            }
            Input::Learn(arg) => {
                if arg == "save" {
                    match pending_learn.take() {
                        None => writeln!(out, "belum ada usulan; jalankan /learn dulu")?,
                        Some(proposal) => {
                            for lesson in &proposal.lessons {
                                let decision = Decision {
                                    title: "Pelajaran dari sesi chat".to_owned(),
                                    chosen: lesson.clone(),
                                    why: "disimpan lewat /learn save".to_owned(),
                                };
                                match record(&decision) {
                                    Ok(text) => writeln!(out, "{}", text.trim())?,
                                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                                }
                            }
                            if let Some(draft) = &proposal.skill {
                                match chat_learn::write_skill(&settings.skills_dir, draft) {
                                    Ok(true) => writeln!(out, "skill diperbarui: {}", draft.name)?,
                                    Ok(false) => writeln!(out, "skill dibuat: {}", draft.name)?,
                                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                                }
                            }
                        }
                    }
                } else if transcript.is_empty() {
                    writeln!(out, "belum ada percakapan untuk dipelajari")?;
                } else {
                    let messages = chat_learn::messages(transcript.history());
                    let request = Request {
                        prompt: String::new(),
                        max_output_tokens: settings.max_tokens,
                        timeout: settings.timeout,
                        dir: String::new(),
                    };
                    match delegate::run_messages(provider.as_ref(), &messages, &request) {
                        Ok(response) => match chat_learn::parse(&response.text) {
                            Ok(proposal) => {
                                writeln!(out, "usulan pelajaran:")?;
                                for lesson in &proposal.lessons {
                                    writeln!(out, "- {lesson}")?;
                                }
                                match &proposal.skill {
                                    Some(draft) => writeln!(
                                        out,
                                        "usulan skill: {} - {}",
                                        draft.name, draft.description
                                    )?,
                                    None => writeln!(out, "tanpa skill baru")?,
                                }
                                writeln!(out, "ketik /learn save untuk menyimpan")?;
                                pending_learn = Some(proposal);
                            }
                            Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                        },
                        Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?,
                    }
                }
            }
            Input::Model(name) => {
                let loaded = super::delegate::load_delegate_config(&settings.repo)
                    .map(|cfg| cfg.providers)
                    .map_err(|err| err.to_string());
                match loaded {
                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                    Ok(providers) if name.is_empty() => {
                        writeln!(out, "{}", chat_model::render(&providers, provider.name()))?;
                        writeln!(out, "{}", chat_model::hint(lang))?;
                    }
                    Ok(providers) => {
                        let picked = chat_model::parse(&name, &providers, provider.name())
                            .and_then(|pick| {
                                let next = open(&pick.target())?;
                                chat_model::save(&settings.repo, &providers, &pick)?;
                                Ok(next)
                            });
                        match picked {
                            Ok(next) => {
                                provider = next;
                                writeln!(
                                    out,
                                    "provider: {}  model: {}",
                                    provider.name(),
                                    provider.model()
                                )?;
                            }
                            Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                        }
                    }
                }
            }
            Input::Undo(arg) => {
                let session = session_name
                    .clone()
                    .unwrap_or_else(|| checkpoint_fallback.clone());
                // `/undo` restores the newest checkpoint; `/undo <file>` one file; `/undo diff` shows the change.
                let (target, force) = match arg.strip_suffix("--force") {
                    Some(rest) => (rest.trim().to_owned(), true),
                    None => (arg.trim().to_owned(), false),
                };
                let line = match (&checkpoint_store, settings.tools.as_ref()) {
                    (Ok(store), Some(tools)) if target == "diff" => store
                        .diff(&tools.root, &session)
                        .unwrap_or_else(|reason| chat_text::error(lang, &reason)),
                    (Ok(store), Some(tools)) if target.is_empty() => {
                        match store.undo(&tools.root, &session, force) {
                            Ok(report) => {
                                // The transcript follows the files only when nothing was left behind.
                                if report.skipped.is_empty() {
                                    transcript.pop_last_exchange();
                                }
                                chat_checkpoint::summary(&report)
                            }
                            Err(reason) => chat_text::error(lang, &reason),
                        }
                    }
                    (Ok(store), Some(tools)) => {
                        match store.undo_file(&tools.root, &session, &target, force) {
                            Ok(report) => chat_checkpoint::summary(&report),
                            Err(reason) => chat_text::error(lang, &reason),
                        }
                    }
                    (Err(reason), _) => chat_text::error(lang, reason),
                    (_, None) => "tools tidak aktif, tidak ada yang bisa dibatalkan".to_owned(),
                };
                writeln!(out, "{line}")?;
            }
            Input::Version => {
                writeln!(
                    out,
                    "Plaesy {} ({}-{})",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS,
                    std::env::consts::ARCH
                )?;
            }
            Input::ContextAll => {
                let (system, _) = chat_roles::system_text(&active, &settings.skills_dir);
                let identity = chat_context::soul_context_with_budget(
                    &settings.user_dir,
                    chat_context::MAX_TOTAL_CONTEXT_BYTES,
                );
                let project = chat_context::agents_context(&settings.repo);
                let skills: Vec<String> = session_skills
                    .iter()
                    .map(|(_, text)| text.clone())
                    .collect();
                let rows = context_categories(&[
                    (
                        "system",
                        system
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ),
                    ("identity", identity.unwrap_or_default()),
                    ("project", project.unwrap_or_default()),
                    ("session skills", skills.join("\n")),
                    (
                        "conversation",
                        transcript
                            .history()
                            .iter()
                            .map(|m| m.content.as_str())
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ),
                ]);
                for (label, tokens) in rows {
                    writeln!(out, "{label}: ~{tokens} token")?;
                }
            }
            Input::Context => {
                let used = transcript.estimated_tokens();
                writeln!(
                    out,
                    "{}",
                    chat_text::context_usage(lang, used, context_window, context_source)
                )?;
                let mut context_findings = chat_context::soul_context_findings(&settings.user_dir);
                context_findings.extend(chat_context::agents_context_findings(&settings.repo));
                context_findings.sort_unstable();
                context_findings.dedup();
                if let Some(warning) = chat_text::soul_context_warning(lang, &context_findings) {
                    writeln!(out, "{warning}")?;
                }
                let project_context = chat_context::agents_context(&settings.repo);
                writeln!(
                    out,
                    "{}",
                    chat_text::project_context_status(
                        lang,
                        project_context.as_deref().map_or(0, str::len),
                        project_context.is_some(),
                    )
                )?;
            }
            Input::Timestamps(arg) => match arg.as_str() {
                "" => {
                    show_timestamps = !show_timestamps;
                    writeln!(
                        out,
                        "timestamps {}",
                        if show_timestamps { "on" } else { "off" }
                    )?;
                }
                "on" => {
                    show_timestamps = true;
                    writeln!(out, "timestamps on")?;
                }
                "off" => {
                    show_timestamps = false;
                    writeln!(out, "timestamps off")?;
                }
                "status" => {
                    writeln!(
                        out,
                        "timestamps {}",
                        if show_timestamps { "on" } else { "off" }
                    )?;
                }
                _ => writeln!(out, "usage: /timestamps [on|off|status]")?,
            },
            Input::History => {
                for (index, message) in transcript.history().iter().enumerate() {
                    let stamp = if show_timestamps {
                        hhmm_stamp(transcript.timestamp(index))
                    } else {
                        String::new()
                    };
                    writeln!(out, "{stamp}[{}] {}", message.role, message.content)?;
                }
                if transcript.is_empty() {
                    writeln!(out, "belum ada percakapan")?;
                }
            }
            Input::Providers => {
                if settings.providers.is_empty() {
                    writeln!(out, "{}", chat_text::no_providers(lang))?;
                }
                for entry in &settings.providers {
                    writeln!(
                        out,
                        "{}",
                        chat_text::provider_line(
                            lang,
                            &entry.name,
                            entry.enabled,
                            entry.billable,
                            entry.name == provider.name(),
                        )
                    )?;
                }
            }
            Input::Lsp(rest) => {
                let (action, target) = rest.split_once(' ').unwrap_or((rest.as_str(), ""));
                let result = chat_lsp::run(
                    &settings.lsp_servers,
                    &settings.approved,
                    &settings.repo,
                    action,
                    target.trim(),
                );
                match result {
                    Ok(text) => writeln!(out, "{text}")?,
                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err))?,
                }
            }
            Input::Debug => {
                let repo = settings.repo.display().to_string();
                let timeout = format!("{:?}", settings.timeout);
                let facts = chat_text::DebugFacts {
                    version: env!("CARGO_PKG_VERSION"),
                    provider: provider.name(),
                    role: &active.name,
                    repo: &repo,
                    agent: &settings.agent_name,
                    turns: transcript.len(),
                    goal_set: goal.is_some(),
                    hooks: settings.hooks.len(),
                    mcp_servers: settings.mcp_servers.len(),
                    plugins: settings.plugins.len(),
                    roles: settings.roles.len(),
                    peers: settings.peers.len(),
                    advisor: settings.advisor.as_deref(),
                    council: settings.council.len(),
                    timeout: &timeout,
                    max_tokens: settings.max_tokens,
                };
                writeln!(out, "{}", chat_text::debug_report(lang, &facts))?;
            }
            Input::Advisor(question) => {
                if question.is_empty() {
                    writeln!(out, "{}", chat_text::advisor_usage(lang))?;
                    continue;
                }
                let Some(name) = settings.advisor.clone() else {
                    writeln!(out, "{}", chat_text::advisor_not_set(lang))?;
                    continue;
                };
                let advisor = match open(&name) {
                    Ok(advisor) => advisor,
                    Err(err) => {
                        writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?;
                        continue;
                    }
                };
                // The advisor sees the whole conversation so far, then the question.
                let mut messages = vec![Message::system(
                    "Anda adalah reviewer. Tinjau percakapan berikut dan jawab pertanyaan \
                     terakhir dengan jujur: sebutkan risiko, celah, dan langkah yang disarankan."
                        .to_owned(),
                )];
                messages.extend(transcript.history());
                messages.push(Message::user(question));
                let request = Request {
                    prompt: String::new(),
                    max_output_tokens: settings.max_tokens,
                    timeout: settings.timeout,
                    dir: String::new(),
                };
                match delegate::run_messages(advisor.as_ref(), &messages, &request) {
                    Ok(response) => {
                        writeln!(out, "[advisor {name}]")?;
                        writeln!(out, "{}", response.text)?;
                    }
                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?,
                }
            }
            Input::Council(question) => {
                if question.is_empty() {
                    writeln!(out, "{}", chat_text::council_usage(lang))?;
                    continue;
                }
                if settings.council.is_empty() {
                    writeln!(out, "{}", chat_text::council_empty(lang))?;
                    continue;
                }
                let request = Request {
                    prompt: String::new(),
                    max_output_tokens: settings.max_tokens,
                    timeout: settings.timeout,
                    dir: String::new(),
                };
                // Each member answers alone, without the conversation, so the answers stay independent.
                for name in settings.council.clone() {
                    let member = match open(&name) {
                        Ok(member) => member,
                        Err(err) => {
                            writeln!(out, "[{name}] {}", chat_text::error(lang, &err.to_string()))?;
                            continue;
                        }
                    };
                    let messages = vec![Message::user(question.clone())];
                    match delegate::run_messages(member.as_ref(), &messages, &request) {
                        Ok(response) => {
                            writeln!(out, "[{name}]")?;
                            writeln!(out, "{}", response.text)?;
                        }
                        Err(err) => {
                            writeln!(out, "[{name}] {}", chat_text::error(lang, &err.to_string()))?
                        }
                    }
                }
            }
            Input::Pending => match pending.menu() {
                Ok(text) => writeln!(out, "{text}")?,
                Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?,
            },
            Input::Pick(rest) => match chat_pending::parse_pick(&rest) {
                Ok((id, choice)) => match pending.answer(&id, choice) {
                    Ok(text) => writeln!(out, "{text}")?,
                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?,
                },
                Err(kind) => writeln!(out, "{}", chat_text::usage(lang, kind))?,
            },
            Input::Decisions(text) => {
                if text.is_empty() {
                    match pending.decisions_menu() {
                        Ok(list) => writeln!(out, "{list}")?,
                        Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?,
                    }
                } else if let Some(rest) = text.strip_prefix("update ") {
                    match rest.trim().split_once(' ') {
                        Some((id, new_text)) if !new_text.trim().is_empty() => {
                            match pending.update(id, new_text.trim()) {
                                Ok(done) => writeln!(out, "{done}")?,
                                Err(err) => {
                                    writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?
                                }
                            }
                        }
                        _ => writeln!(out, "{}", chat_text::usage(lang, Usage::DecisionsUpdate))?,
                    }
                } else if text == "delete" {
                    writeln!(out, "{}", chat_text::usage(lang, Usage::DecisionsDelete))?;
                } else if let Some(id) = text.strip_prefix("delete ") {
                    match pending.archive(id.trim()) {
                        Ok(done) => writeln!(out, "{done}")?,
                        Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?,
                    }
                } else {
                    let decision = Decision {
                        title: text.clone(),
                        chosen: text,
                        why: String::new(),
                    };
                    match record(&decision) {
                        Ok(saved) => {
                            writeln!(out, "{}", chat_text::decision_saved(lang, saved.trim()))?;
                            fire_and_print(
                                out,
                                &settings,
                                lang,
                                "decision.saved",
                                &[("saved", saved.trim())],
                            )?;
                        }
                        Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?,
                    }
                }
            }
            Input::Decision(rest) => match parse_decision(&rest) {
                Ok(decision) => match record(&decision) {
                    Ok(saved) => {
                        writeln!(out, "{}", chat_text::decision_saved(lang, saved.trim()))?;
                        fire_and_print(
                            out,
                            &settings,
                            lang,
                            "decision.saved",
                            &[("saved", saved.trim())],
                        )?;
                    }
                    Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?,
                },
                Err(kind) => writeln!(out, "{}", chat_text::usage(lang, kind))?,
            },
            Input::Message(text) => {
                let (stacked, instruction) = split_stacked_skills(&text, |name| {
                    chat_roles::load_skill(&settings.skills_dir, name).ok()
                });
                let text = if stacked.is_empty() {
                    text
                } else {
                    let names: Vec<&str> = stacked.iter().map(|(name, _)| name.as_str()).collect();
                    let blocks: Vec<&str> = stacked.iter().map(|(_, body)| body.as_str()).collect();
                    let header = format!("[Stacked skills: {}]", names.join(", "));
                    let mut parts = vec![header];
                    parts.extend(blocks.into_iter().map(str::to_owned));
                    if !instruction.is_empty() {
                        parts.push(instruction.to_owned());
                    }
                    parts.join("\n\n")
                };
                let text = match chat_context::expand_file_references(&text, &settings.repo) {
                    Ok(text) => text,
                    Err(error) => {
                        writeln!(out, "{}", chat_text::error(lang, &error))?;
                        continue;
                    }
                };
                if !automatic_goal_turn {
                    goal_continuations = 0;
                }
                // Compact before a turn that would fill the window, so the next reply still fits.
                let limit = context_window * AUTO_COMPACT_PERCENT / 100;
                if !transcript.is_empty()
                    && transcript.estimated_tokens() + estimate_tokens(&text) > limit
                {
                    writeln!(out, "{}", chat_text::auto_compacting(lang))?;
                    compact_transcript(out, provider.as_ref(), &mut transcript, &settings)?;
                }
                let request = Request {
                    prompt: String::new(),
                    max_output_tokens: settings.max_tokens,
                    timeout: settings.timeout,
                    dir: String::new(),
                };
                if let Some(reason) = fire_and_print(
                    out,
                    &settings,
                    lang,
                    "message.before_send",
                    &[("text", &text)],
                )? {
                    trace::event("chat.turn.refused", json!({ "reason": reason }));
                    writeln!(out, "{}", chat_text::error(lang, &reason))?;
                    continue;
                }
                if let Some(tools) = settings.tools.as_ref().filter(|tools| tools.allow_writes) {
                    let session = session_name
                        .clone()
                        .unwrap_or_else(|| checkpoint_fallback.clone());
                    let recorded = match &checkpoint_store {
                        Ok(store) => store.record(&tools.root, &session, "sebelum giliran"),
                        Err(reason) => Err(reason.clone()),
                    };
                    if let Err(reason) = recorded {
                        // A write without a checkpoint could not be undone, so the turn does not run.
                        writeln!(out, "{}", chat_text::error(lang, &reason))?;
                        continue;
                    }
                }
                let (system, _) = chat_roles::system_text(&active, &settings.skills_dir);
                let mut messages: Vec<Message> = system.into_iter().map(Message::system).collect();
                let fixed_bytes = messages
                    .iter()
                    .map(|message| message.content.len())
                    .sum::<usize>();
                let mut remaining =
                    chat_context::MAX_TOTAL_CONTEXT_BYTES.saturating_sub(fixed_bytes);
                if let Some(identity) =
                    chat_context::soul_context_with_budget(&settings.user_dir, remaining)
                {
                    remaining = remaining.saturating_sub(identity.len());
                    messages.insert(0, Message::system(identity));
                }
                if let Some(context) =
                    chat_context::agents_context_with_limit(&settings.repo, remaining)
                {
                    messages.push(Message::system(context));
                }
                if let Some(goal) = &goal {
                    messages.push(Message::system(format!("Goal sesi ini: {goal}")));
                }
                // Stated as fact, so the model does not claim the chat is only in memory.
                if let Some(dir) = &settings.chats_dir {
                    messages.push(Message::system(format!(
                        "Percakapan ini disimpan ke {} saat sesi berakhir, dan bisa dilanjutkan dengan /resume.",
                        dir.display()
                    )));
                }
                messages.extend(session_skill_messages(&session_skills));
                messages.extend(transcript.messages(&text));
                // Text goes out as the provider produces it, so a long reply shows while it is written.
                let mut printed = false;
                trace::event(
                    "chat.turn.sent",
                    json!({
                        "provider": provider.name(),
                        "model": provider.model(),
                        "chars": text.chars().count(),
                        "messages": messages.len(),
                    }),
                );
                let result = match settings.tools.as_ref() {
                    // With tools the reply is written after its tool rounds finish, so it is not streamed.
                    Some(tools) => {
                        messages.insert(0, Message::system(chat_tools::protocol(tools)));
                        let mut notes = String::new();
                        let result = chat_tools::run_turn_with_session_hooks(
                            provider.as_ref(),
                            &messages,
                            &request,
                            tools,
                            &mut checkpoints,
                            &mut |note| {
                                notes.push_str(note);
                                notes.push('\n');
                            },
                            &settings.hooks,
                            &settings.approved,
                            &settings.session_id,
                        );
                        // Every file the turn changed, including through `terminal`, is the agent's write.
                        if let Ok(store) = &checkpoint_store {
                            checkpoints.clear();
                            let session = session_name
                                .clone()
                                .unwrap_or_else(|| checkpoint_fallback.clone());
                            if let Err(reason) = store.settle(&tools.root, &session) {
                                writeln!(out, "{}", chat_text::error(lang, &reason))?;
                            }
                        }
                        let _ = out.write_all(notes.as_bytes());
                        if let Ok(response) = &result {
                            printed = !response.text.is_empty();
                            let _ = out.write_all(response.text.as_bytes());
                            let _ = out.flush();
                        }
                        result
                    }
                    None => {
                        // Final-output transforms need the assembled reply, so buffer streaming
                        // whenever a transform hook is configured.
                        let has_transform = settings
                            .hooks
                            .iter()
                            .any(|hook| hook.event == "transform_llm_output");
                        let llm_data: BTreeMap<String, String> = [
                            ("provider".to_owned(), provider.name().to_owned()),
                            ("message_count".to_owned(), messages.len().to_string()),
                            (
                                "prompt_chars".to_owned(),
                                messages
                                    .iter()
                                    .map(|message| message.content.len())
                                    .sum::<usize>()
                                    .to_string(),
                            ),
                        ]
                        .into_iter()
                        .collect();
                        let before_llm = chat_hooks::fire(
                            &settings.hooks,
                            &settings.approved,
                            "pre_llm_call",
                            &llm_data,
                        );
                        for warning in before_llm.warnings {
                            writeln!(out, "{}", chat_text::warning(lang, &warning))?;
                        }
                        let response = if let Some(error) = before_llm.blocked {
                            Err(crate::delegate::DelegateError::terminal(format!(
                                "model call blocked: {error}"
                            )))
                        } else {
                            let response = delegate::run_messages_streaming(
                                provider.as_ref(),
                                &messages,
                                &request,
                                &mut |chunk| {
                                    if !has_transform {
                                        printed |= !chunk.is_empty();
                                        let _ = out.write_all(chunk.as_bytes());
                                        let _ = out.flush();
                                    }
                                },
                            );
                            let mut after_data = llm_data;
                            if let Ok(response) = &response {
                                after_data.insert(
                                    "output_chars".to_owned(),
                                    response.text.len().to_string(),
                                );
                            }
                            let after_llm = chat_hooks::fire(
                                &settings.hooks,
                                &settings.approved,
                                "post_llm_call",
                                &after_data,
                            );
                            for warning in after_llm.warnings {
                                writeln!(out, "{}", chat_text::warning(lang, &warning))?;
                            }
                            response
                        };
                        match response {
                            Ok(mut response) if has_transform => {
                                let mut data = BTreeMap::new();
                                data.insert("response_text".to_owned(), response.text.clone());
                                data.insert("model".to_owned(), provider.model().to_owned());
                                data.insert("platform".to_owned(), provider.name().to_owned());
                                data.insert("session_id".to_owned(), String::new());
                                let (transformed, warnings) = chat_hooks::transform_text(
                                    &settings.hooks,
                                    &settings.approved,
                                    "transform_llm_output",
                                    &data,
                                    &response.text,
                                );
                                for warning in warnings {
                                    writeln!(out, "{}", chat_text::warning(lang, &warning))?;
                                }
                                response.text = transformed;
                                printed = !response.text.is_empty();
                                let _ = out.write_all(response.text.as_bytes());
                                let _ = out.flush();
                                Ok(response)
                            }
                            result => result,
                        }
                    }
                };
                match result {
                    Ok(response) => {
                        trace::event(
                            "chat.turn.ok",
                            json!({
                                "provider": response.provider,
                                "wall_ms": response.wall_ms,
                                "chars": response.text.chars().count(),
                                "empty": response.text.trim().is_empty(),
                                "streamed": printed,
                            }),
                        );
                        writeln!(out)?;
                        if response.text.trim().is_empty() {
                            writeln!(out, "{}", chat_text::empty_reply(lang))?;
                        }
                        if settings.turn_marks {
                            write_usage(out, &response)?;
                        }
                        fire_and_print(
                            out,
                            &settings,
                            lang,
                            "message.after_reply",
                            &[("text", &text), ("reply", &response.text)],
                        )?;
                        transcript.push(Role::User, text);
                        transcript.push(Role::Assistant, response.text);
                        if transcript.uncompacted_assistant_words() >= MICRO_COMPACT_WORD_THRESHOLD
                        {
                            micro_compact_transcript(
                                out,
                                provider.as_ref(),
                                &mut transcript,
                                &settings,
                            )?;
                        }
                        if !goal_complete {
                            if let Some(current_goal) = goal.as_deref() {
                                let gate_result = run_goal_gates(&settings, &goal_gates);
                                if let Err(err) = gate_result {
                                    writeln!(
                                        out,
                                        "goal quality gate failed; judge skipped: {err}"
                                    )?;
                                    if goal_continuations < MAX_GOAL_CONTINUATIONS {
                                        goal_continuations += 1;
                                        queue.push_back(format!(
                                            "{GOAL_CONTINUATION_PREFIX}A configured goal quality gate failed. Review the gate failure below, fix the underlying issue, and continue toward the session goal.\n\n{err}"
                                        ));
                                    } else {
                                        goal_paused = true;
                                        writeln!(
                                            out,
                                            "goal paused: continuation limit reached; use /goal resume to continue"
                                        )?;
                                    }
                                } else if goal_paused {
                                    // Paused goal runs only after explicit resume/user input reset its budget.
                                } else {
                                    match assess_goal(
                                        provider.as_ref(),
                                        &transcript,
                                        current_goal,
                                        &settings,
                                    ) {
                                        Ok(true) => {
                                            writeln!(out, "goal complete: {current_goal}")?;
                                            goal_complete = true;
                                            goal_continuations = 0;
                                        }
                                        Ok(false)
                                            if goal_continuations < MAX_GOAL_CONTINUATIONS =>
                                        {
                                            goal_continuations += 1;
                                            writeln!(
                                                out,
                                                "goal incomplete; continuing automatically ({}/{})",
                                                goal_continuations, MAX_GOAL_CONTINUATIONS
                                            )?;
                                            queue.push_back(format!(
                                            "{GOAL_CONTINUATION_PREFIX}Continue working toward the session goal. Inspect the current state, take the next concrete action, and report evidence."
                                        ));
                                        }
                                        Ok(false) => {
                                            goal_paused = true;
                                            writeln!(
                                                out,
                                                "goal paused: continuation limit reached; use /goal resume to continue"
                                            )?;
                                        }
                                        Err(err) => {
                                            // A judge failure is inconclusive, not evidence that the
                                            // goal is complete. Fail open and let the continuation
                                            // budget bound automatic work.
                                            if goal_continuations < MAX_GOAL_CONTINUATIONS {
                                                goal_continuations += 1;
                                                writeln!(
                                                    out,
                                                    "goal judge failed; continuing without judgment ({}/{}) : {err}",
                                                    goal_continuations, MAX_GOAL_CONTINUATIONS
                                                )?;
                                                queue.push_back(format!(
                                                    "{GOAL_CONTINUATION_PREFIX}The goal judge was unavailable or returned an invalid result. Continue working toward the session goal, take the next concrete action, and report evidence."
                                                ));
                                            } else {
                                                writeln!(
                                                    out,
                                                    "goal judge failed and continuation limit reached; waiting for your next instruction: {err}"
                                                )?;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Err(err) => {
                        trace::event(
                            "chat.turn.error",
                            json!({ "provider": provider.name(), "error": err.to_string() }),
                        );
                        if printed {
                            writeln!(out)?;
                        }
                        writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?;
                    }
                }
            }
        }
        out.flush()?;
    }
    if settings.learn && !transcript.is_empty() {
        learn_from_session(out, provider.as_ref(), &transcript, &settings, record)?;
    }
    if let Some(dir) = &settings.chats_dir {
        if !transcript.is_empty() {
            let name = session_name.clone().unwrap_or_else(chat_history::new_name);
            match chat_history::save_with_state(
                dir,
                &name,
                &transcript.pairs(),
                (!goal_complete).then_some(goal.as_deref()).flatten(),
                &goal_gates,
            ) {
                Ok(path) => {
                    writeln!(out, "saved chat: {}", path.display())?;
                    // The first save gives the session its id; checkpoints taken before it move under that id.
                    if session_name.is_none() {
                        if let (Ok(store), Some(tools)) =
                            (&checkpoint_store, settings.tools.as_ref())
                        {
                            if let Err(reason) =
                                store.rename_session(&tools.root, &checkpoint_fallback, &name)
                            {
                                writeln!(out, "{}", chat_text::error(lang, &reason))?;
                            }
                        }
                    }
                }
                Err(err) => writeln!(out, "{}", chat_text::error(lang, &err.to_string()))?,
            }
        }
    }
    let _ = fire_and_print(out, &settings, lang, "session.end", &lifecycle_data)?;
    let _ = fire_and_print(out, &settings, lang, "session.finalize", &lifecycle_data)?;
    Ok(())
}

pub fn run(args: &Args) -> CliResult {
    // The user's `.plaesy` folder: `config.toml`, or `settings.json` until it is migrated.
    let user_dir = dirs::home_dir()
        .ok_or("home directory is not available")?
        .join(".plaesy");
    let user_settings =
        crate::config::project::read_config_dir(&user_dir).unwrap_or(serde_json::Value::Null);
    // Project settings: `.plaesy/config.toml`, or `settings.json` until it is migrated.
    let repo_settings = crate::config::project::read_project_value_or_null(&args.path);
    let lang = chat_text::resolve(args.lang.as_deref(), &user_dir)?;
    let mut hooks = chat_hooks::parse_hooks(&repo_settings, chat_hooks::Scope::Repo)?;
    hooks.extend(chat_hooks::parse_hooks(
        &user_settings,
        chat_hooks::Scope::User,
    )?);
    let approved = chat_hooks::load_approved(&user_dir.join("approved-hooks.json"));
    let roles = chat_roles::merge(
        chat_roles::parse_roles(&user_settings)?,
        chat_roles::parse_roles(&repo_settings)?,
    );
    let role_name = args
        .role
        .clone()
        .unwrap_or_else(|| chat_roles::DEFAULT_ROLE.to_owned());
    let active_role =
        chat_roles::find(&roles, &role_name).ok_or_else(|| format!("unknown role {role_name}"))?;
    let home = dirs::home_dir().ok_or("home directory is not available")?;
    let skills_dir = super::skills::store_dir(&home);
    let peers: Vec<String> = user_settings
        .clone()
        .get("agent")
        .and_then(|agent| agent.get("peers"))
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let agent_name = args.agent.clone().unwrap_or_else(|| {
        user_settings
            .clone()
            .get("agent")
            .and_then(|agent| agent.get("name"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("chat")
            .to_owned()
    });
    let (mut plugins, mut problems) = chat_plugins::discover(
        &home.join(".plaesy").join("plugins"),
        chat_hooks::Scope::User,
    );
    let (repo_plugins, repo_problems) = chat_plugins::discover(
        &args.path.join(".plaesy").join("plugins"),
        chat_hooks::Scope::Repo,
    );
    plugins.extend(repo_plugins);
    problems.extend(repo_problems);
    for problem in &problems {
        eprintln!("plugin skipped: {problem}");
    }
    let mut mcp_servers = chat_mcp::parse_servers(&repo_settings, chat_hooks::Scope::Repo)?;
    mcp_servers.extend(chat_mcp::parse_servers(
        &user_settings,
        chat_hooks::Scope::User,
    )?);
    let cfg = super::delegate::load_delegate_config(&args.path)?;
    let timeout = crate::reach::duration::parse(&args.timeout)
        .ok_or_else(|| format!("invalid --timeout {:?}", args.timeout))?;
    let getenv: Getenv = Arc::new(|name: &str| std::env::var(name).ok());
    let name = if !args.provider.is_empty() {
        args.provider.clone()
    } else if let Some(provider_name) = &active_role.provider {
        provider_name.clone()
    } else {
        default_provider(&cfg)?
    };
    let mut lsp_servers = chat_lsp::parse_servers(&repo_settings, chat_hooks::Scope::Repo)?;
    lsp_servers.extend(chat_lsp::parse_servers(
        &user_settings,
        chat_hooks::Scope::User,
    )?);
    // `chat.advisor` names the reviewer for /advisor; the repository setting wins over the user's.
    let advisor = [&repo_settings, &user_settings]
        .into_iter()
        .find_map(|settings| {
            settings
                .get("chat")
                .and_then(|chat| chat.get("advisor"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        });
    // `chat.web` allows the web_fetch tool. Off by default; the repository setting wins over the user's.
    let web = [&repo_settings, &user_settings]
        .into_iter()
        .find_map(|settings| {
            settings
                .get("chat")
                .and_then(|chat| chat.get("web"))
                .and_then(serde_json::Value::as_bool)
        })
        .unwrap_or(false);
    let provider = open_provider(&cfg, &name, args.confirm, &getenv)?;
    let open = |next: &str| open_provider(&cfg, next, args.confirm, &getenv);

    // Without --vault, the menus and saved decisions use the vault in settings (`watch_dir`).
    let vault = args.vault.clone().or_else(|| {
        user_settings
            .clone()
            .get("watch_dir")
            .and_then(serde_json::Value::as_str)
            .map(PathBuf::from)
    });
    let record_vault = vault.clone();
    let record = move |decision: &Decision| record_decision(decision, record_vault.as_deref());

    // The menus need a terminal and the line prompt; the full-screen view draws its own screen.
    let interactive = std::io::IsTerminal::is_terminal(&io::stdin()) && !args.tui;
    let project = args.project.clone();
    let settings = ChatSettings {
        timeout,
        max_tokens: args.max_tokens,
        lang,
        user_dir: user_dir.clone(),
        session_id: format!(
            "cli-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos()),
        ),
        repo: args.path.clone(),
        interactive: std::io::IsTerminal::is_terminal(&io::stdin()),
        hooks: hooks.clone(),
        approved: approved.clone(),
        mcp_servers: mcp_servers.clone(),
        roles: roles.clone(),
        role: active_role.name.clone(),
        skills_dir: skills_dir.clone(),
        tools: (!args.no_tools).then(|| chat_tools::Tools {
            root: args.path.clone(),
            allow_writes: args.allow_writes,
            require_approval: args.supervised,
            web,
        }),
        chats_dir: (!args.no_save).then(|| chat_history::dir(&args.path)),
        checkpoint_dir: None,
        resume: args
            .resume
            .as_ref()
            .map(|name| chat_history::dir(&args.path).join(name)),
        learn: args.learn,
        plugins: plugins.clone(),
        agent_name: agent_name.clone(),
        peers: peers.clone(),
        advisor: advisor.clone(),
        council: cfg
            .providers
            .iter()
            .filter(|p| p.enabled)
            .map(|p| p.name.clone())
            .collect(),
        lsp_servers: lsp_servers.clone(),
        providers: cfg
            .providers
            .iter()
            .map(|p| ProviderEntry {
                name: p.name.clone(),
                enabled: p.enabled,
                billable: p.billable,
            })
            .collect(),
        turn_marks: args.tui,
    };
    if args.tui {
        let confirm = args.confirm;
        let repo = args.path.display().to_string();
        chat_tui::run(lang, &repo, &name, |input, out| {
            // Incoming relay messages appear in the log without waiting for /agent inbox.
            let log = out.sender();
            chat_agents::spawn_listener(
                settings.repo.clone(),
                settings.agent_name.clone(),
                chat_agents::LISTEN_INTERVAL,
                move |text| {
                    let _ = log.send(format!("\n{text}\n"));
                    Ok(())
                },
                |_| {},
            );
            let open = |next: &str| open_provider(&cfg, next, confirm, &getenv);
            let record_vault = vault.clone();
            let record =
                move |decision: &Decision| record_decision(decision, record_vault.as_deref());
            let pending = chat_pending::MemoryPending {
                vault: vault.clone(),
                project: project.clone(),
                interactive,
                lang,
            };
            // The screen cannot show this error once the session has ended, so it goes to the trace.
            if let Err(err) = converse(provider, &open, &record, &pending, settings, input, out) {
                trace::event("chat.session.error", json!({ "error": err.to_string() }));
            }
        })?;
        return Ok(());
    }
    println!("{}", chat_text::banner(lang, &name));
    // Messages to this session arrive while the person types; show them without waiting for /agent inbox.
    chat_agents::spawn_listener(
        settings.repo.clone(),
        settings.agent_name.clone(),
        chat_agents::LISTEN_INTERVAL,
        |text| {
            eprintln!("\n{text}");
            Ok(())
        },
        |_| {},
    );
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    converse(
        provider,
        &open,
        &record,
        &chat_pending::MemoryPending {
            vault,
            project,
            interactive,
            lang,
        },
        settings,
        io::BufReader::new(stdin),
        &mut stdout,
    )
}

#[cfg(test)]
#[path = "chat_test.rs"]
mod chat_test;

/// `--learn`: the provider writes a short summary of the session, and it is saved as a decision
/// through the same recorder `/decision` uses. A failure is reported and does not stop the exit.
fn learn_from_session(
    out: &mut impl Write,
    provider: &dyn Provider,
    transcript: &Transcript,
    settings: &ChatSettings,
    record: &DecisionRecorder<'_>,
) -> io::Result<()> {
    let request = Request {
        prompt: String::new(),
        max_output_tokens: settings.max_tokens,
        timeout: settings.timeout,
        dir: String::new(),
    };
    let mut messages = vec![Message::system(
        "Tulis satu ringkasan pendek, paling banyak tiga kalimat, tentang keputusan atau \
         pelajaran dari percakapan ini. Jawab dalam bahasa percakapan."
            .to_owned(),
    )];
    messages.extend(transcript.history());
    messages.push(Message::user("Ringkas percakapan di atas.".to_owned()));
    let summary = match delegate::run_messages(provider, &messages, &request) {
        Ok(response) if !response.text.trim().is_empty() => response.text,
        Ok(_) => return Ok(()),
        Err(err) => {
            return writeln!(out, "{}", chat_text::error(settings.lang, &err.to_string()));
        }
    };
    let decision = Decision {
        title: "Ringkasan sesi chat".to_owned(),
        chosen: summary.trim().to_owned(),
        why: "dibuat otomatis oleh plaesy chat --learn".to_owned(),
    };
    match record(&decision) {
        Ok(text) => writeln!(out, "{}", text.trim()),
        Err(err) => writeln!(out, "{}", chat_text::error(settings.lang, &err)),
    }
}

/// Splits `provider@model` into the provider name and the model id. A name without a non-empty
/// model part is returned whole.
#[must_use]
pub fn split_model(name: &str) -> (&str, Option<&str>) {
    match name.split_once('@') {
        Some((base, model)) if !model.is_empty() => (base, Some(model)),
        _ => (name, None),
    }
}

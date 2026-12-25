//! `plaesy import`: lists and imports past chats from other agent CLIs into Plaesy's saved chats.
//!
//! The sources are only read. From each transcript only the user's and the model's text turns are kept:
//! tool calls, reasoning, sidechains, and injected system text are dropped. Token-like strings are redacted
//! before a chat is written. Redaction is best effort; it cannot find every secret.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::chat_history;
use super::CliResult;

#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub action: Action,
}

#[derive(Debug, clap::Subcommand)]
pub enum Action {
    /// List past Claude Code and Codex chats found on this computer
    List {
        /// Only this source: `claude` or `codex`
        #[arg(long)]
        from: Option<String>,
    },
    /// Show the Hermes memory entries that would be imported (default), or write them as notes.
    Memory {
        /// Write the entries as notes in `inbox`. Without this flag nothing is written.
        #[arg(long)]
        write: bool,
    },
    /// Import one past chat into this folder's saved chats. The source files are not changed.
    Import {
        /// `claude` or `codex`
        source: String,
        /// Session id from `plaesy history list`
        id: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Claude,
    Codex,
}

impl Source {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

/// One past chat that can be imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub source: Source,
    pub id: String,
    pub path: PathBuf,
    pub project: Option<String>,
    pub modified: SystemTime,
    /// The first user message, cut to one line.
    pub preview: String,
}

/// The text turns of one transcript and the folder it was run in.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Conversion {
    pub turns: Vec<(String, String)>,
    pub project: Option<String>,
}

/// Where the agent CLIs keep their transcripts: Claude Code under `~/.claude/projects`, Codex under
/// `~/.codex/sessions`.
#[must_use]
pub fn roots() -> Option<(PathBuf, PathBuf)> {
    let home = dirs::home_dir()?;
    Some((
        home.join(".claude").join("projects"),
        home.join(".codex").join("sessions"),
    ))
}

/// Keeps the text turns of Claude Code JSONL lines.
#[must_use]
pub fn convert_claude(lines: &[String]) -> Conversion {
    let mut out = Conversion::default();
    for line in lines {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if out.project.is_none() {
            out.project = value.get("cwd").and_then(|v| v.as_str()).map(str::to_owned);
        }
        let role = match value.get("type").and_then(|v| v.as_str()) {
            Some("user") => "user",
            Some("assistant") => "assistant",
            _ => continue,
        };
        let flag = |key: &str| {
            value
                .get(key)
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        };
        if flag("isSidechain") || flag("isMeta") {
            continue;
        }
        let text = match value.pointer("/message/content") {
            Some(serde_json::Value::String(text)) => text.clone(),
            Some(serde_json::Value::Array(blocks)) => blocks
                .iter()
                .filter(|block| block.get("type").and_then(|t| t.as_str()) == Some("text"))
                .filter_map(|block| block.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };
        push_turn(&mut out.turns, role, &text);
    }
    out
}

/// Keeps the user and assistant text of Codex rollout JSONL lines.
#[must_use]
pub fn convert_codex(lines: &[String]) -> Conversion {
    let mut out = Conversion::default();
    for line in lines {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if value.get("type").and_then(|v| v.as_str()) == Some("session_meta")
            && out.project.is_none()
        {
            out.project = value
                .pointer("/payload/cwd")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            continue;
        }
        if value.get("type").and_then(|v| v.as_str()) != Some("response_item")
            || value.pointer("/payload/type").and_then(|v| v.as_str()) != Some("message")
        {
            continue;
        }
        let role = match value.pointer("/payload/role").and_then(|v| v.as_str()) {
            Some("user") => "user",
            Some("assistant") => "assistant",
            _ => continue,
        };
        let text = value
            .pointer("/payload/content")
            .and_then(serde_json::Value::as_array)
            .map(|parts| {
                parts
                    .iter()
                    .filter(|part| {
                        matches!(
                            part.get("type").and_then(|t| t.as_str()),
                            Some("input_text" | "output_text")
                        )
                    })
                    .filter_map(|part| part.get("text").and_then(|t| t.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        push_turn(&mut out.turns, role, &text);
    }
    out
}

/// Injected wrappers that the agent sends as user text but that the person never typed.
const SYSTEM_PREFIXES: [&str; 6] = [
    "<environment_context>",
    "<user_instructions>",
    "# AGENTS.md",
    "<local-command-",
    "<command-",
    "<system-reminder>",
];

fn push_turn(turns: &mut Vec<(String, String)>, role: &str, text: &str) {
    let text = text.trim();
    if text.is_empty()
        || SYSTEM_PREFIXES
            .iter()
            .any(|prefix| text.starts_with(prefix))
    {
        return;
    }
    turns.push((role.to_owned(), redact(text)));
}

/// Masks token-like words and `key=value` secrets. Works line by line, so a secret that is split across
/// lines is not masked.
#[must_use]
pub fn redact(text: &str) -> String {
    text.lines()
        .map(|line| {
            line.split(' ')
                .map(redact_token)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn redact_token(token: &str) -> String {
    const PREFIXES: [&str; 7] = ["sk-", "ghp_", "gho_", "github_pat_", "xox", "AKIA", "AIza"];
    let core = token.trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    if core.len() >= 16 && PREFIXES.iter().any(|prefix| core.starts_with(prefix)) {
        return token.replacen(core, "[REDACTED]", 1);
    }
    if let Some((key, value)) = token.split_once('=') {
        let lower = key.to_ascii_lowercase();
        let secret_key = ["key", "token", "secret", "password"]
            .iter()
            .any(|word| lower.contains(word));
        if secret_key && value.len() >= 8 {
            return format!("{key}=[REDACTED]");
        }
    }
    token.to_owned()
}

/// Lists the importable chats of both sources, newest first. Chats with no user text are left out. Only
/// the first lines of each file are read, so listing stays fast with many sessions.
#[must_use]
pub fn scan(claude_root: &Path, codex_root: &Path) -> Vec<Found> {
    let mut found = Vec::new();
    // Claude Code: `<root>/<project>/<session>.jsonl`. Subagent folders are not listed.
    if let Ok(projects) = fs::read_dir(claude_root) {
        for project in projects.flatten() {
            let Ok(files) = fs::read_dir(project.path()) else {
                continue;
            };
            for file in files.flatten() {
                let path = file.path();
                if path.extension().is_some_and(|ext| ext == "jsonl") {
                    found.extend(summary(Source::Claude, path));
                }
            }
        }
    }
    // Codex: `<root>/YYYY/MM/DD/rollout-*.jsonl`.
    collect_codex(codex_root, &mut found);
    found.sort_by_key(|f| std::cmp::Reverse(f.modified));
    found
}

fn collect_codex(dir: &Path, found: &mut Vec<Found>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_codex(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "jsonl")
            && path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("rollout-"))
        {
            found.extend(summary(Source::Codex, path));
        }
    }
}

/// The listing entry for one file, or `None` when it has no user text.
fn summary(source: Source, path: PathBuf) -> Option<Found> {
    let file = fs::File::open(&path).ok()?;
    let modified = fs::metadata(&path)
        .and_then(|m| m.modified())
        .unwrap_or(UNIX_EPOCH);
    let id: String = path
        .file_stem()?
        .to_string_lossy()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let mut project = None;
    let mut preview = None;
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        let one = match source {
            Source::Claude => convert_claude(std::slice::from_ref(&line)),
            Source::Codex => convert_codex(std::slice::from_ref(&line)),
        };
        if project.is_none() {
            project = one.project.clone();
        }
        if let Some((_, text)) = one.turns.iter().find(|(role, _)| role == "user") {
            preview = Some(
                text.lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(80)
                    .collect::<String>(),
            );
            break;
        }
    }
    let preview = preview?;
    // Background tasks that an agent runs for itself (titles, suggestions) are not the person's chats.
    if project
        .as_deref()
        .is_some_and(|dir| dir.contains("background-tasks"))
    {
        return None;
    }
    Some(Found {
        source,
        id,
        path,
        project,
        modified,
        preview,
    })
}

/// Imports one chat into `chats_dir` as `import-<source>-<id>.jsonl`. A chat imported before is replaced.
///
/// # Errors
///
/// The chat is not found, has no text turns, or cannot be written.
pub fn import(
    source: Source,
    id: &str,
    claude_root: &Path,
    codex_root: &Path,
    chats_dir: &Path,
) -> Result<PathBuf, String> {
    let item = scan(claude_root, codex_root)
        .into_iter()
        .find(|item| item.source == source && item.id == id)
        .ok_or_else(|| format!("sesi {} {id} tidak ditemukan", source.label()))?;
    let file = fs::File::open(&item.path).map_err(|e| e.to_string())?;
    let lines: Vec<String> = BufReader::new(file).lines().map_while(Result::ok).collect();
    let converted = match source {
        Source::Claude => convert_claude(&lines),
        Source::Codex => convert_codex(&lines),
    };
    if converted.turns.is_empty() {
        return Err("tidak ada percakapan teks yang bisa diimpor".to_owned());
    }
    let name = format!("import-{}-{}.jsonl", source.label(), item.id);
    chat_history::save(chats_dir, &name, &converted.turns).map_err(|e| e.to_string())
}

/// Runs an `import` action. Lists to stdout, or imports into the current folder's saved chats.
///
/// # Errors
///
/// The home folder is unknown, a source name is wrong, or the import fails.
pub fn run(args: &Args) -> CliResult {
    let (claude, codex) = roots().ok_or("folder home tidak ditemukan")?;
    match &args.action {
        Action::List { from } => {
            let filter = match from {
                Some(text) => Some(
                    Source::parse(text).ok_or_else(|| format!("sumber tidak dikenal: {text}"))?,
                ),
                None => None,
            };
            let mut shown = 0;
            for item in scan(&claude, &codex)
                .iter()
                .filter(|item| filter.is_none_or(|s| s == item.source))
            {
                println!(
                    "{}\t{}\t{}\t{}",
                    item.source.label(),
                    item.id,
                    item.project.as_deref().unwrap_or("-"),
                    item.preview
                );
                shown += 1;
            }
            if shown == 0 {
                println!("tidak ada sesi yang bisa diimpor");
            }
        }
        Action::Memory { write } => super::import_memory::run(*write)?,
        Action::Import { source, id } => {
            let source =
                Source::parse(source).ok_or_else(|| format!("sumber tidak dikenal: {source}"))?;
            let chats = chat_history::dir(&std::env::current_dir()?);
            let path = import(source, id, &claude, &codex, &chats)?;
            println!("diimpor: {}", path.display());
            if let Some(name) = path.file_name() {
                println!(
                    "lanjutkan di plaesy chat dengan: /resume {}",
                    name.to_string_lossy()
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "import_sessions_test.rs"]
mod import_sessions_test;

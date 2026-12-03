//! Bearer-token authentication for the agent protocol. A token belongs to one client, and that
//! client's label is its identity (see `agent_http::Caller`).
//!
//! Two optional sources feed the same check:
//!
//! - `PLAESY_AGENT_TOKEN`: one client, whose label is `default`.
//! - the file named by `PLAESY_AGENT_TOKENS_FILE`: one labelled token per client, in the format of
//!   the MCP token file (`memory::mcp::tokens`). This file is separate from `PLAESY_MCP_TOKENS_FILE`,
//!   so revoking a memory client does not disconnect a worker.
//!
//! When either source is set, every request needs a token. The file is checked every two seconds.
//! A file that is missing at start, invalid, or has a reserved or duplicate label stops the server
//! from starting. Later, a file that disappears denies its tokens while the environment token keeps
//! working; a file that stops parsing keeps the last valid set. The reasons logged never contain a
//! token.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use plaesy_adapter_memory::memory::mcp::tokens::{
    self, TokenEntry, TokenSet, Verdict, DEFAULT_LABEL,
};

use super::agent_http::ENV_TOKEN_LABEL;

/// Environment variable with the path of the agent token file.
pub const TOKENS_FILE_ENV: &str = "PLAESY_AGENT_TOKENS_FILE";
/// How often the token file is checked for changes.
const RELOAD_INTERVAL: Duration = Duration::from_secs(2);
/// Longest label the relay accepts as an agent identity.
const MAX_LABEL_LEN: usize = 128;

/// Authentication state shared by every connection.
pub struct AgentAuth {
    env_token: Option<String>,
    path: Option<PathBuf>,
    state: Mutex<State>,
}

struct State {
    set: TokenSet,
    stamp: Option<(SystemTime, u64)>,
    last_check: Instant,
}

impl AgentAuth {
    /// Authentication from `PLAESY_AGENT_TOKEN` alone, with no token file.
    pub fn env_only(env_token: String) -> Self {
        Self {
            env_token: Some(env_token.clone()),
            path: None,
            state: Mutex::new(State {
                set: TokenSet::new(Some(env_token), Vec::new()),
                stamp: None,
                last_check: Instant::now(),
            }),
        }
    }

    /// Builds the authentication for `env_token` and the token file at `path`. Returns `Ok(None)`
    /// when neither is set, which is open mode. Returns an error, and the server must not start,
    /// when the file is missing, unreadable, or invalid.
    pub fn open(
        env_token: Option<String>,
        path: Option<PathBuf>,
        watch_dir: &Path,
    ) -> Result<Option<Self>, String> {
        if let Some(path) = &path {
            tokens::ensure_outside(path, watch_dir)
                .map_err(|_| format!("agent token file {} is inside the vault", path.display()))?;
        }
        if env_token.is_none() && path.is_none() {
            return Ok(None);
        }
        let entries = match &path {
            Some(path) => match tokens::load(path) {
                Ok(Some(file)) => checked_entries(file.tokens)?,
                Ok(None) => {
                    return Err(format!(
                        "agent token file {} does not exist",
                        path.display()
                    ))
                }
                Err(_) => return Err(format!("agent token file {} is not valid", path.display())),
            },
            None => Vec::new(),
        };
        let stamp = path.as_deref().and_then(stamp_of);
        Ok(Some(Self {
            env_token: env_token.clone(),
            path,
            state: Mutex::new(State {
                set: TokenSet::new(env_token, entries),
                stamp,
                last_check: Instant::now(),
            }),
        }))
    }

    /// The label that `presented` authenticates, or `None` when it matches no active token.
    pub fn authorize(&self, presented: &str) -> Option<String> {
        self.authorize_at(presented, tokens::now_unix(), Instant::now())
    }

    fn authorize_at(&self, presented: &str, now_unix: u64, now: Instant) -> Option<String> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.refresh(&mut state, now);
        match state.set.authorize(presented, now_unix) {
            Verdict::Allowed(label) => Some(label),
            Verdict::Denied | Verdict::Open => None,
        }
    }

    /// Re-reads the token file when it has changed, at most once per interval.
    fn refresh(&self, state: &mut State, now: Instant) {
        let Some(path) = &self.path else {
            return;
        };
        if now.duration_since(state.last_check) < RELOAD_INTERVAL {
            return;
        }
        state.last_check = now;
        let stamp = stamp_of(path);
        if stamp == state.stamp {
            return;
        }
        state.stamp = stamp;
        let entries = match tokens::load(path) {
            Ok(Some(file)) => match checked_entries(file.tokens) {
                Ok(entries) => entries,
                Err(reason) => {
                    eprintln!("agent: {reason}; keeping the last valid tokens");
                    return;
                }
            },
            // Removed while running: its tokens stop working, the environment token does not.
            Ok(None) => Vec::new(),
            Err(_) => {
                eprintln!(
                    "agent: agent token file {} is not valid; keeping the last valid tokens",
                    path.display()
                );
                return;
            }
        };
        state.set = TokenSet::new(self.env_token.clone(), entries);
    }
}

/// Checks the labels of a token file. A label must be a valid MCP label, must be usable as an agent
/// identity, must not be the reserved environment label, and must be unique.
fn checked_entries(entries: Vec<TokenEntry>) -> Result<Vec<TokenEntry>, String> {
    let mut seen = HashSet::new();
    for entry in &entries {
        let label = entry.label.as_str();
        // The reserved label is named first, because the MCP label check also refuses it.
        if label == DEFAULT_LABEL || label == ENV_TOKEN_LABEL {
            return Err("agent token file may not use the label `default`".to_owned());
        }
        if tokens::validate_label(label).is_err() {
            return Err("agent token file has an invalid label".to_owned());
        }
        let usable = label.len() <= MAX_LABEL_LEN
            && label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if !usable {
            return Err(format!(
                "agent token file label {label} is not a valid agent id"
            ));
        }
        if !seen.insert(label) {
            return Err(format!("agent token file repeats the label {label}"));
        }
    }
    Ok(entries)
}

/// Modification time and length, which change whenever the file is rewritten.
fn stamp_of(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

#[cfg(test)]
#[path = "agent_auth_test.rs"]
mod agent_auth_test;

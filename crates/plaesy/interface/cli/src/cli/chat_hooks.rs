//! Hooks for `plaesy chat`: a command that runs at a chat event. Event data reaches the command
//! as separate arguments; no shell is involved. Hooks from the repository run only after their
//! fingerprint is listed in `~/.plaesy/approved-hooks.json`, so a cloned repository cannot run
//! anything until its owner approves the exact hook. Hooks in the user's own settings are trusted.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// Events a hook may name. Only pre-action events may block an action.
pub const EVENTS: &[&str] = &[
    "session.start",
    "session.end",
    "session.finalize",
    "session.reset",
    "message.before_send",
    "message.after_reply",
    "pre_tool_call",
    "post_tool_call",
    "transform_tool_result",
    "pre_llm_call",
    "post_llm_call",
    "transform_llm_output",
    "decision.saved",
    "task.changed",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Repo,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnFailure {
    Warn,
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookSpec {
    pub event: String,
    pub command: String,
    pub args: Vec<String>,
    pub timeout: Duration,
    pub on_failure: OnFailure,
    pub scope: Scope,
}

#[derive(Debug, Deserialize)]
struct RawHook {
    event: String,
    command: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default = "default_timeout")]
    timeout: String,
    #[serde(default)]
    on_failure: Option<String>,
}

fn default_timeout() -> String {
    "10s".to_owned()
}

/// Reads a settings file. A missing or unreadable file is `null`, which has no hooks.
pub fn read_settings(path: &Path) -> serde_json::Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or(serde_json::Value::Null)
}

/// Hooks from a settings value (`"hooks": [...]`). Each one is checked: a known event, a valid
/// timeout, a known `on_failure`, and `block` only on `message.before_send`.
pub fn parse_hooks(value: &serde_json::Value, scope: Scope) -> Result<Vec<HookSpec>, String> {
    let Some(list) = value.get("hooks") else {
        return Ok(Vec::new());
    };
    let raws: Vec<RawHook> =
        serde_json::from_value(list.clone()).map_err(|err| format!("hooks: {err}"))?;
    raws.into_iter()
        .map(|raw| {
            if !EVENTS.contains(&raw.event.as_str()) {
                return Err(format!("unknown hook event {:?}", raw.event));
            }
            let timeout = crate::reach::duration::parse(&raw.timeout)
                .ok_or_else(|| format!("invalid hook timeout {:?}", raw.timeout))?;
            let on_failure = match raw.on_failure.as_deref() {
                None | Some("warn") => OnFailure::Warn,
                Some("block") => OnFailure::Block,
                Some(other) => return Err(format!("unknown on_failure {other:?}")),
            };
            if on_failure == OnFailure::Block
                && !matches!(
                    raw.event.as_str(),
                    "message.before_send" | "pre_tool_call" | "pre_llm_call"
                )
            {
                return Err(format!(
                    "on_failure \"block\" is only allowed for message.before_send, pre_tool_call or pre_llm_call, not {}",
                    raw.event
                ));
            }
            Ok(HookSpec {
                event: raw.event,
                command: raw.command,
                args: raw.args,
                timeout,
                on_failure,
                scope,
            })
        })
        .collect()
}

/// A stable id for one hook: its event, command, arguments, timeout, and failure mode. Any change
/// to those changes the fingerprint, so an edited repository hook must be approved again.
pub fn fingerprint(spec: &HookSpec) -> String {
    let mut hasher = Sha256::new();
    hasher.update(spec.event.as_bytes());
    hasher.update([0]);
    hasher.update(spec.command.as_bytes());
    for arg in &spec.args {
        hasher.update([0]);
        hasher.update(arg.as_bytes());
    }
    hasher.update(spec.timeout.as_millis().to_le_bytes());
    hasher.update([match spec.on_failure {
        OnFailure::Warn => 1,
        OnFailure::Block => 2,
    }]);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Approved fingerprints, from `~/.plaesy/approved-hooks.json` (a JSON array of strings).
pub fn load_approved(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn is_trusted(spec: &HookSpec, approved: &[String]) -> bool {
    spec.scope == Scope::User || approved.iter().any(|fp| *fp == fingerprint(spec))
}

/// Replaces `{key}` with the event data value. One pass, so a value that itself contains
/// `{other}` is not expanded again. An unknown key stays as written.
pub fn expand_args(template: &[String], data: &BTreeMap<String, String>) -> Vec<String> {
    template
        .iter()
        .map(|arg| {
            let mut out = String::new();
            let mut rest = arg.as_str();
            while let Some(open) = rest.find('{') {
                out.push_str(&rest[..open]);
                let after = &rest[open + 1..];
                match after.find('}') {
                    Some(close) => match data.get(&after[..close]) {
                        Some(value) => {
                            out.push_str(value);
                            rest = &after[close + 1..];
                        }
                        None => {
                            out.push('{');
                            rest = after;
                        }
                    },
                    None => {
                        out.push_str(&rest[open..]);
                        rest = "";
                    }
                }
            }
            out.push_str(rest);
            out
        })
        .collect()
}

/// Runs one hook with no shell. The child is killed when it passes its timeout.
pub fn run(spec: &HookSpec, data: &BTreeMap<String, String>) -> Result<(), String> {
    let mut child = Command::new(&spec.command)
        .args(expand_args(&spec.args, data))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("hook {} ({}): {err}", spec.event, spec.command))?;
    let started = Instant::now();
    loop {
        match child.try_wait().map_err(|err| err.to_string())? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => {
                return Err(format!("hook {} exited with {status}", spec.event));
            }
            None if started.elapsed() >= spec.timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "hook {} timed out after {:?}",
                    spec.event, spec.timeout
                ));
            }
            None => thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// What the hooks of one event produced. `blocked` is set only by a failing `block` hook.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub warnings: Vec<String>,
    pub blocked: Option<String>,
}

/// Runs every hook of `event` that is trusted, in configuration order. An untrusted repository
/// hook is reported with its fingerprint so the owner can approve it.
pub fn transform_text(
    hooks: &[HookSpec],
    approved: &[String],
    event: &str,
    data: &BTreeMap<String, String>,
    original: &str,
) -> (String, Vec<String>) {
    match transform_text_with_block(hooks, approved, event, data, original) {
        Ok(result) => (result.text, result.warnings),
        Err((text, warnings)) => (text, warnings),
    }
}

/// Result of a successful text-transform hook run.
pub struct TextTransform {
    pub text: String,
    pub warnings: Vec<String>,
    pub changed: bool,
}

/// Runs text-transform hooks and returns block failure separately for safety-sensitive callers.
pub fn transform_text_with_block(
    hooks: &[HookSpec],
    approved: &[String],
    event: &str,
    data: &BTreeMap<String, String>,
    original: &str,
) -> Result<TextTransform, (String, Vec<String>)> {
    let mut warnings = Vec::new();
    let mut changed = false;
    let mut text = original.to_owned();
    for spec in hooks.iter().filter(|spec| spec.event == event) {
        if !is_trusted(spec, approved) {
            warnings.push(format!(
                "hook {event} from the repository is not approved; add {} to approved-hooks.json to run it",
                fingerprint(spec)
            ));
            continue;
        }
        match run_capture(spec, data) {
            Ok(Some(replacement)) if !replacement.is_empty() => {
                text = replacement;
                changed = true;
            }
            Ok(_) => {}
            Err(err) => match spec.on_failure {
                OnFailure::Warn => warnings.push(err),
                OnFailure::Block => return Err((err, warnings)),
            },
        }
    }
    Ok(TextTransform {
        text,
        warnings,
        changed,
    })
}

/// Stops the hook process and its descendants where the platform supports process groups.
fn kill_hook_process_tree(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        let process_group = child.id() as libc::pid_t;
        // SAFETY: a negative PID targets the process group created for this hook.
        unsafe {
            libc::kill(-process_group, libc::SIGKILL);
        }
    }
    let _ = child.kill();
}

/// Runs a text-transform hook and captures its stdout as a candidate replacement.
fn run_capture(spec: &HookSpec, data: &BTreeMap<String, String>) -> Result<Option<String>, String> {
    let mut command = Command::new(&spec.command);
    command
        .args(expand_args(&spec.args, data))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("hook {} ({}): {error}", spec.event, spec.command))?;
    // Write the event payload off-thread: a child that does not read stdin must not
    // bypass the hook timeout by blocking the chat thread on a full pipe.
    let (stdin_tx, stdin_rx) = std::sync::mpsc::channel();
    if let Some(mut stdin) = child.stdin.take() {
        let payload = serde_json::to_vec(data).unwrap_or_default();
        thread::spawn(move || {
            let _ = stdin.write_all(&payload);
            let _ = stdin.flush();
            let _ = stdin_tx.send(());
        });
    } else {
        let _ = stdin_tx.send(());
    }
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| format!("hook {} has no stdout", spec.event))?;
    let output_reader = thread::spawn(move || {
        let mut output = Vec::new();
        let mut chunk = [0_u8; 8192];
        loop {
            match stdout.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    let remaining = 1_000_001_usize.saturating_sub(output.len());
                    output.extend_from_slice(&chunk[..count.min(remaining)]);
                    if output.len() > 1_000_000 {
                        break;
                    }
                }
            }
        }
        output
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return Err(format!("hook {} exited with {}", spec.event, status));
                }
                let remaining = spec.timeout.saturating_sub(started.elapsed());
                if stdin_rx.recv_timeout(remaining).is_err() {
                    return Err(format!(
                        "hook {} timed out after {:?}",
                        spec.event, spec.timeout
                    ));
                }
                let (output_tx, output_rx) = std::sync::mpsc::channel();
                thread::spawn(move || {
                    let _ = output_tx.send(output_reader.join());
                });
                let remaining = spec.timeout.saturating_sub(started.elapsed());
                let output = match output_rx.recv_timeout(remaining) {
                    Ok(Ok(output)) => output,
                    Ok(Err(_)) => return Err(format!("hook {} output reader failed", spec.event)),
                    Err(_) => {
                        kill_hook_process_tree(&mut child);
                        let _ = child.wait();
                        return Err(format!(
                            "hook {} timed out after {:?}",
                            spec.event, spec.timeout
                        ));
                    }
                };
                if output.len() > 1_000_000 {
                    return Err(format!("hook {} output exceeds 1MB", spec.event));
                }
                return Ok(Some(String::from_utf8_lossy(&output).trim_end().to_owned()));
            }
            Err(error) => return Err(format!("hook {} wait failed: {error}", spec.event)),
            Ok(None) if started.elapsed() >= spec.timeout => {
                kill_hook_process_tree(&mut child);
                let _ = child.wait();
                // The writer thread may remain blocked if a descendant inherited stdin.
                drop(stdin_rx);
                return Err(format!(
                    "hook {} timed out after {:?}",
                    spec.event, spec.timeout
                ));
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
        }
    }
}

pub fn fire(
    hooks: &[HookSpec],
    approved: &[String],
    event: &str,
    data: &BTreeMap<String, String>,
) -> Outcome {
    let mut outcome = Outcome::default();
    for spec in hooks.iter().filter(|spec| spec.event == event) {
        if !is_trusted(spec, approved) {
            outcome.warnings.push(format!(
                "hook {event} from the repository is not approved; add {} to approved-hooks.json to run it",
                fingerprint(spec)
            ));
            continue;
        }
        if let Err(err) = run(spec, data) {
            match spec.on_failure {
                OnFailure::Warn => outcome.warnings.push(err),
                OnFailure::Block => {
                    outcome.blocked = Some(err);
                    return outcome;
                }
            }
        }
    }
    outcome
}

#[cfg(test)]
#[path = "chat_hooks_test.rs"]
mod chat_hooks_test;

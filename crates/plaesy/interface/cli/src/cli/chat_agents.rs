//! Agent-to-agent messages for `plaesy chat`, carried by the local relay (`plaesy relay`).
//!
//! A message body is a small JSON envelope: `{"depth": n, "text": "..."}`. Depth counts hops, so a
//! chain of replies cannot grow without limit: a reply is refused past [`MAX_DEPTH`]. Text is capped
//! at [`MAX_TEXT`] bytes. Sends use a deterministic id, so a retry is idempotent in the relay.
//!
//! Incoming messages are shown, never acted on. Acting on another agent's text is a decision for
//! the person, not for the chat.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use notify::Watcher;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use super::gateway::{terminal_safe, terminal_visible};

pub const MAX_DEPTH: u32 = 3;
pub const MAX_TEXT: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub depth: u32,
    pub text: String,
}

/// A body in the envelope form, or plain text (depth 0) when it is not JSON.
pub fn decode(body: &str) -> Envelope {
    #[derive(Deserialize)]
    struct Raw {
        depth: u32,
        text: String,
    }
    match serde_json::from_str::<Raw>(body) {
        Ok(raw) => Envelope {
            depth: raw.depth,
            text: raw.text,
        },
        Err(_) => Envelope {
            depth: 0,
            text: body.to_owned(),
        },
    }
}

pub fn encode(depth: u32, text: &str) -> String {
    json!({"depth": depth, "text": text}).to_string()
}

/// Refuses text over the size cap and hops past the depth cap, before anything is sent.
pub fn check_outgoing(text: &str, depth: u32) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("message text is empty".to_owned());
    }
    if text.len() > MAX_TEXT {
        return Err(format!("message is over {MAX_TEXT} bytes"));
    }
    if depth > MAX_DEPTH {
        return Err(format!("reply depth {depth} is over the limit {MAX_DEPTH}"));
    }
    Ok(())
}

/// A stable id for one message, so repeating a send with the same id is idempotent.
pub fn new_id(from: &str, to: &str, text: &str, nanos: u128) -> String {
    let mut hasher = Sha256::new();
    hasher.update(from.as_bytes());
    hasher.update([0]);
    hasher.update(to.as_bytes());
    hasher.update([0]);
    hasher.update(text.as_bytes());
    hasher.update(nanos.to_le_bytes());
    let hex: String = hasher
        .finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("a2a-{hex}")
}

pub fn nanos_now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos())
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Incoming {
    pub id: String,
    pub sender: String,
    pub body: String,
}

pub fn parse_inbox(raw: &str) -> Result<Vec<Incoming>, String> {
    serde_json::from_str(raw).map_err(|err| format!("relay inbox: {err}"))
}

/// Sends a message as a protocol task: opens the task in `submitted` state and queues the message
/// in the same relay database, so the task can be read or cancelled over the agent server.
pub fn send_task(repo: &Path, from: &str, to: &str, id: &str, body: &str) -> Result<(), String> {
    let db = repo.join(".plaesy").join("relay.sqlite");
    let mut store =
        plaesy_adapter_relay::relay::MessageStore::open(&db).map_err(|err| err.to_string())?;
    store
        .send_task(id, from, to, body)
        .map_err(|err| err.to_string())?;
    Ok(())
}

/// Runs `plaesy relay <args>` in the repository, so the relay database is the repository's.
pub fn run_relay(repo: &Path, args: &[String]) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let output = Command::new(exe)
        .arg("relay")
        .args(args)
        .current_dir(repo)
        .output()
        .map_err(|err| err.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

pub fn send_args(from: &str, to: &str, id: &str, body: &str) -> Vec<String> {
    vec![
        "send".to_owned(),
        "--id".to_owned(),
        id.to_owned(),
        "--from".to_owned(),
        from.to_owned(),
        "--to".to_owned(),
        to.to_owned(),
        body.to_owned(),
    ]
}

pub fn inbox_args(agent: &str) -> Vec<String> {
    vec!["inbox".to_owned(), "--agent".to_owned(), agent.to_owned()]
}

pub fn ack_args(id: &str, agent: &str) -> Vec<String> {
    vec![
        "ack".to_owned(),
        "--id".to_owned(),
        id.to_owned(),
        "--agent".to_owned(),
        agent.to_owned(),
    ]
}

/// Shown to the person: sender, depth, and text, with the id needed to reply or acknowledge.
/// Identity fields use [`terminal_visible`] so control characters remain distinguishable; message
/// text uses [`terminal_safe`] so control characters cannot reach the terminal.
pub fn render_incoming(items: &[Incoming]) -> String {
    if items.is_empty() {
        return "no messages".to_owned();
    }
    items
        .iter()
        .map(|item| {
            let envelope = decode(&item.body);
            format!(
                "{} from {} (depth {}): {}",
                terminal_visible(&item.id),
                terminal_visible(&item.sender),
                envelope.depth,
                terminal_safe(&envelope.text)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Fallback check interval for the listener, used when file watching is unavailable.
pub const LISTEN_INTERVAL: Duration = Duration::from_secs(5);

/// Starts a background listener for `agent`. It polls the relay and passes each new message to
/// `show`, once. Messages are shown, never acted on. The thread ends with the process. A failed relay
/// read goes to `report` and the listener keeps polling; a caller that does not want those reports
/// passes a no-op.
///
/// The returned handle yields an error when `show` fails (for example, stdout is closed), and the
/// thread ends there. The caller decides what that means.
pub fn spawn_listener<F, E>(
    repo: PathBuf,
    agent: String,
    interval: Duration,
    mut show: F,
    mut report: E,
) -> thread::JoinHandle<io::Result<()>>
where
    F: FnMut(&str) -> io::Result<()> + Send + 'static,
    E: FnMut(&str) + Send + 'static,
{
    thread::spawn(move || -> io::Result<()> {
        let (wake_tx, wake_rx) = mpsc::channel::<()>();
        // Wake on any write to the repository's `.plaesy` folder, where the relay database lives.
        // If the watcher cannot start (for example the folder does not exist yet), the loop falls
        // back to checking every `interval`.
        let watch_dir = repo.join(".plaesy");
        let _watcher = notify::recommended_watcher(move |_event: notify::Result<notify::Event>| {
            let _ = wake_tx.send(());
        })
        .and_then(|mut watcher| {
            watcher.watch(&watch_dir, notify::RecursiveMode::NonRecursive)?;
            Ok(watcher)
        })
        .ok();
        let mut poll = Poll::default();
        poll.poll_once(&repo, &agent, &mut show, &mut report)?;
        loop {
            match wake_rx.recv_timeout(interval) {
                Ok(()) => {
                    // A burst of writes means one check; drain the rest before reading the inbox.
                    while wake_rx.try_recv().is_ok() {}
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                // The watcher is gone; keep checking on the interval instead of spinning.
                Err(mpsc::RecvTimeoutError::Disconnected) => thread::sleep(interval),
            }
            poll.poll_once(&repo, &agent, &mut show, &mut report)?;
        }
    })
}

/// What one listener has already shown. Messages waiting when it starts are shown under their own
/// heading, so the person can tell them apart from messages that arrive while it runs.
#[derive(Debug, Default)]
pub struct Poll {
    seen: HashSet<String>,
    started: bool,
    failing: bool,
}

impl Poll {
    /// Returns the text to show for the messages in `items` that were not shown before, or `None`
    /// when there are none.
    pub fn accept(&mut self, items: Vec<Incoming>) -> Option<String> {
        let fresh: Vec<Incoming> = items
            .into_iter()
            .filter(|item| self.seen.insert(item.id.clone()))
            .collect();
        let heading = if self.started {
            "[pesan baru]"
        } else {
            "[pesan sebelumnya]"
        };
        self.started = true;
        if fresh.is_empty() {
            None
        } else {
            Some(format!("{heading}\n{}", render_incoming(&fresh)))
        }
    }

    /// Handles the outcome of one poll. Messages not shown before go to `show`. A failed read goes
    /// to `report`, so a missing or locked relay is visible instead of silent. The first failure of
    /// a run of failures is reported, and so is the recovery; the polls in between stay quiet.
    pub fn handle<F, E>(
        &mut self,
        fetched: Result<Vec<Incoming>, String>,
        show: &mut F,
        report: &mut E,
    ) -> io::Result<()>
    where
        F: FnMut(&str) -> io::Result<()>,
        E: FnMut(&str),
    {
        match fetched {
            Ok(items) => {
                if self.failing {
                    self.failing = false;
                    report("relay inbox readable again; new messages arrive as before");
                }
                if let Some(text) = self.accept(items) {
                    show(&text)?;
                }
            }
            Err(err) => {
                if !self.failing {
                    self.failing = true;
                    report(&format!(
                        "relay inbox could not be read ({err}); still checking, no messages until it recovers"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Reads the inbox once and hands the outcome to [`Poll::handle`].
    fn poll_once<F, E>(
        &mut self,
        repo: &Path,
        agent: &str,
        show: &mut F,
        report: &mut E,
    ) -> io::Result<()>
    where
        F: FnMut(&str) -> io::Result<()>,
        E: FnMut(&str),
    {
        let fetched = run_relay(repo, &inbox_args(agent)).and_then(|raw| parse_inbox(&raw));
        self.handle(fetched, show, report)
    }
}

#[cfg(test)]
#[path = "chat_agents_test.rs"]
mod chat_agents_test;

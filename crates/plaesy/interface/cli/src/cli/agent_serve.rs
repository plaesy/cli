//! `plaesy agent serve`: the socket layer for the agent protocol routes in `agent_http`.
//!
//! The server binds to loopback only, so nothing is reachable from the network. When
//! `PLAESY_AGENT_TOKEN` is set, every request must send `Authorization: Bearer <token>`. Each
//! connection is served on its own thread, and the relay store is shared behind a mutex.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use std::time::Instant;

use plaesy_adapter_relay::relay::MessageStore;

use super::agent_auth::{self, AgentAuth};
use super::agent_http::{self, MAX_BODY_BYTES};
use super::CliResult;

/// Environment variable with the bearer token. Empty or unset means no token is required.
pub const TOKEN_ENV: &str = "PLAESY_AGENT_TOKEN";
/// Largest request head accepted, in bytes.
const MAX_HEAD_BYTES: usize = 8 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest a single event stream stays open before the server closes it.
const STREAM_LIMIT: Duration = Duration::from_secs(600);
/// Re-check interval for a stream when no file change arrives, in case an event was missed.
const STREAM_FALLBACK: Duration = Duration::from_secs(1);
/// Keep intermediaries from timing out an otherwise healthy idle event stream.
const STREAM_KEEPALIVE: Duration = Duration::from_secs(10);

#[derive(Debug, clap::Args)]
pub struct Args {
    /// Loopback port to listen on.
    #[arg(long, default_value_t = 8765)]
    pub port: u16,
    /// Repository whose relay database is served.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

/// `plaesy agent`: the agent-to-agent command group.
#[derive(Debug, clap::Args)]
pub struct AgentArgs {
    #[command(subcommand)]
    pub command: AgentAction,
}

#[derive(Debug, clap::Subcommand)]
pub enum AgentAction {
    /// Serve the agent protocol routes on loopback.
    Serve(Args),
}

pub fn run_agent(args: &AgentArgs) -> CliResult {
    match &args.command {
        AgentAction::Serve(serve_args) => run(serve_args),
    }
}

pub fn run(args: &Args) -> CliResult {
    let db = args.path.join(".plaesy").join("relay.sqlite");
    let store = MessageStore::open(&db)?;
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, args.port)))?;
    let token = std::env::var(TOKEN_ENV)
        .ok()
        .filter(|value| !value.is_empty());
    let tokens_file = std::env::var(agent_auth::TOKENS_FILE_ENV)
        .ok()
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let watch_dir = args.path.join(".plaesy");
    // A configured token file that is missing or invalid stops the server before it listens.
    let auth = AgentAuth::open(token.clone(), tokens_file, &watch_dir)?.map(Arc::new);
    eprintln!(
        "agent: listening on 127.0.0.1:{} (auth {})",
        args.port,
        if auth.is_some() {
            "required"
        } else {
            "not set"
        }
    );
    serve_with_auth(listener, Arc::new(Mutex::new(store)), auth, watch_dir);
    Ok(())
}

/// Accepts connections forever, one thread each. A single token authenticates the `default` client.
pub fn serve(
    listener: TcpListener,
    store: Arc<Mutex<MessageStore>>,
    token: Option<String>,
    watch_dir: PathBuf,
) {
    serve_with_auth(
        listener,
        store,
        token.map(|token| Arc::new(AgentAuth::env_only(token))),
        watch_dir,
    );
}

/// Accepts connections forever with the given authentication; `None` is open mode.
pub fn serve_with_auth(
    listener: TcpListener,
    store: Arc<Mutex<MessageStore>>,
    auth: Option<Arc<AgentAuth>>,
    watch_dir: PathBuf,
) {
    for stream in listener.incoming().flatten() {
        let store = Arc::clone(&store);
        let auth = auth.clone();
        let watch_dir = watch_dir.clone();
        thread::spawn(move || {
            let _ = handle(stream, &store, auth.as_deref(), &watch_dir);
        });
    }
}

fn handle(
    mut stream: TcpStream,
    store: &Mutex<MessageStore>,
    auth: Option<&AgentAuth>,
    watch_dir: &Path,
) -> io::Result<()> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let (head, rest) = match read_head(&mut stream)? {
        Some(parts) => parts,
        None => return write_reply(&mut stream, 400, r#"{"error":"request head is too large"}"#),
    };
    let request = parse_head(&head);
    let Some(request) = request else {
        return write_reply(&mut stream, 400, r#"{"error":"malformed request line"}"#);
    };
    // With authentication configured, the bearer token names the caller; without it, the server is
    // in open mode and identities are declared by the request, as before.
    let caller = match auth {
        None => agent_http::Caller::Open,
        Some(auth) => {
            let presented = request
                .authorization
                .as_deref()
                .and_then(|value| value.strip_prefix("Bearer "));
            match presented.and_then(|token| auth.authorize(token)) {
                Some(label) => agent_http::Caller::Label(label),
                None => {
                    return write_reply(&mut stream, 401, r#"{"error":"missing or wrong token"}"#)
                }
            }
        }
    };
    if request.method == "GET" {
        if let Some((sender, id)) = parse_events_path(&request.path) {
            if !agent_http::may_act_as(&caller, &sender) {
                return write_reply(
                    &mut stream,
                    404,
                    r#"{"error":"not found","code":"not_found"}"#,
                );
            }
            return stream_task(
                &mut stream,
                store,
                &sender,
                &id,
                watch_dir,
                request.last_event_id,
            );
        }
    }
    if request.content_length > MAX_BODY_BYTES {
        return write_reply(&mut stream, 413, r#"{"error":"request body is too large"}"#);
    }
    let mut body = rest;
    while body.len() < request.content_length {
        let mut chunk = [0_u8; 4096];
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(request.content_length);
    let (status, reply) = match store.lock() {
        Ok(mut guard) => {
            agent_http::route_as(&mut guard, &caller, &request.method, &request.path, &body)
        }
        Err(_) => (500, r#"{"error":"store unavailable"}"#.to_owned()),
    };
    write_reply(&mut stream, status, &reply)
}

/// `/tasks/{from}/{id}/events`.
fn parse_events_path(path: &str) -> Option<(String, String)> {
    let trimmed = path.strip_suffix("/events")?;
    let rest = trimmed.strip_prefix("/tasks/")?;
    let (sender, id) = rest.split_once('/')?;
    (!sender.is_empty() && !id.is_empty() && !id.contains('/'))
        .then(|| (sender.to_owned(), id.to_owned()))
}

/// Server-sent events for one task. Sends the state when it changes and closes at a terminal
/// state, when the task disappears, or after `STREAM_LIMIT`. A file change in `.plaesy` wakes it at
/// once; `STREAM_FALLBACK` covers a watcher that cannot start.
fn stream_task(
    stream: &mut TcpStream,
    store: &Mutex<MessageStore>,
    sender: &str,
    id: &str,
    watch_dir: &Path,
    after_seq: Option<i64>,
) -> io::Result<()> {
    stream.write_all(
        b"HTTP/1.1 200 OK
Content-Type: text/event-stream
Cache-Control: no-cache
Connection: close

",
    )?;
    let (wake_tx, wake_rx) = mpsc::channel::<()>();
    let _watcher = notify::recommended_watcher(move |_event: notify::Result<notify::Event>| {
        let _ = wake_tx.send(());
    })
    .and_then(|mut watcher| {
        notify::Watcher::watch(&mut watcher, watch_dir, notify::RecursiveMode::NonRecursive)?;
        Ok(watcher)
    })
    .ok();
    let started = Instant::now();
    let mut last_write = Instant::now();
    let mut cursor = after_seq;
    let mut send_snapshot = after_seq.is_none();
    loop {
        let (first_seq, events) = match store.lock() {
            Ok(guard) => {
                let first = guard.task_event_first_seq(sender, id);
                let events = guard.task_events_after(sender, id, cursor.unwrap_or(-1));
                (first, events)
            }
            Err(_) => return Ok(()),
        };
        let (Ok(first_seq), Ok(events)) = (first_seq, events) else {
            return Ok(());
        };
        if !send_snapshot
            && cursor.is_some_and(|last| first_seq.is_some_and(|first| last < first - 1))
        {
            write!(
                stream,
                "event: error\ndata: {{\"error\":\"event history gap\"}}\n\n"
            )?;
            stream.flush()?;
            return Ok(());
        }
        if send_snapshot {
            let view = match store.lock() {
                Ok(guard) => guard.task_view(sender, id),
                Err(_) => return Ok(()),
            };
            let Ok(Some(view)) = view else {
                write!(
                    stream,
                    "event: error\ndata: {{\"error\":\"no such task\"}}\n\n"
                )?;
                return stream.flush();
            };
            if let Some(event) = events.last() {
                cursor = Some(event.seq);
            }
            let data = agent_http::task_json(id, sender, &view).to_string();
            if let Some(seq) = cursor {
                writeln!(stream, "id: {seq}")?;
            }
            write!(stream, "event: task\ndata: {data}\n\n")?;
            stream.flush()?;
            last_write = Instant::now();
            send_snapshot = false;
            if view.state.is_terminal() {
                return Ok(());
            }
        } else {
            for event in events {
                cursor = Some(event.seq);
                let data = agent_http::task_json(id, sender, &event.view).to_string();
                write!(stream, "id: {}\nevent: task\ndata: {data}\n\n", event.seq)?;
                stream.flush()?;
                last_write = Instant::now();
                if event.view.state.is_terminal() {
                    return Ok(());
                }
            }
        }
        if started.elapsed() >= STREAM_LIMIT {
            return Ok(());
        }
        // If the watcher could not start, the sender is gone: sleep instead of spinning.
        let timeout = STREAM_KEEPALIVE.saturating_sub(last_write.elapsed());
        if let Err(mpsc::RecvTimeoutError::Disconnected) =
            wake_rx.recv_timeout(timeout.min(STREAM_FALLBACK))
        {
            thread::sleep(timeout.min(STREAM_FALLBACK));
        }
        while wake_rx.try_recv().is_ok() {}
        if last_write.elapsed() >= STREAM_KEEPALIVE {
            write!(stream, ": keepalive\n\n")?;
            stream.flush()?;
            last_write = Instant::now();
        }
    }
}

struct Head {
    method: String,
    path: String,
    content_length: usize,
    authorization: Option<String>,
    last_event_id: Option<i64>,
}

/// Reads up to the blank line that ends the head. Returns the head and any body bytes already read.
fn read_head(stream: &mut TcpStream) -> io::Result<Option<(Vec<u8>, Vec<u8>)>> {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 1024];
    loop {
        if let Some(end) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            let rest = buffer.split_off(end + 4);
            return Ok(Some((buffer, rest)));
        }
        if buffer.len() > MAX_HEAD_BYTES {
            return Ok(None);
        }
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            return Ok(None);
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
}

fn parse_head(head: &[u8]) -> Option<Head> {
    let text = std::str::from_utf8(head).ok()?;
    let mut lines = text.split("\r\n");
    let mut request_line = lines.next()?.split(' ');
    let method = request_line.next()?.to_owned();
    let path = request_line.next()?.to_owned();
    let mut content_length = 0_usize;
    let mut authorization = None;
    let mut last_event_id = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            content_length = value.parse().ok()?;
        } else if name.eq_ignore_ascii_case("authorization") {
            authorization = Some(value.to_owned());
        } else if name.eq_ignore_ascii_case("last-event-id") {
            last_event_id = value.parse().ok();
        }
    }
    Some(Head {
        method,
        path,
        content_length,
        authorization,
        last_event_id,
    })
}

fn write_reply(stream: &mut impl Write, status: u16, body: &str) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        204 => "No Content",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        _ => "Internal Server Error",
    };
    // A `204` carries no body, so its Content-Type is left out.
    if status == 204 {
        write!(
            stream,
            "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )?;
        return stream.flush();
    }
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    stream.flush()
}

#[cfg(test)]
#[path = "agent_serve_test.rs"]
mod agent_serve_test;

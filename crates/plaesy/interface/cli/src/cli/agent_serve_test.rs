use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

use plaesy_adapter_relay::relay::MessageStore;

use super::serve;

fn start(token: Option<&str>) -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let store = Arc::new(Mutex::new(MessageStore::in_memory().expect("store")));
    let token = token.map(str::to_owned);
    let watch_dir = std::path::PathBuf::from("no-such-dir-for-tests");
    thread::spawn(move || serve(listener, store, token, watch_dir));
    addr
}

fn request(addr: std::net::SocketAddr, raw: &str) -> String {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.write_all(raw.as_bytes()).expect("write");
    let mut reply = String::new();
    stream.read_to_string(&mut reply).expect("read");
    reply
}

fn status_of(reply: &str) -> u16 {
    reply
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .expect("status")
}

fn post(path: &str, body: &str, auth: Option<&str>) -> String {
    let auth = auth.map_or(String::new(), |token| {
        format!("Authorization: Bearer {token}\r\n")
    });
    format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\n{auth}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn send_then_read_over_a_real_socket() {
    let addr = start(None);
    let body = r#"{"id":"s-1","from":"alpha","to":"beta","text":"halo"}"#;
    let sent = request(addr, &post("/message:send", body, None));
    assert_eq!(status_of(&sent), 201);
    let read = request(
        addr,
        "GET /tasks/alpha/s-1 HTTP/1.1\r\nHost: localhost\r\n\r\n",
    );
    assert_eq!(status_of(&read), 200);
    assert!(read.contains(r#""state":"submitted""#));
}

#[test]
fn a_token_is_required_when_configured() {
    let addr = start(Some("secret-token"));
    let body = r#"{"id":"s-2","from":"alpha","to":"beta","text":"halo"}"#;
    assert_eq!(
        status_of(&request(addr, &post("/message:send", body, None))),
        401
    );
    assert_eq!(
        status_of(&request(addr, &post("/message:send", body, Some("wrong")))),
        401
    );
    // The environment token authenticates the `default` client, which may send only as `default`.
    let as_default = r#"{"id":"s-3","from":"default","to":"beta","text":"halo"}"#;
    assert_eq!(
        status_of(&request(
            addr,
            &post("/message:send", as_default, Some("secret-token"))
        )),
        201
    );
    assert_eq!(
        status_of(&request(
            addr,
            &post("/message:send", body, Some("secret-token"))
        )),
        403
    );
}

#[test]
fn agent_card_is_served_over_a_real_socket() {
    let addr = start(None);
    let reply = request(
        addr,
        "GET /.well-known/agent.json HTTP/1.1\r\nHost: localhost\r\n\r\n",
    );
    assert_eq!(status_of(&reply), 200);
    assert!(reply.contains("Content-Type: application/json"), "{reply}");
    let body = reply.split("\r\n\r\n").nth(1).expect("body");
    let card: serde_json::Value = serde_json::from_str(body).expect("card json");
    assert_eq!(card["name"], "plaesy");
    assert_eq!(card["version"], env!("CARGO_PKG_VERSION"));
    assert!(card["skills"].is_array());
}

#[test]
fn agent_card_follows_the_token_boundary() {
    let addr = start(Some("secret-token"));
    let card = "GET /.well-known/agent.json HTTP/1.1\r\nHost: localhost\r\n";
    assert_eq!(status_of(&request(addr, &format!("{card}\r\n"))), 401);
    assert_eq!(
        status_of(&request(
            addr,
            &format!("{card}Authorization: Bearer wrong\r\n\r\n")
        )),
        401
    );
    let ok = request(
        addr,
        &format!("{card}Authorization: Bearer secret-token\r\n\r\n"),
    );
    assert_eq!(status_of(&ok), 200);
    assert!(ok.contains(r#""name":"plaesy""#), "{ok}");
}

#[test]
fn malformed_request_line_is_rejected() {
    let addr = start(None);
    let reply = request(addr, "\r\n\r\n");
    assert_eq!(status_of(&reply), 400);
}

#[test]
fn invalid_last_event_id_falls_back_to_initial_snapshot() {
    let addr = start(None);
    let body = r#"{"id":"e-invalid-cursor","from":"alpha","to":"beta","text":"halo"}"#;
    assert_eq!(
        status_of(&request(addr, &post("/message:send", body, None))),
        201
    );
    assert_eq!(
        status_of(&request(
            addr,
            &post("/tasks/alpha/e-invalid-cursor:cancel", "", None)
        )),
        200
    );
    let reply = request(addr, "GET /tasks/alpha/e-invalid-cursor/events HTTP/1.1\r\nHost: localhost\r\nLast-Event-ID: not-a-number\r\n\r\n");
    assert_eq!(status_of(&reply), 200, "{reply}");
    assert!(reply.contains(r#""state":"canceled""#), "{reply}");
}

#[test]
fn events_stream_initial_snapshot_includes_resume_cursor() {
    let addr = start(None);
    let body = r#"{"id":"e-snapshot","from":"alpha","to":"beta","text":"halo"}"#;
    assert_eq!(
        status_of(&request(addr, &post("/message:send", body, None))),
        201
    );
    assert_eq!(
        status_of(&request(
            addr,
            &post("/tasks/alpha/e-snapshot:cancel", "", None)
        )),
        200
    );
    let reply = request(
        addr,
        "GET /tasks/alpha/e-snapshot/events HTTP/1.1\r\nHost: localhost\r\n\r\n",
    );
    assert!(reply.contains("id: 1\nevent: task"), "{reply}");
    assert!(reply.contains(r#""state":"canceled""#), "{reply}");
}

#[test]
fn events_stream_reports_gap_after_pruning_old_events() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let store = Arc::new(Mutex::new(MessageStore::in_memory().expect("store")));
    let service_store = Arc::clone(&store);
    thread::spawn(move || {
        serve(
            listener,
            service_store,
            None,
            std::path::PathBuf::from("no-such-dir-for-tests"),
        )
    });
    let body = r#"{"id":"e-gap","from":"alpha","to":"beta","text":"halo"}"#;
    assert_eq!(
        status_of(&request(addr, &post("/message:send", body, None))),
        201
    );
    store
        .lock()
        .unwrap()
        .claim_next("beta", 60)
        .unwrap()
        .expect("claim");
    assert_eq!(
        status_of(&request(addr, &post("/tasks/alpha/e-gap:cancel", "", None))),
        200
    );
    assert_eq!(store.lock().unwrap().prune_task_events(1).unwrap(), 2);
    let reply = request(
        addr,
        "GET /tasks/alpha/e-gap/events HTTP/1.1\r\nHost: localhost\r\nLast-Event-ID: 0\r\n\r\n",
    );
    assert!(
        reply.contains("event: error\ndata: {\"error\":\"event history gap\"}"),
        "{reply}"
    );
}

#[test]
fn events_stream_resumes_after_last_event_id() {
    let addr = start(None);
    let body = r#"{"id":"e-2","from":"alpha","to":"beta","text":"halo"}"#;
    assert_eq!(
        status_of(&request(addr, &post("/message:send", body, None))),
        201
    );
    assert_eq!(
        status_of(&request(addr, &post("/tasks/alpha/e-2:cancel", "", None))),
        200
    );
    let reply = request(
        addr,
        "GET /tasks/alpha/e-2/events HTTP/1.1\r\nHost: localhost\r\nLast-Event-ID: 0\r\n\r\n",
    );
    assert!(reply.contains("id: 1\nevent: task"), "{reply}");
    assert!(reply.contains(r#""state":"canceled""#), "{reply}");
    assert!(!reply.contains(r#""state":"submitted""#), "{reply}");
}

#[test]
fn events_stream_sends_keepalive_after_idle_period() {
    let addr = start(None);
    let body = r#"{"id":"e-keepalive","from":"alpha","to":"beta","text":"halo"}"#;
    assert_eq!(
        status_of(&request(addr, &post("/message:send", body, None))),
        201
    );
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.set_nonblocking(true).expect("set nonblocking");
    stream
        .write_all(b"GET /tasks/alpha/e-keepalive/events HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .expect("write");
    let mut received = Vec::new();
    let mut chunk = [0; 1024];
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    while !String::from_utf8_lossy(&received).contains(": keepalive\n\n") {
        match stream.read(&mut chunk) {
            Ok(0) => panic!("stream closed before keepalive"),
            Ok(count) => received.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(std::time::Instant::now() < deadline, "keepalive timed out");
                thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(error) => panic!("read keepalive: {error}"),
        }
    }
}

#[test]
fn events_stream_reports_changes_and_closes_at_a_terminal_state() {
    let addr = start(None);
    let body = r#"{"id":"e-1","from":"alpha","to":"beta","text":"halo"}"#;
    assert_eq!(
        status_of(&request(addr, &post("/message:send", body, None))),
        201
    );
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .write_all(b"GET /tasks/alpha/e-1/events HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .expect("write");
    thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(
        status_of(&request(addr, &post("/tasks/alpha/e-1:cancel", "", None))),
        200
    );
    let mut events = String::new();
    stream
        .read_to_string(&mut events)
        .expect("stream closes at terminal state");
    assert!(events.contains("text/event-stream"), "{events:?}");
    assert!(events.contains(r#""state":"submitted""#), "{events}");
    assert!(events.contains(r#""state":"canceled""#), "{events}");
}

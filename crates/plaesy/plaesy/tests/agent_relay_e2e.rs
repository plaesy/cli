//! End-to-end relay over real HTTP: `plaesy agent serve` with one bearer token per agent.
//!
//! Each test run starts the built `plaesy` binary on loopback, sends and claims messages over
//! TCP, restarts the server to check durability, and revokes one token to check that the
//! revocation takes effect. Synthetic data only.

use plaesy::memory::mcp::tokens::{self, TokenFile};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A running `plaesy agent serve`. The child is killed when the value is dropped.
struct Server {
    child: Child,
    port: u16,
}

impl Server {
    fn start(repo: &Path, tokens_file: &Path) -> Self {
        let port = free_port();
        let child = Command::new(env!("CARGO_BIN_EXE_plaesy"))
            .args(["agent", "serve", "--port", &port.to_string(), "--path"])
            .arg(repo)
            .env("PLAESY_AGENT_TOKENS_FILE", tokens_file)
            .env_remove("PLAESY_AGENT_TOKEN")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start plaesy agent serve");
        let server = Self { child, port };
        let deadline = Instant::now() + Duration::from_secs(30);
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(Instant::now() < deadline, "server did not listen on {port}");
            std::thread::sleep(Duration::from_millis(50));
        }
        server
    }

    /// Stops the server process, as a crash or restart would.
    fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn call(&self, method: &str, path: &str, token: Option<&str>, body: &str) -> (u16, String) {
        http(self.port, method, path, token, body)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind free port");
    listener.local_addr().expect("local addr").port()
}

/// One HTTP/1.1 request on a fresh connection. Returns the status code and the body.
fn http(port: u16, method: &str, path: &str, token: Option<&str>, body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("read timeout");
    let auth = token
        .map(|value| format!("Authorization: Bearer {value}\r\n"))
        .unwrap_or_default();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).expect("write request");
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("read response");
    let status = response
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .expect("status code");
    let body = response
        .split_once("\r\n\r\n")
        .map(|(_, text)| text.to_owned())
        .unwrap_or_default();
    (status, body)
}

/// Writes a token file with one token per label, outside the repository. Returns the tokens.
fn write_tokens(path: &Path, labels: &[&str]) -> Vec<String> {
    let now = tokens::now_unix();
    let mut file = TokenFile::default();
    let issued = labels
        .iter()
        .map(|label| file.add(label, now).expect("add token"))
        .collect();
    tokens::save(path, &file).expect("save token file");
    issued
}

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_else(|_| panic!("not JSON: {text}"))
}

fn token_file(dir: &Path) -> PathBuf {
    dir.join("agent-tokens.toml")
}

#[test]
fn agent_relay_delivers_authenticated_messages_and_keeps_them_across_restart() {
    let repo = tempfile::tempdir().unwrap();
    // The server keeps its relay database under `<repo>/.plaesy`, which must already exist.
    std::fs::create_dir(repo.path().join(".plaesy")).unwrap();
    let secrets = tempfile::tempdir().unwrap();
    let tokens_path = token_file(secrets.path());
    let issued = write_tokens(&tokens_path, &["alice", "bob", "mallory"]);
    let (alice, bob, mallory) = (&issued[0], &issued[1], &issued[2]);

    let mut server = Server::start(repo.path(), &tokens_path);

    // No token: refused before any routing.
    let (status, _) = server.call("POST", "/message:send", None, "{}");
    assert_eq!(status, 401, "a request without a token must be refused");

    // Alice sends to Bob.
    let send = r#"{"id":"m-1","from":"alice","to":"bob","text":"hello bob"}"#;
    let (status, body) = server.call("POST", "/message:send", Some(alice), send);
    assert_eq!(status, 201, "{body}");
    let first_state = json(&body)["state"].clone();

    // A retry with the same content returns the stored state: one message, no second effect.
    let (status, body) = server.call("POST", "/message:send", Some(alice), send);
    assert_eq!(status, 201, "{body}");
    assert_eq!(json(&body)["state"], first_state);

    // Same id with different content is a conflict.
    let changed = r#"{"id":"m-1","from":"alice","to":"bob","text":"changed"}"#;
    let (status, _) = server.call("POST", "/message:send", Some(alice), changed);
    assert_eq!(
        status, 409,
        "reusing an id with other content must conflict"
    );

    // Forged sender: Alice's token cannot send as Bob.
    let forged = r#"{"id":"m-forged","from":"bob","to":"alice","text":"spoof"}"#;
    let (status, _) = server.call("POST", "/message:send", Some(alice), forged);
    assert_eq!(status, 403, "a token may send only as its own label");

    // Another agent cannot read or claim Alice's message.
    let (status, _) = server.call("GET", "/tasks/alice/m-1", Some(mallory), "");
    assert_eq!(status, 404, "a task is visible only to its sender");
    let (status, _) = server.call("GET", "/claims/alice/m-1", Some(mallory), "");
    assert_eq!(status, 404, "a message is visible only to its recipient");
    let (status, body) = server.call("POST", "/claims:next", Some(mallory), "{}");
    assert_eq!(status, 204, "no message is addressed to mallory: {body}");

    // Bob claims the message and sees its text.
    let (status, body) = server.call("POST", "/claims:next", Some(bob), "{}");
    assert_eq!(status, 200, "{body}");
    let claimed = json(&body);
    assert_eq!(claimed["from"], "alice");
    assert_eq!(claimed["text"], "hello bob");
    let lease = claimed["lease"]["token"]
        .as_str()
        .expect("claim returns a lease token")
        .to_owned();

    // Bob acknowledges with the lease token. The sender sees the completed state.
    let done = format!(r#"{{"lease":"{lease}"}}"#);
    let (status, body) = server.call("POST", "/claims/alice/m-1:complete", Some(bob), &done);
    assert_eq!(status, 200, "{body}");
    let (status, body) = server.call("GET", "/tasks/alice/m-1", Some(alice), "");
    assert_eq!(status, 200, "{body}");
    assert_eq!(json(&body)["state"], "completed");

    // Offline recipient: the message waits as queued and nothing claims it on Carol's behalf.
    let to_carol = r#"{"id":"m-2","from":"alice","to":"carol","text":"for carol"}"#;
    let (status, _) = server.call("POST", "/message:send", Some(alice), to_carol);
    assert_eq!(status, 201);
    let (status, body) = server.call("GET", "/tasks/alice/m-2", Some(alice), "");
    assert_eq!(status, 200, "{body}");
    assert_ne!(json(&body)["state"], "completed");

    // Restart: the completed task is still completed, read from the durable relay database.
    server.stop();
    server = Server::start(repo.path(), &tokens_path);
    let (status, body) = server.call("GET", "/tasks/alice/m-1", Some(alice), "");
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        json(&body)["state"],
        "completed",
        "state lost across restart"
    );

    // Revoke Bob. The file is re-read within a few seconds, and Bob's token is refused after that.
    let mut file = tokens::load(&tokens_path).expect("load").expect("present");
    file.revoke("bob").expect("revoke bob");
    tokens::save(&tokens_path, &file).expect("save revoked file");
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let (status, _) = server.call("POST", "/claims:next", Some(bob), "{}");
        if status == 401 {
            break;
        }
        assert!(Instant::now() < deadline, "revoked token still accepted");
        std::thread::sleep(Duration::from_millis(500));
    }
    let (status, _) = server.call("POST", "/claims:next", Some(alice), "{}");
    assert_ne!(status, 401, "revoking bob must not revoke alice");
}

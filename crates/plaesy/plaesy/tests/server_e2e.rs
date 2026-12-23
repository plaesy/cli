//! End-to-end test for the local `plaesy server` document API.
//!
//! This starts the real binary, exercises the loopback HTTP API, stops it, and
//! starts it again with the same SQLite database to verify process-level
//! persistence. It uses only temporary files and an ephemeral loopback port.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    port: u16,
}

impl Server {
    fn start(root: &Path, db: &Path) -> Self {
        let port = free_port();
        let mut child = Command::new(env!("CARGO_BIN_EXE_plaesy"))
            .args(["server", "--bind", &format!("127.0.0.1:{port}")])
            .args(["--db"])
            .arg(db)
            .current_dir(root)
            .env("PLAESY_HOME", root.join("home"))
            .env_remove("PLAESY_OIDC_ISSUER")
            .env_remove("PLAESY_OIDC_AUDIENCE")
            .env_remove("PLAESY_TENANCY_DB")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start plaesy server");

        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return Self { child, port };
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let stderr = child
                    .wait_with_output()
                    .map(|output| String::from_utf8_lossy(&output.stderr).into_owned())
                    .unwrap_or_else(|error| format!("failed to collect server stderr: {error}"));
                panic!("server did not listen on {port}; stderr: {stderr}");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn request(&self, method: &str, path: &str, body: Option<&Value>) -> (u16, Value) {
        let body = body.map(Value::to_string).unwrap_or_default();
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).expect("connect to server");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("set read timeout");
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.port,
            body.len()
        );
        stream.write_all(request.as_bytes()).expect("write request");

        let mut response = String::new();
        stream.read_to_string(&mut response).expect("read response");
        let status = response
            .split_whitespace()
            .nth(1)
            .and_then(|value| value.parse::<u16>().ok())
            .expect("HTTP status code");
        let body = response
            .split_once("\r\n\r\n")
            .map(|(_, body)| body)
            .unwrap_or_default();
        let json = if body.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(body).expect("JSON response")
        };
        (status, json)
    }

    fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind ephemeral port");
    listener.local_addr().expect("read ephemeral port").port()
}

#[test]
fn local_server_crud_survives_process_restart() {
    let project = tempfile::tempdir().expect("temporary project");
    let db = project.path().join(".plaesy").join("server.sqlite");
    std::fs::create_dir_all(db.parent().expect("database parent")).expect("create database parent");

    let server = Server::start(project.path(), &db);
    let (status, health) = server.request("GET", "/v1/health", None);
    assert_eq!(status, 200, "health response: {health}");
    assert_eq!(health["ok"], true);

    let (status, ready) = server.request("GET", "/v1/ready", None);
    assert_eq!(status, 200, "ready response: {ready}");
    assert_eq!(ready["ok"], true);

    let document = json!({"id": "flow-1", "name": "first flow", "steps": ["start"]});
    let (status, body) = server.request("PUT", "/v1/documents/flow/flow-1", Some(&document));
    assert_eq!(status, 200, "put response: {body}");
    assert_eq!(body["ok"], true);

    let (status, body) = server.request("GET", "/v1/documents/flow/flow-1", None);
    assert_eq!(status, 200, "get response: {body}");
    assert_eq!(body, document);

    let (status, body) = server.request("GET", "/v1/documents/flow", None);
    assert_eq!(status, 200, "list response: {body}");
    assert_eq!(body["ids"], json!(["flow-1"]));

    let (status, body) = server.request("DELETE", "/v1/documents/flow/flow-1", None);
    assert_eq!(status, 200, "delete response: {body}");
    assert_eq!(body["deleted"], true);

    let (status, body) = server.request("GET", "/v1/documents/flow/flow-1", None);
    assert_eq!(status, 404, "missing response: {body}");

    let persisted = json!({"id": "flow-2", "name": "persisted flow", "steps": ["persist"]});
    let (status, body) = server.request("PUT", "/v1/documents/flow/flow-2", Some(&persisted));
    assert_eq!(status, 200, "persist response: {body}");
    server.stop();

    let server = Server::start(project.path(), &db);
    let (status, body) = server.request("GET", "/v1/documents/flow/flow-2", None);
    assert_eq!(status, 200, "reopen response: {body}");
    assert_eq!(body, persisted);
    server.stop();
}

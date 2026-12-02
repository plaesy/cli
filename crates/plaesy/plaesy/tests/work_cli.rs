//! Tes ujung-ke-ujung `plaesy work` lewat binary sungguhan terhadap server loopback.
//!
//! Konfigurasi contoh diambil langsung dari `docs/commands/work.md`, sehingga dokumentasi dan
//! perilaku binary tidak bisa menyimpang diam-diam.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use tempfile::TempDir;

const DOC: &str = include_str!("../../../../docs/commands/work.md");
const TOKEN_VAR: &str = "PLAESY_CLICKUP_TOKEN";
const TOKEN: &str = "pk_uji_rahasia_jangan_bocor";

type RequestLog = Arc<Mutex<Vec<(String, String)>>>;
type TestServer = (String, RequestLog, JoinHandle<()>);

/// Blok TOML pertama di dokumen, dengan URL dasar diganti ke loopback dan `enabled` diatur.
fn doc_config(base: &str, enabled: bool) -> String {
    let start = DOC
        .find("```toml")
        .expect("blok toml di docs/commands/work.md")
        + "```toml".len();
    let rest = &DOC[start..];
    let block = &rest[..rest.find("```").expect("penutup blok toml")];
    block
        .replace("https://api.clickup.com", base)
        .replace("enabled = true", &format!("enabled = {enabled}"))
}

/// Server satu koneksi per balasan. Mengembalikan baris request dan body setiap permintaan.
fn serve(replies: Vec<(u16, &'static str)>) -> TestServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().expect("alamat"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    let handle = thread::spawn(move || {
        for (status, body) in replies {
            let (mut stream, _) = listener.accept().expect("terima koneksi");
            let mut reader = BufReader::new(stream.try_clone().expect("klon stream"));
            let mut request_line = String::new();
            reader
                .read_line(&mut request_line)
                .expect("baca request line");
            let mut content_length = 0usize;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("baca header");
                let trimmed = line.trim_end();
                if trimmed.is_empty() {
                    break;
                }
                if let Some(value) = trimmed.to_ascii_lowercase().strip_prefix("content-length:") {
                    content_length = value.trim().parse().expect("content-length");
                }
            }
            let mut raw = vec![0u8; content_length];
            reader.read_exact(&mut raw).expect("baca body");
            log.lock().expect("kunci log").push((
                request_line.trim_end().to_owned(),
                String::from_utf8(raw).expect("body utf-8"),
            ));
            let response = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream
                .write_all(response.as_bytes())
                .expect("tulis balasan");
        }
    });
    (base, seen, handle)
}

/// Menjalankan `plaesy work ...` di dalam repositori uji. Lingkungan vault dibersihkan dan
/// direktori home diarahkan ke sandbox, sehingga konfigurasi pengguna tidak ikut terbaca.
fn work(repo: &Path, args: &[&str], token: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_plaesy"));
    command
        .current_dir(repo)
        .env_remove("PLAESY_VAULT_ROOT")
        .env_remove("PLAESY_PROJECT_KEY")
        .env("HOME", repo)
        .env("USERPROFILE", repo)
        .env_remove(TOKEN_VAR)
        .arg("work")
        .args(args);
    if let Some(value) = token {
        command.env(TOKEN_VAR, value);
    }
    command.output().expect("jalankan plaesy work")
}

/// Repositori uji dengan satu tugas di `doing`.
fn repo_with_task() -> TempDir {
    let dir = TempDir::new().expect("direktori sementara");
    let task = dir.path().join(".plaesy/tasks/doing/task-a");
    fs::create_dir_all(&task).expect("buat folder tugas");
    fs::write(task.join("task.md"), "# Tugas A\n").expect("tulis task.md");
    dir
}

fn assert_no_token(output: &Output) {
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!text.contains(TOKEN), "token bocor ke keluaran: {text}");
}

#[test]
fn list_link_push_and_unlink_over_the_real_binary() {
    let repo = repo_with_task();
    let config = repo.path().join(".plaesy/work.toml");
    let list_reply = r#"{"tasks":[{"id":"86a1","name":"Siapkan API","status":{"status":"in progress"},"assignees":[{"username":"rina"}]}],"last_page":true}"#;
    let (base, seen, server) = serve(vec![(200, list_reply), (200, "{}")]);
    fs::write(&config, doc_config(&base, true)).expect("tulis konfigurasi");

    let linked = work(repo.path(), &["link", "task-a", "86a1"], None);
    assert!(
        linked.status.success(),
        "{}",
        String::from_utf8_lossy(&linked.stderr)
    );
    assert!(String::from_utf8_lossy(&linked.stdout).contains("ditautkan ke 86a1"));
    assert!(repo.path().join(".plaesy/work-links.json").is_file());

    let listed = work(
        repo.path(),
        &["list", "--config", config.to_str().unwrap()],
        Some(TOKEN),
    );
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let out = String::from_utf8_lossy(&listed.stdout);
    assert!(
        out.contains("86a1\tin progress\tdoing\tSiapkan API"),
        "keluaran list: {out}"
    );
    assert_no_token(&listed);

    let pushed = work(
        repo.path(),
        &["push", "task-a", "--config", config.to_str().unwrap()],
        Some(TOKEN),
    );
    assert!(
        pushed.status.success(),
        "{}",
        String::from_utf8_lossy(&pushed.stderr)
    );
    assert_no_token(&pushed);
    server.join().expect("server selesai");

    let requests = seen.lock().expect("kunci log");
    assert_eq!(requests.len(), 2);
    assert!(requests[0]
        .0
        .starts_with("GET /api/v2/list/901/task?page=0"));
    assert_eq!(requests[1].0, "PUT /api/v2/task/86a1 HTTP/1.1");
    assert_eq!(requests[1].1, r#"{"status":"in progress"}"#);
    drop(requests);

    let unlinked = work(repo.path(), &["unlink", "task-a"], None);
    assert!(unlinked.status.success());
    let unlinked_push = work(
        repo.path(),
        &["push", "task-a", "--config", config.to_str().unwrap()],
        Some(TOKEN),
    );
    assert!(!unlinked_push.status.success());
    assert!(String::from_utf8_lossy(&unlinked_push.stderr).contains("belum ditautkan"));
}

#[test]
fn disabled_config_refuses_before_any_connection() {
    let repo = repo_with_task();
    let config = repo.path().join(".plaesy/work.toml");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().expect("alamat"));
    fs::write(&config, doc_config(&base, false)).expect("tulis konfigurasi");

    let output = work(
        repo.path(),
        &["list", "--config", config.to_str().unwrap()],
        Some(TOKEN),
    );

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("nonaktif"));
    listener.set_nonblocking(true).expect("mode nonblocking");
    assert!(
        listener.accept().is_err(),
        "konfigurasi nonaktif tidak boleh membuka koneksi"
    );
}

#[test]
fn unmapped_status_is_refused_without_a_request() {
    let repo = repo_with_task();
    let config = repo.path().join(".plaesy/work.toml");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().expect("alamat"));
    fs::write(&config, doc_config(&base, true)).expect("tulis konfigurasi");
    let linked = work(repo.path(), &["link", "task-a", "86a1"], None);
    assert!(linked.status.success());

    let output = work(
        repo.path(),
        &[
            "push",
            "task-a",
            "--status",
            "review",
            "--config",
            config.to_str().unwrap(),
        ],
        Some(TOKEN),
    );

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("belum dipetakan"));
    listener.set_nonblocking(true).expect("mode nonblocking");
    assert!(
        listener.accept().is_err(),
        "status tanpa pemetaan tidak boleh memicu permintaan"
    );
}

#[test]
fn unknown_task_is_refused() {
    let repo = repo_with_task();
    let output = work(repo.path(), &["link", "tidak-ada", "86a1"], None);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("tidak ditemukan"));
}

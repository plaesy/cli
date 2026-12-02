//! Tes ujung-ke-ujung: adapter memakai klien ureq sungguhan terhadap server loopback yang
//! merekam setiap permintaan. Tidak ada jaringan keluar.

use plaesy_adapter_http_client::UreqClient;
use plaesy_adapter_work_management::{
    Link, LinkSet, PlaesyStatus, Provider, StatusMap, StatusPair, WorkAdapter, WorkConfig,
    WorkError,
};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

const TOKEN: &str = "tok-e2e-7f3a91";

#[derive(Debug, Clone)]
struct Seen {
    method: String,
    path: String,
    auth: Option<String>,
    body: String,
}

/// Server loopback: satu koneksi per balasan, membalas berurutan, dan merekam permintaan.
fn mock_server(replies: Vec<(u16, String)>) -> (String, Arc<Mutex<Vec<Seen>>>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().expect("alamat lokal"));
    let log = Arc::new(Mutex::new(Vec::new()));
    let recorder = Arc::clone(&log);
    let handle = thread::spawn(move || {
        for (status, body) in replies {
            let (mut stream, _) = listener.accept().expect("terima koneksi");
            let mut reader = BufReader::new(stream.try_clone().expect("salin stream"));
            let mut request_line = String::new();
            reader
                .read_line(&mut request_line)
                .expect("baris permintaan");
            let mut parts = request_line.split_whitespace();
            let method = parts.next().unwrap_or_default().to_owned();
            let path = parts.next().unwrap_or_default().to_owned();
            let mut auth = None;
            let mut length = 0usize;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("header");
                let line = line.trim_end();
                if line.is_empty() {
                    break;
                }
                if let Some((name, value)) = line.split_once(':') {
                    let value = value.trim();
                    match name.trim().to_ascii_lowercase().as_str() {
                        "authorization" => auth = Some(value.to_owned()),
                        "content-length" => length = value.parse().unwrap_or(0),
                        _ => {}
                    }
                }
            }
            let mut raw = vec![0u8; length];
            reader.read_exact(&mut raw).expect("body");
            recorder.lock().expect("kunci log").push(Seen {
                method,
                path,
                auth,
                body: String::from_utf8_lossy(&raw).into_owned(),
            });
            let response = format!(
                "HTTP/1.1 {status} Status\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream
                .write_all(response.as_bytes())
                .expect("tulis balasan");
        }
    });
    (base, log, handle)
}

fn map(pairs: &[(PlaesyStatus, &str)]) -> StatusMap {
    StatusMap::new(
        pairs
            .iter()
            .map(|(plaesy, external)| StatusPair {
                plaesy: *plaesy,
                external: (*external).to_owned(),
            })
            .collect(),
    )
    .expect("peta valid")
}

fn config(provider: Provider, base: &str, container: &str, status_map: StatusMap) -> WorkConfig {
    WorkConfig {
        enabled: true,
        provider,
        base_url: base.to_owned(),
        container: container.to_owned(),
        token_env: "PLAESY_WORK_TOKEN".to_owned(),
        email: Some("bot@example.invalid".to_owned()),
        status_map,
    }
}

fn link(task: &str, external: &str) -> LinkSet {
    LinkSet::new(vec![Link {
        plaesy_task_id: task.to_owned(),
        external_id: external.to_owned(),
    }])
    .expect("tautan valid")
}

#[test]
fn clickup_lists_and_pushes_status_over_http() {
    let list = r#"{"tasks":[{"id":"abc123","name":"Tulis laporan","status":{"status":"in progress"},"assignees":[]}],"last_page":true}"#;
    let (base, seen, server) = mock_server(vec![(200, list.to_owned()), (200, "{}".to_owned())]);
    let cfg = config(
        Provider::ClickUp,
        &base,
        "900100",
        map(&[
            (PlaesyStatus::Doing, "in progress"),
            (PlaesyStatus::Done, "complete"),
        ]),
    );
    let client = UreqClient;
    let adapter = WorkAdapter::new(&cfg, &client, TOKEN).expect("adapter aktif");

    let items = adapter.list().expect("daftar");
    assert_eq!(items[0].plaesy_status, Some(PlaesyStatus::Doing));
    adapter
        .push_status(&link("task-1", "abc123"), "task-1", PlaesyStatus::Done)
        .expect("dorong status");
    server.join().expect("server selesai");

    let seen = seen.lock().expect("kunci log");
    assert_eq!(seen[0].method, "GET");
    assert!(seen[0].path.starts_with("/api/v2/list/900100/task?page=0"));
    assert_eq!(seen[0].auth.as_deref(), Some(TOKEN));
    assert_eq!(seen[1].method, "PUT");
    assert_eq!(seen[1].path, "/api/v2/task/abc123");
    assert_eq!(seen[1].body, r#"{"status":"complete"}"#);
}

#[test]
fn jira_lists_and_transitions_over_http() {
    let search = r#"{"issues":[{"key":"OPS-7","fields":{"summary":"Perbarui server","status":{"name":"In Progress"},"assignee":null}}]}"#;
    let transitions = r#"{"transitions":[{"id":"31","name":"Finish","to":{"name":"Done"}}]}"#;
    let (base, seen, server) = mock_server(vec![
        (200, search.to_owned()),
        (200, transitions.to_owned()),
        (204, String::new()),
    ]);
    let cfg = config(
        Provider::Jira,
        &base,
        "OPS",
        map(&[
            (PlaesyStatus::Doing, "In Progress"),
            (PlaesyStatus::Done, "Done"),
        ]),
    );
    let client = UreqClient;
    let adapter = WorkAdapter::new(&cfg, &client, TOKEN).expect("adapter aktif");

    let items = adapter.list().expect("daftar");
    assert_eq!(items[0].external_id, "OPS-7");
    adapter
        .push_status(&link("task-1", "OPS-7"), "task-1", PlaesyStatus::Done)
        .expect("transisi");
    server.join().expect("server selesai");

    let seen = seen.lock().expect("kunci log");
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/rest/api/3/search/jql");
    assert_eq!(seen[1].path, "/rest/api/3/issue/OPS-7/transitions");
    assert_eq!(seen[2].method, "POST");
    assert_eq!(seen[2].body, r#"{"transition":{"id":"31"}}"#);
    assert!(seen[0]
        .auth
        .as_deref()
        .is_some_and(|value| value.starts_with("Basic ")));
}

#[test]
fn openproject_lists_and_patches_with_lock_version_over_http() {
    let list = r#"{"total":1,"count":1,"_embedded":{"elements":[{"id":501,"subject":"Desain halaman","lockVersion":3,"_links":{"status":{"href":"/api/v3/statuses/7","title":"In progress"},"assignee":{"title":null}}}]}}"#;
    let (base, seen, server) = mock_server(vec![
        (200, list.to_owned()),
        (200, r#"{"id":501,"lockVersion":3}"#.to_owned()),
        (200, "{}".to_owned()),
    ]);
    let cfg = config(
        Provider::OpenProject,
        &base,
        "42",
        map(&[(PlaesyStatus::Doing, "7"), (PlaesyStatus::Done, "12")]),
    );
    let client = UreqClient;
    let adapter = WorkAdapter::new(&cfg, &client, TOKEN).expect("adapter aktif");

    let items = adapter.list().expect("daftar");
    assert_eq!(items[0].status_label, "In progress");
    adapter
        .push_status(&link("task-1", "501"), "task-1", PlaesyStatus::Done)
        .expect("ubah status");
    server.join().expect("server selesai");

    let seen = seen.lock().expect("kunci log");
    assert_eq!(
        seen[0].path,
        "/api/v3/projects/42/work_packages?pageSize=100"
    );
    assert_eq!(seen[1].method, "GET");
    assert_eq!(seen[2].method, "PATCH");
    assert_eq!(seen[2].path, "/api/v3/work_packages/501");
    let body: serde_json::Value = serde_json::from_str(&seen[2].body).expect("body JSON");
    assert_eq!(body["lockVersion"], 3);
    assert_eq!(body["_links"]["status"]["href"], "/api/v3/statuses/12");
}

#[test]
fn disabled_adapter_sends_no_request() {
    let (base, seen, server) = mock_server(Vec::new());
    let mut cfg = config(
        Provider::ClickUp,
        &base,
        "900100",
        map(&[(PlaesyStatus::Done, "complete")]),
    );
    cfg.enabled = false;
    let client = UreqClient;

    let result = WorkAdapter::new(&cfg, &client, TOKEN).map(|_| ());

    assert_eq!(result, Err(WorkError::Disabled));
    server.join().expect("server selesai");
    assert!(seen.lock().expect("kunci log").is_empty());
}

#[test]
fn remote_error_body_is_redacted_and_token_stays_out() {
    let leaked = format!("invalid token {TOKEN}");
    let (base, _seen, server) = mock_server(vec![(500, leaked)]);
    let cfg = config(
        Provider::ClickUp,
        &base,
        "900100",
        map(&[(PlaesyStatus::Done, "complete")]),
    );
    let client = UreqClient;
    let adapter = WorkAdapter::new(&cfg, &client, TOKEN).expect("adapter aktif");

    let error = adapter.list().expect_err("balasan 500 harus galat");
    server.join().expect("server selesai");

    let text = format!("{error} {error:?}");
    assert!(!text.contains(TOKEN), "token bocor: {text}");
    assert!(matches!(error, WorkError::Remote { status: 500, .. }));
}

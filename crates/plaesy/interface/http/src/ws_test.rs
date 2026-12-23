use super::*;
use crate::auth::Verifier;
use futures_util::{SinkExt, StreamExt};
use jsonwebtoken::{encode, Algorithm, DecodingKey, EncodingKey, Header};
use std::net::SocketAddr;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::{
    client::IntoClientRequest, Error as WsError, Message as ClientMessage,
};
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

// Kunci uji (lihat testdata/auth/README.txt). Bukan rahasia produksi.
const PRIVATE_PEM: &[u8] = include_bytes!("testdata/auth/private.pem");
const PUBLIC_PEM: &[u8] = include_bytes!("testdata/auth/public.pem");

const ISSUER: &str = "https://auth.example.test/realms/plaesy";
const AUDIENCE: &str = "plaesy-api";
const ORIGIN: &str = "https://app.example.test";
const WAIT: Duration = Duration::from_secs(5);

type Client = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn app(chunk_delay: Duration) -> WsApp {
    let key = DecodingKey::from_rsa_pem(PUBLIC_PEM).unwrap();
    let verifier = Verifier::new(
        ISSUER,
        AUDIENCE,
        [("kid-1".to_owned(), Algorithm::RS256, key)],
    );
    WsApp::new(Arc::new(verifier), vec![ORIGIN.to_owned()]).with_chunk_delay(chunk_delay)
}

fn valid_token() -> String {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("kid-1".to_owned());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let claims = json!({
        "iss": ISSUER,
        "aud": AUDIENCE,
        "sub": "user-1",
        "exp": now + 3600,
    });
    let key = EncodingKey::from_rsa_pem(PRIVATE_PEM).unwrap();
    encode(&header, &claims, &key).unwrap()
}

async fn spawn_server(app: WsApp) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, ws_router(app)).await.unwrap();
    });
    addr
}

/// Membuka koneksi dengan header yang diberikan. `None` berarti header tidak dikirim.
async fn connect(
    addr: SocketAddr,
    token: Option<&str>,
    origin: Option<&str>,
) -> Result<Client, Box<WsError>> {
    let mut request = format!("ws://{addr}/v1/ws").into_client_request().unwrap();
    if let Some(token) = token {
        request
            .headers_mut()
            .insert("authorization", format!("Bearer {token}").parse().unwrap());
    }
    if let Some(origin) = origin {
        request
            .headers_mut()
            .insert("origin", origin.parse().unwrap());
    }
    connect_async(request)
        .await
        .map(|(ws, _)| ws)
        .map_err(Box::new)
}

/// Membuka koneksi yang sah dan membuang notification `connected` dari server.
async fn connect_ok(addr: SocketAddr) -> Client {
    let mut ws = connect(addr, Some(&valid_token()), Some(ORIGIN))
        .await
        .expect("handshake with valid token and origin must succeed");
    let hello = next_json(&mut ws).await;
    assert_eq!(hello["method"], "notification");
    assert!(hello.get("id").is_none());
    ws
}

async fn send_raw(ws: &mut Client, text: &str) {
    ws.send(ClientMessage::Text(text.to_owned().into()))
        .await
        .unwrap();
}

async fn send_json(ws: &mut Client, value: Value) {
    send_raw(ws, &value.to_string()).await;
}

fn chat_send(id: u64, thread: &str, client_msg_id: &str, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "chat.send",
        "params": { "thread_id": thread, "client_msg_id": client_msg_id, "text": text }
    })
}

/// Menunggu satu frame teks berikutnya dan mengurainya sebagai JSON.
async fn next_json(ws: &mut Client) -> Value {
    loop {
        let frame = timeout(WAIT, ws.next())
            .await
            .expect("timed out waiting for a frame")
            .expect("connection closed")
            .expect("websocket error");
        if let ClientMessage::Text(text) = frame {
            return serde_json::from_str(text.as_str()).expect("server sent invalid JSON");
        }
    }
}

/// Membaca frame sampai `done` bernilai benar atas semua frame yang sudah terkumpul.
async fn collect_until(ws: &mut Client, mut done: impl FnMut(&[Value]) -> bool) -> Vec<Value> {
    let mut seen = Vec::new();
    while !done(&seen) {
        seen.push(next_json(ws).await);
    }
    seen
}

/// Response JSON-RPC (bukan notification) dengan `id` tertentu.
fn response_for(messages: &[Value], id: u64) -> Option<&Value> {
    messages
        .iter()
        .find(|m| m.get("method").is_none() && m.get("id") == Some(&json!(id)))
}

/// Notification dengan `method` tertentu, dalam urutan kedatangan.
fn of_method(messages: &[Value], method: &str) -> Vec<Value> {
    messages
        .iter()
        .filter(|m| m["method"] == method)
        .cloned()
        .collect()
}

fn seqs(messages: &[Value]) -> Vec<u64> {
    messages
        .iter()
        .map(|m| m["params"]["seq"].as_u64().expect("event without seq"))
        .collect()
}

#[tokio::test]
async fn handshake_without_token_is_rejected_with_401() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    match connect(addr, None, Some(ORIGIN)).await.map_err(|e| *e) {
        Err(WsError::Http(response)) => {
            assert_eq!(response.status(), 401);
            assert_eq!(response.headers()["www-authenticate"], "Bearer");
        }
        other => panic!("expected HTTP 401 rejection, got {other:?}"),
    }
}

#[tokio::test]
async fn handshake_with_invalid_token_is_rejected_with_401() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    match connect(addr, Some("not-a-jwt"), Some(ORIGIN))
        .await
        .map_err(|e| *e)
    {
        Err(WsError::Http(response)) => assert_eq!(response.status(), 401),
        other => panic!("expected HTTP 401 rejection, got {other:?}"),
    }
}

#[tokio::test]
async fn handshake_with_disallowed_origin_is_rejected_with_403() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let token = valid_token();
    match connect(addr, Some(&token), Some("https://evil.example.test"))
        .await
        .map_err(|e| *e)
    {
        Err(WsError::Http(response)) => assert_eq!(response.status(), 403),
        other => panic!("expected HTTP 403 for foreign origin, got {other:?}"),
    }
}

#[tokio::test]
async fn handshake_without_origin_is_rejected_with_403() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let token = valid_token();
    match connect(addr, Some(&token), None).await.map_err(|e| *e) {
        Err(WsError::Http(response)) => assert_eq!(response.status(), 403),
        other => panic!("expected HTTP 403 for missing origin, got {other:?}"),
    }
}

#[tokio::test]
async fn valid_token_connects_and_receives_notification() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let mut ws = connect(addr, Some(&valid_token()), Some(ORIGIN))
        .await
        .expect("valid token and origin must upgrade");
    let event = next_json(&mut ws).await;
    assert_eq!(event["jsonrpc"], "2.0");
    assert_eq!(event["method"], "notification");
    assert_eq!(event["params"]["message"], "connected");
    assert!(event.get("id").is_none(), "notifications carry no id");
}

#[tokio::test]
async fn request_response_echoes_id_and_reports_errors() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let mut ws = connect_ok(addr).await;

    send_json(
        &mut ws,
        json!({ "jsonrpc": "2.0", "id": "abc", "method": "nope", "params": {} }),
    )
    .await;
    let response = next_json(&mut ws).await;
    assert_eq!(response["id"], "abc");
    assert_eq!(response["error"]["code"], ERR_METHOD_NOT_FOUND);

    // chat.cancel tanpa aliran aktif berhasil dengan cancelled=false.
    send_json(
        &mut ws,
        json!({ "jsonrpc": "2.0", "id": 7, "method": "chat.cancel", "params": { "thread_id": "t1" } }),
    )
    .await;
    let response = next_json(&mut ws).await;
    assert_eq!(response["id"], 7);
    assert_eq!(
        response["result"],
        json!({ "thread_id": "t1", "cancelled": false })
    );

    // Params tidak lengkap memberi -32602, termasuk client_msg_id yang wajib.
    send_json(&mut ws, json!({ "jsonrpc": "2.0", "id": 8, "method": "chat.send", "params": { "thread_id": "t1", "text": "x" } })).await;
    let response = next_json(&mut ws).await;
    assert_eq!(response["id"], 8);
    assert_eq!(response["error"]["code"], ERR_INVALID_PARAMS);
}

#[tokio::test]
async fn chat_send_streams_sequenced_deltas_then_done_and_response() {
    let addr = spawn_server(app(Duration::from_millis(5))).await;
    let mut ws = connect_ok(addr).await;

    send_json(&mut ws, chat_send(1, "thread-a", "m1", "alpha beta  gamma")).await;
    let seen = collect_until(&mut ws, |m| {
        response_for(m, 1).is_some() && of_method(m, "chat.done").len() == 1
    })
    .await;

    let response = response_for(&seen, 1).unwrap();
    assert_eq!(response["result"]["text"], "alpha beta gamma");
    assert_eq!(response["result"]["duplicate"], false);

    let deltas = of_method(&seen, "chat.delta");
    assert_eq!(deltas.len(), 3, "one delta per word");
    let joined: String = deltas
        .iter()
        .map(|d| d["params"]["delta"].as_str().unwrap())
        .collect();
    assert_eq!(joined, "alpha beta gamma");
    for delta in &deltas {
        assert!(delta.get("id").is_none());
        assert_eq!(delta["params"]["client_msg_id"], "m1");
        assert_eq!(delta["params"]["thread_id"], "thread-a");
    }
    // Seq naik dari 1 tanpa celah; chat.done mengikuti sebagai seq berikutnya.
    let done = of_method(&seen, "chat.done");
    assert_eq!(seqs(&deltas), vec![1, 2, 3]);
    assert_eq!(done[0]["params"]["seq"], 4);
    assert_eq!(done[0]["params"]["text"], "alpha beta gamma");
}

#[tokio::test]
async fn chat_cancel_stops_stream_and_fails_pending_send() {
    let addr = spawn_server(app(Duration::from_millis(10))).await;
    let mut ws = connect_ok(addr).await;

    let text = (0..60)
        .map(|i| format!("w{i}"))
        .collect::<Vec<_>>()
        .join(" ");
    send_json(&mut ws, chat_send(10, "thread-b", "c1", &text)).await;

    // Tunggu delta pertama agar pembatalan pasti terjadi di tengah aliran.
    let first = next_json(&mut ws).await;
    assert_eq!(first["method"], "chat.delta");

    send_json(
        &mut ws,
        json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "chat.cancel",
            "params": { "thread_id": "thread-b" }
        }),
    )
    .await;

    let mut seen = vec![first];
    seen.extend(
        collect_until(&mut ws, |m| {
            response_for(m, 10).is_some()
                && response_for(m, 11).is_some()
                && of_method(m, "chat.cancelled").len() == 1
        })
        .await,
    );

    assert_eq!(
        response_for(&seen, 11).unwrap()["result"]["cancelled"],
        true
    );
    assert_eq!(
        response_for(&seen, 10).unwrap()["error"]["code"],
        ERR_CANCELLED
    );
    assert!(
        of_method(&seen, "chat.delta").len() < 60,
        "stream must stop before all words are sent"
    );
    assert!(of_method(&seen, "chat.done").is_empty());
}

#[tokio::test]
async fn second_send_on_busy_thread_is_rejected() {
    let addr = spawn_server(app(Duration::from_millis(50))).await;
    let mut ws = connect_ok(addr).await;

    send_json(&mut ws, chat_send(20, "busy", "first", "one two three")).await;
    send_json(&mut ws, chat_send(21, "busy", "second", "four five")).await;

    let seen = collect_until(&mut ws, |m| {
        response_for(m, 20).is_some() && response_for(m, 21).is_some()
    })
    .await;
    assert_eq!(
        response_for(&seen, 21).unwrap()["error"]["code"],
        ERR_THREAD_BUSY
    );
    assert_eq!(
        response_for(&seen, 20).unwrap()["result"]["text"],
        "one two three"
    );
}

#[tokio::test]
async fn chat_send_without_client_msg_id_is_rejected() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let mut ws = connect_ok(addr).await;

    send_json(
        &mut ws,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "chat.send", "params": { "thread_id": "t", "text": "hi" } }),
    )
    .await;
    let response = next_json(&mut ws).await;
    assert_eq!(response["error"]["code"], ERR_INVALID_PARAMS);
}

#[tokio::test]
async fn resume_after_disconnect_receives_rest_without_duplicates() {
    let addr = spawn_server(app(Duration::from_millis(20))).await;
    let text = (1..=20)
        .map(|i| format!("k{i}"))
        .collect::<Vec<_>>()
        .join(" ");

    // Koneksi A: terima lima delta, lalu putus di tengah aliran.
    let mut a = connect_ok(addr).await;
    send_json(&mut a, chat_send(1, "resume-t", "m-resume", &text)).await;
    let before = collect_until(&mut a, |m| of_method(m, "chat.delta").len() >= 5).await;
    assert_eq!(
        seqs(&of_method(&before, "chat.delta"))[..5],
        [1, 2, 3, 4, 5]
    );
    drop(a);

    // Koneksi B: resume dari seq 5. Event 6..=21 harus datang tanpa duplikat atau celah.
    let mut b = connect_ok(addr).await;
    send_json(
        &mut b,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "session.resume",
                "params": { "thread_id": "resume-t", "last_seq": 5 } }),
    )
    .await;
    let seen = collect_until(&mut b, |m| {
        response_for(m, 2).is_some() && of_method(m, "chat.done").len() == 1
    })
    .await;

    let events: Vec<Value> = seen
        .iter()
        .filter(|m| m["method"] == "chat.delta" || m["method"] == "chat.done")
        .cloned()
        .collect();
    assert_eq!(seqs(&events), (6..=21).collect::<Vec<u64>>());

    let resume = response_for(&seen, 2).unwrap();
    assert_eq!(resume["result"]["resync_required"], false);
    assert_eq!(resume["result"]["thread_id"], "resume-t");

    // Pengiriman ulang chat.send dengan client_msg_id sama: hasil yang sudah ada, tanpa proses ulang.
    send_json(&mut b, chat_send(3, "resume-t", "m-resume", &text)).await;
    let again = collect_until(&mut b, |m| response_for(m, 3).is_some()).await;
    let result = &response_for(&again, 3).unwrap()["result"];
    assert_eq!(result["duplicate"], true);
    assert_eq!(result["text"], text.as_str());
}

#[tokio::test]
async fn resume_outside_buffer_requires_resync() {
    let addr = spawn_server(app(Duration::ZERO).with_buffer_limits(Limits {
        max_events: 5,
        max_bytes: 1024 * 1024,
    }))
    .await;
    let text = (1..=20)
        .map(|i| format!("r{i}"))
        .collect::<Vec<_>>()
        .join(" ");

    // 20 delta + 1 done = seq 1..=21. Buffer hanya menyimpan 5 terakhir (seq 17..=21).
    let mut a = connect_ok(addr).await;
    send_json(&mut a, chat_send(1, "small", "m-small", &text)).await;
    collect_until(&mut a, |m| {
        response_for(m, 1).is_some() && of_method(m, "chat.done").len() == 1
    })
    .await;

    // last_seq = 1 sudah keluar dari buffer: resync_required dengan seq terakhir 21.
    let mut b = connect_ok(addr).await;
    send_json(
        &mut b,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "session.resume",
                "params": { "thread_id": "small", "last_seq": 1 } }),
    )
    .await;
    let seen = collect_until(&mut b, |m| response_for(m, 2).is_some()).await;
    let notice = of_method(&seen, "session.resync_required");
    assert_eq!(notice.len(), 1);
    assert_eq!(notice[0]["params"]["last_seq"], 21);
    let result = &response_for(&seen, 2).unwrap()["result"];
    assert_eq!(result["resync_required"], true);
    assert_eq!(result["last_seq"], 21);
    assert_eq!(result["replayed"], 0);

    // last_seq = 18 masih di dalam buffer: hanya 19..=21 yang dikirim ulang.
    let mut c = connect_ok(addr).await;
    send_json(
        &mut c,
        json!({ "jsonrpc": "2.0", "id": 3, "method": "session.resume",
                "params": { "thread_id": "small", "last_seq": 18 } }),
    )
    .await;
    let seen = collect_until(&mut c, |m| response_for(m, 3).is_some()).await;
    let replayed: Vec<Value> = seen
        .iter()
        .filter(|m| m.get("method").is_some())
        .cloned()
        .collect();
    assert_eq!(seqs(&replayed), vec![19, 20, 21]);
    assert!(of_method(&seen, "session.resync_required").is_empty());
    assert_eq!(
        response_for(&seen, 3).unwrap()["result"]["resync_required"],
        false
    );

    // last_seq di atas seq terakhir (misalnya server sudah restart) juga memerlukan resync.
    let mut d = connect_ok(addr).await;
    send_json(
        &mut d,
        json!({ "jsonrpc": "2.0", "id": 4, "method": "session.resume",
                "params": { "thread_id": "small", "last_seq": 999 } }),
    )
    .await;
    let seen = collect_until(&mut d, |m| response_for(m, 4).is_some()).await;
    assert_eq!(
        response_for(&seen, 4).unwrap()["result"]["resync_required"],
        true
    );
}

#[tokio::test]
async fn duplicate_chat_send_while_in_flight_is_processed_once() {
    let addr = spawn_server(app(Duration::from_millis(30))).await;
    let text = (1..=10)
        .map(|i| format!("d{i}"))
        .collect::<Vec<_>>()
        .join(" ");

    let mut a = connect_ok(addr).await;
    send_json(&mut a, chat_send(1, "once", "m-once", &text)).await;
    // Pastikan aliran sudah berjalan sebelum pengiriman ulang.
    collect_until(&mut a, |m| !of_method(m, "chat.delta").is_empty()).await;

    let mut b = connect_ok(addr).await;
    send_json(&mut b, chat_send(9, "once", "m-once", &text)).await;

    let original = collect_until(&mut a, |m| response_for(m, 1).is_some()).await;
    let duplicate = collect_until(&mut b, |m| response_for(m, 9).is_some()).await;
    let first = &response_for(&original, 1).unwrap()["result"];
    let second = &response_for(&duplicate, 9).unwrap()["result"];
    assert_eq!(first["duplicate"], false);
    assert_eq!(second["duplicate"], true);
    assert_eq!(first["text"], second["text"]);

    // Log hanya berisi satu kali proses: 10 delta dan satu chat.done, seq 1..=11.
    let mut c = connect_ok(addr).await;
    send_json(
        &mut c,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "session.resume",
                "params": { "thread_id": "once", "last_seq": 0 } }),
    )
    .await;
    let seen = collect_until(&mut c, |m| response_for(m, 2).is_some()).await;
    let events: Vec<Value> = seen
        .iter()
        .filter(|m| m.get("method").is_some())
        .cloned()
        .collect();
    assert_eq!(seqs(&events), (1..=11).collect::<Vec<u64>>());
    assert_eq!(of_method(&events, "chat.done").len(), 1);
}

#[tokio::test]
async fn duplicate_chat_send_after_completion_returns_stored_result() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let mut ws = connect_ok(addr).await;

    send_json(&mut ws, chat_send(1, "stored", "m-stored", "x y")).await;
    collect_until(&mut ws, |m| response_for(m, 1).is_some()).await;

    send_json(&mut ws, chat_send(2, "stored", "m-stored", "x y")).await;
    let seen = collect_until(&mut ws, |m| response_for(m, 2).is_some()).await;
    assert_eq!(response_for(&seen, 2).unwrap()["result"]["duplicate"], true);
    assert_eq!(response_for(&seen, 2).unwrap()["result"]["text"], "x y");
}

#[tokio::test]
async fn ping_without_pong_closes_connection() {
    let addr = spawn_server(app(Duration::ZERO).with_heartbeat(Duration::from_millis(100))).await;
    let mut ws = connect_ok(addr).await;

    // Klien berhenti membaca: pong tidak pernah dikirim. Server harus menutup koneksi.
    tokio::time::sleep(Duration::from_millis(350)).await;

    let mut pings = 0;
    loop {
        let frame = timeout(WAIT, ws.next())
            .await
            .expect("server did not close a connection without pong");
        match frame {
            Some(Ok(ClientMessage::Ping(_))) => pings += 1,
            Some(Ok(ClientMessage::Close(_))) | None | Some(Err(_)) => break,
            Some(Ok(other)) => panic!("unexpected frame {other:?}"),
        }
    }
    assert!(pings >= 1, "server should have sent a heartbeat ping first");
}

#[tokio::test]
async fn connection_answering_pings_stays_open() {
    let addr = spawn_server(app(Duration::ZERO).with_heartbeat(Duration::from_millis(100))).await;
    let mut ws = connect_ok(addr).await;

    // Membaca dan mengirim flush agar pong otomatis terkirim, selama lebih dari beberapa tik.
    let until = tokio::time::Instant::now() + Duration::from_millis(600);
    while tokio::time::Instant::now() < until {
        let _ = timeout(Duration::from_millis(50), ws.next()).await;
        ws.flush().await.unwrap();
    }

    send_json(
        &mut ws,
        json!({ "jsonrpc": "2.0", "id": 5, "method": "chat.cancel", "params": { "thread_id": "x" } }),
    )
    .await;
    let response = next_json(&mut ws).await;
    assert_eq!(response["id"], 5);
}

/// Pesan JSON valid dengan ukuran tepat `size` byte.
fn padded_request(size: usize) -> String {
    let skeleton = json!({ "jsonrpc": "2.0", "id": 1, "method": "pad", "params": { "p": "" } });
    let base = skeleton.to_string().len();
    let padding = "x".repeat(size - base);
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "pad", "params": { "p": padding } })
        .to_string();
    assert_eq!(request.len(), size);
    request
}

#[tokio::test]
async fn invalid_json_returns_parse_error_with_null_id() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let mut ws = connect_ok(addr).await;

    send_raw(&mut ws, "{not json").await;
    let response = next_json(&mut ws).await;
    assert_eq!(response["error"]["code"], ERR_PARSE);
    assert_eq!(response["id"], Value::Null);
}

#[tokio::test]
async fn invalid_envelopes_return_invalid_request() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let mut ws = connect_ok(addr).await;

    // Batch array tidak didukung.
    send_raw(&mut ws, "[{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"x\"}]").await;
    let response = next_json(&mut ws).await;
    assert_eq!(response["error"]["code"], ERR_INVALID_REQUEST);
    assert_eq!(response["id"], Value::Null);

    // Versi jsonrpc salah.
    send_json(&mut ws, json!({ "jsonrpc": "1.0", "id": 2, "method": "x" })).await;
    let response = next_json(&mut ws).await;
    assert_eq!(response["id"], 2);
    assert_eq!(response["error"]["code"], ERR_INVALID_REQUEST);

    // Pesan tanpa id adalah notification: tidak ada balasan. Permintaan berikutnya tetap dijawab.
    send_json(
        &mut ws,
        json!({ "jsonrpc": "2.0", "method": "chat.cancel", "params": {} }),
    )
    .await;
    send_json(&mut ws, json!({ "jsonrpc": "2.0", "id": 3, "method": "x" })).await;
    let response = next_json(&mut ws).await;
    assert_eq!(response["id"], 3);
    assert_eq!(response["error"]["code"], ERR_METHOD_NOT_FOUND);
}

#[tokio::test]
async fn message_at_size_limit_is_accepted() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let mut ws = connect_ok(addr).await;

    send_raw(&mut ws, &padded_request(MAX_MESSAGE_BYTES)).await;
    let response = next_json(&mut ws).await;
    assert_eq!(response["id"], 1);
    assert_eq!(response["error"]["code"], ERR_METHOD_NOT_FOUND);
}

#[tokio::test]
async fn message_over_size_limit_is_rejected() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let mut ws = connect_ok(addr).await;

    send_raw(&mut ws, &padded_request(MAX_MESSAGE_BYTES + 1)).await;
    // Server menutup koneksi tanpa membalas. Frame teks apa pun berarti pesan lolos batas.
    let outcome = timeout(WAIT, ws.next())
        .await
        .expect("server did not react in time");
    match outcome {
        None | Some(Err(_)) => {}
        Some(Ok(ClientMessage::Close(_))) => {}
        Some(Ok(other)) => panic!("oversized message was answered: {other:?}"),
    }
}

#[tokio::test]
async fn client_reconnects_with_backoff_then_resumes_and_resends_pending() {
    let addr = spawn_server(app(Duration::from_millis(20))).await;
    let text = (1..=10)
        .map(|i| format!("b{i}"))
        .collect::<Vec<_>>()
        .join(" ");

    // Koneksi pertama putus setelah tiga delta. Response chat.send belum diterima.
    let mut a = connect_ok(addr).await;
    send_json(&mut a, chat_send(1, "backoff-t", "m-backoff", &text)).await;
    let before = collect_until(&mut a, |m| of_method(m, "chat.delta").len() >= 3).await;
    assert_eq!(seqs(&of_method(&before, "chat.delta"))[..3], [1, 2, 3]);
    drop(a);

    // Dua percobaan pertama gagal (origin salah); percobaan ketiga berhasil. Jeda naik.
    let token = valid_token();
    let base = Duration::from_millis(1);
    let max = Duration::from_millis(10);
    let mut delays = Vec::new();
    let mut reconnected = None;
    for attempt in 0..5_u32 {
        let origin = if attempt < 2 {
            "https://evil.example.test"
        } else {
            ORIGIN
        };
        match connect(addr, Some(&token), Some(origin)).await {
            Ok(ws) => {
                reconnected = Some(ws);
                break;
            }
            Err(_) => {
                let delay = reconnect_delay(attempt, base, max, 0.5);
                delays.push(delay);
                tokio::time::sleep(delay).await;
            }
        }
    }
    let mut b = reconnected.expect("reconnect must succeed on the third attempt");
    assert_eq!(delays.len(), 2);
    assert!(delays[1] > delays[0], "backoff must grow between attempts");
    assert_eq!(next_json(&mut b).await["method"], "notification");

    // Resume dari seq 3, lalu kirim ulang chat.send dengan client_msg_id yang sama.
    send_json(
        &mut b,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "session.resume",
                "params": { "thread_id": "backoff-t", "last_seq": 3 } }),
    )
    .await;
    send_json(&mut b, chat_send(3, "backoff-t", "m-backoff", &text)).await;
    let seen = collect_until(&mut b, |m| {
        response_for(m, 2).is_some()
            && response_for(m, 3).is_some()
            && of_method(m, "chat.done").len() == 1
    })
    .await;

    let events: Vec<Value> = seen
        .iter()
        .filter(|m| m["method"] == "chat.delta" || m["method"] == "chat.done")
        .cloned()
        .collect();
    assert_eq!(seqs(&events), (4..=11).collect::<Vec<u64>>());
    assert_eq!(response_for(&seen, 3).unwrap()["result"]["duplicate"], true);
}

#[test]
fn forwarder_reports_resync_when_subscriber_lags_behind_live_buffer() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let logs = Arc::new(Logs::new(Limits::default()));
        let live = logs.with_thread("lag-t", |log| log.subscribe());
        // Lebih dari kapasitas siaran (1024) sebelum penerima membaca: penerima tertinggal.
        logs.with_thread("lag-t", |log| {
            for i in 0..1100_u64 {
                log.publish(Limits::default(), |seq| {
                    event(
                        "chat.delta",
                        json!({ "thread_id": "lag-t", "seq": seq, "client_msg_id": "c", "delta": format!("{i}") }),
                    )
                });
            }
        });

        let (out_tx, mut out_rx) = mpsc::channel(OUTBOUND_CAPACITY);
        let _handle = spawn_forwarder(live, out_tx, Arc::clone(&logs), "lag-t".to_owned());
        match timeout(WAIT, out_rx.recv()).await.expect("timed out").expect("closed") {
            Outbound::Text(line) => {
                let value: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(value["method"], "session.resync_required");
                assert_eq!(value["params"]["last_seq"], 1100);
            }
            Outbound::Ping => panic!("unexpected ping"),
        }
    });
}

#[test]
fn reconnect_delay_grows_exponentially_with_jitter_and_cap() {
    let base = Duration::from_millis(100);
    let max = Duration::from_secs(2);
    // Jitter 1.0 memberi jeda penuh; 0.0 memberi setengahnya.
    assert_eq!(
        reconnect_delay(0, base, max, 1.0),
        Duration::from_millis(100)
    );
    assert_eq!(
        reconnect_delay(0, base, max, 0.0),
        Duration::from_millis(50)
    );
    assert_eq!(
        reconnect_delay(3, base, max, 1.0),
        Duration::from_millis(800)
    );
    // Dibatasi `max` untuk percobaan yang banyak, dan jitter di luar rentang di-clamp.
    assert_eq!(reconnect_delay(20, base, max, 1.0), max);
    assert_eq!(reconnect_delay(20, base, max, 7.0), max);
    assert_eq!(
        reconnect_delay(0, base, max, -3.0),
        Duration::from_millis(50)
    );
}

/// Sumber balasan palsu untuk tes: selalu menjawab `text` atau gagal dengan `error`.
struct FixedReply(Result<String, String>);

impl ChatReply for FixedReply {
    fn reply(&self, _prompt: &str) -> Result<String, String> {
        self.0.clone()
    }
}

#[tokio::test]
async fn chat_streams_the_model_reply_instead_of_echoing_the_prompt() {
    let reply = Arc::new(FixedReply(Ok("jawaban dari model".to_owned())));
    let addr = spawn_server(app(Duration::from_millis(5)).with_reply(reply)).await;
    let mut ws = connect_ok(addr).await;

    send_json(&mut ws, chat_send(1, "thread-m", "mm", "pertanyaan user")).await;
    let seen = collect_until(&mut ws, |m| {
        response_for(m, 1).is_some() && of_method(m, "chat.done").len() == 1
    })
    .await;

    let response = response_for(&seen, 1).unwrap();
    assert_eq!(response["result"]["text"], "jawaban dari model");
    let done = of_method(&seen, "chat.done");
    assert_eq!(done[0]["params"]["text"], "jawaban dari model");
    assert!(!seen
        .iter()
        .any(|m| m.to_string().contains("pertanyaan user")));
}

#[tokio::test]
async fn chat_reply_failure_returns_a_fixed_error_without_provider_details() {
    let reply = Arc::new(FixedReply(Err(
        "kunci sk-secret ditolak di https://internal.example".to_owned(),
    )));
    let addr = spawn_server(app(Duration::from_millis(5)).with_reply(reply)).await;
    let mut ws = connect_ok(addr).await;

    send_json(&mut ws, chat_send(2, "thread-f", "mf", "halo")).await;
    let seen = collect_until(&mut ws, |m| response_for(m, 2).is_some()).await;

    let response = response_for(&seen, 2).unwrap();
    assert_eq!(response["error"]["code"], ERR_MODEL_REPLY);
    let body = response.to_string();
    assert!(!body.contains("sk-secret"), "key leaked: {body}");
    assert!(
        !body.contains("internal.example"),
        "endpoint leaked: {body}"
    );
    assert!(of_method(&seen, "chat.done").is_empty());
}

/// Model yang meminta persetujuan sebelum "menulis", lalu menjawab sesuai keputusan pengguna.
struct ApprovalReply;

impl ChatReply for ApprovalReply {
    fn reply(&self, _prompt: &str) -> Result<String, String> {
        Ok("tanpa persetujuan".to_owned())
    }

    fn reply_with_events(
        &self,
        _prompt: &str,
        _options: &ReplyOptions,
        emit: &mut dyn FnMut(&str, Value),
        approve: &mut dyn FnMut(Value) -> bool,
    ) -> Result<String, String> {
        let request =
            json!({ "call_id": "c1", "name": "write_file", "input": { "path": "a.txt" } });
        emit("chat.tool_call", request.clone());
        let allowed = approve(request);
        Ok(if allowed { "ditulis" } else { "ditolak" }.to_owned())
    }
}

async fn approval_id_of(ws: &mut Client, thread: &str) -> String {
    let seen = collect_until(ws, |m| !of_method(m, "chat.approval_request").is_empty()).await;
    let request = of_method(&seen, "chat.approval_request");
    assert_eq!(request[0]["params"]["thread_id"], thread);
    request[0]["params"]["approval_id"]
        .as_str()
        .expect("approval_id")
        .to_owned()
}

fn approve_line(id: u64, thread: &str, approval_id: &str, approved: bool) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "chat.approve",
        "params": { "thread_id": thread, "approval_id": approval_id, "approved": approved }
    })
}

#[tokio::test]
async fn approval_waits_for_the_user_and_an_approved_tool_runs() {
    let addr =
        spawn_server(app(Duration::from_millis(5)).with_reply(Arc::new(ApprovalReply))).await;
    let mut ws = connect_ok(addr).await;
    send_json(&mut ws, chat_send(1, "thread-a", "ma", "tulis a")).await;
    let approval_id = approval_id_of(&mut ws, "thread-a").await;

    send_json(&mut ws, approve_line(2, "thread-a", &approval_id, true)).await;
    let seen = collect_until(&mut ws, |m| {
        response_for(m, 2).is_some() && of_method(m, "chat.done").len() == 1
    })
    .await;
    assert_eq!(response_for(&seen, 2).unwrap()["result"]["decided"], true);
    assert_eq!(
        of_method(&seen, "chat.done")[0]["params"]["text"],
        "ditulis"
    );
}

#[tokio::test]
async fn a_denied_tool_is_reported_to_the_model_as_denied() {
    let addr =
        spawn_server(app(Duration::from_millis(5)).with_reply(Arc::new(ApprovalReply))).await;
    let mut ws = connect_ok(addr).await;
    send_json(&mut ws, chat_send(1, "thread-d", "md", "tulis d")).await;
    let approval_id = approval_id_of(&mut ws, "thread-d").await;

    send_json(&mut ws, approve_line(2, "thread-d", &approval_id, false)).await;
    let seen = collect_until(&mut ws, |m| {
        response_for(m, 2).is_some() && of_method(m, "chat.done").len() == 1
    })
    .await;
    assert_eq!(
        of_method(&seen, "chat.done")[0]["params"]["text"],
        "ditolak"
    );
}

#[tokio::test]
async fn an_approval_from_another_thread_is_not_accepted() {
    let addr =
        spawn_server(app(Duration::from_millis(5)).with_reply(Arc::new(ApprovalReply))).await;
    let mut ws = connect_ok(addr).await;
    send_json(&mut ws, chat_send(1, "thread-x", "mx", "tulis x")).await;
    let approval_id = approval_id_of(&mut ws, "thread-x").await;

    // Wrong thread: refused, and the request stays open for the right thread.
    send_json(&mut ws, approve_line(2, "thread-lain", &approval_id, true)).await;
    let seen = collect_until(&mut ws, |m| response_for(m, 2).is_some()).await;
    assert_eq!(response_for(&seen, 2).unwrap()["result"]["decided"], false);

    send_json(&mut ws, approve_line(3, "thread-x", &approval_id, true)).await;
    let seen = collect_until(&mut ws, |m| {
        response_for(m, 3).is_some() && of_method(m, "chat.done").len() == 1
    })
    .await;
    assert_eq!(response_for(&seen, 3).unwrap()["result"]["decided"], true);
    assert_eq!(
        of_method(&seen, "chat.done")[0]["params"]["text"],
        "ditulis"
    );
}

#[tokio::test]
async fn approve_without_its_parameters_is_an_invalid_params_error() {
    let addr = spawn_server(app(Duration::from_millis(5))).await;
    let mut ws = connect_ok(addr).await;
    send_json(&mut ws, json!({ "jsonrpc": "2.0", "id": 9, "method": "chat.approve", "params": { "thread_id": "t" } })).await;
    let seen = collect_until(&mut ws, |m| response_for(m, 9).is_some()).await;
    assert_eq!(
        response_for(&seen, 9).unwrap()["error"]["code"],
        ERR_INVALID_PARAMS
    );
}

/// Model yang menjalankan terminal: mengirim beberapa baris keluaran sebelum jawaban akhir.
struct TerminalReply;

impl ChatReply for TerminalReply {
    fn reply(&self, _prompt: &str) -> Result<String, String> {
        Ok("tanpa terminal".to_owned())
    }

    fn reply_with_events(
        &self,
        _prompt: &str,
        _options: &ReplyOptions,
        emit: &mut dyn FnMut(&str, Value),
        approve: &mut dyn FnMut(Value) -> bool,
    ) -> Result<String, String> {
        let request =
            json!({ "call_id": "tm1", "name": "terminal", "input": { "command": "dir" } });
        emit("chat.tool_call", request.clone());
        if !approve(request) {
            return Ok("ditolak".to_owned());
        }
        emit(
            "chat.terminal_output",
            json!({ "call_id": "tm1", "line": "baris satu" }),
        );
        emit(
            "chat.terminal_output",
            json!({ "call_id": "tm1", "line": "baris dua" }),
        );
        Ok("selesai".to_owned())
    }
}

#[tokio::test]
async fn terminal_output_streams_to_the_client_before_the_answer() {
    let addr =
        spawn_server(app(Duration::from_millis(5)).with_reply(Arc::new(TerminalReply))).await;
    let mut ws = connect_ok(addr).await;
    send_json(&mut ws, chat_send(1, "thread-t", "mt", "jalankan")).await;
    let approval_id = approval_id_of(&mut ws, "thread-t").await;
    send_json(&mut ws, approve_line(2, "thread-t", &approval_id, true)).await;

    let seen = collect_until(&mut ws, |m| of_method(m, "chat.done").len() == 1).await;
    let terminal = of_method(&seen, "chat.terminal_output");
    let lines: Vec<&str> = terminal
        .iter()
        .filter_map(|m| m["params"]["line"].as_str())
        .collect();
    assert_eq!(lines, vec!["baris satu", "baris dua"]);
    assert_eq!(
        of_method(&seen, "chat.done")[0]["params"]["text"],
        "selesai"
    );
}

#[test]
fn reply_options_are_optional_and_checked() {
    let none = parse_reply_options(&json!({ "thread_id": "t" })).expect("no options");
    assert_eq!(none, ReplyOptions::default());

    let both =
        parse_reply_options(&json!({ "model": "  claude-x  ", "thinking": true })).expect("valid");
    assert_eq!(both.model.as_deref(), Some("claude-x"), "model is trimmed");
    assert_eq!(
        both.thinking,
        Some(Thinking::Medium),
        "boolean true means medium"
    );

    let null_model =
        parse_reply_options(&json!({ "model": null, "thinking": false })).expect("null is absent");
    assert_eq!(
        null_model,
        ReplyOptions {
            model: None,
            thinking: Some(Thinking::Off)
        }
    );
    let levels = parse_reply_options(&json!({ "thinking": "High" })).expect("level");
    assert_eq!(
        levels.thinking,
        Some(Thinking::High),
        "level names are case-insensitive"
    );
    assert_eq!(Thinking::parse("med"), Some(Thinking::Medium));
    assert!(
        parse_reply_options(&json!({ "thinking": "extreme" })).is_err(),
        "unknown level"
    );

    assert!(
        parse_reply_options(&json!({ "model": "   " })).is_err(),
        "blank model"
    );
    assert!(
        parse_reply_options(&json!({ "model": "a
b" }))
        .is_err(),
        "control character"
    );
    assert!(
        parse_reply_options(&json!({ "model": "x".repeat(129) })).is_err(),
        "too long"
    );
    assert!(
        parse_reply_options(&json!({ "model": 3 })).is_err(),
        "not a string"
    );
    assert!(
        parse_reply_options(&json!({ "thinking": "yes" })).is_err(),
        "not a boolean"
    );
}

/// Penyimpanan thread palsu di memori untuk tes protokol.
#[derive(Default)]
struct MemoryBook {
    rows: std::sync::Mutex<Vec<(String, String, String)>>,
}

impl ThreadBook for MemoryBook {
    fn record(&self, thread_id: &str, role: &str, text: &str) -> Result<(), String> {
        self.rows
            .lock()
            .unwrap()
            .push((thread_id.to_owned(), role.to_owned(), text.to_owned()));
        Ok(())
    }

    fn list(&self, _limit: usize) -> Result<Value, String> {
        let rows = self.rows.lock().unwrap();
        let mut ids: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
        ids.sort();
        ids.dedup();
        Ok(json!({ "threads": ids }))
    }

    fn get(&self, thread_id: &str) -> Result<Value, String> {
        let rows = self.rows.lock().unwrap();
        let messages: Vec<Value> = rows
            .iter()
            .filter(|r| r.0 == thread_id)
            .map(|r| json!({ "role": r.1, "text": r.2 }))
            .collect();
        Ok(json!({ "id": thread_id, "messages": messages }))
    }

    fn search(&self, query: &str, _limit: usize) -> Result<Value, String> {
        let rows = self.rows.lock().unwrap();
        let mut ids: Vec<String> = rows
            .iter()
            .filter(|r| r.2.to_lowercase().contains(&query.to_lowercase()))
            .map(|r| r.0.clone())
            .collect();
        ids.sort();
        ids.dedup();
        Ok(json!({ "threads": ids }))
    }

    fn delete(&self, thread_id: &str) -> Result<Value, String> {
        let mut rows = self.rows.lock().unwrap();
        let before = rows.len();
        rows.retain(|r| r.0 != thread_id);
        Ok(json!({ "deleted": rows.len() != before }))
    }
}

#[tokio::test]
async fn chat_records_the_prompt_and_the_model_answer_in_the_thread_store() {
    let book = Arc::new(MemoryBook::default());
    let reply = Arc::new(FixedReply(Ok("jawaban tersimpan".to_owned())));
    let addr = spawn_server(
        app(Duration::from_millis(5))
            .with_reply(reply)
            .with_threads(book.clone()),
    )
    .await;
    let mut ws = connect_ok(addr).await;

    send_json(&mut ws, chat_send(1, "thread-r", "m1", "pertanyaan simpan")).await;
    let seen = collect_until(&mut ws, |m| response_for(m, 1).is_some()).await;
    assert!(response_for(&seen, 1).is_some());

    let rows = book.rows.lock().unwrap().clone();
    assert_eq!(
        rows,
        vec![
            (
                "thread-r".to_owned(),
                "user".to_owned(),
                "pertanyaan simpan".to_owned()
            ),
            (
                "thread-r".to_owned(),
                "assistant".to_owned(),
                "jawaban tersimpan".to_owned()
            ),
        ]
    );
}

#[tokio::test]
async fn thread_rpc_lists_searches_reads_and_deletes_from_the_store() {
    let book = Arc::new(MemoryBook::default());
    book.record("t1", "user", "cari Jakarta").unwrap();
    book.record("t2", "user", "lain").unwrap();
    let addr = spawn_server(app(Duration::from_millis(5)).with_threads(book.clone())).await;
    let mut ws = connect_ok(addr).await;

    send_json(
        &mut ws,
        json!({"jsonrpc":"2.0","id":2,"method":"chat.threads.list","params":{}}),
    )
    .await;
    let seen = collect_until(&mut ws, |m| response_for(m, 2).is_some()).await;
    assert_eq!(
        response_for(&seen, 2).unwrap()["result"]["threads"],
        json!(["t1", "t2"])
    );

    send_json(
        &mut ws,
        json!({"jsonrpc":"2.0","id":3,"method":"chat.search","params":{"query":"jakarta"}}),
    )
    .await;
    let seen = collect_until(&mut ws, |m| response_for(m, 3).is_some()).await;
    assert_eq!(
        response_for(&seen, 3).unwrap()["result"]["threads"],
        json!(["t1"])
    );

    send_json(
        &mut ws,
        json!({"jsonrpc":"2.0","id":4,"method":"chat.thread.get","params":{"thread_id":"t1"}}),
    )
    .await;
    let seen = collect_until(&mut ws, |m| response_for(m, 4).is_some()).await;
    assert_eq!(
        response_for(&seen, 4).unwrap()["result"]["messages"][0]["text"],
        "cari Jakarta"
    );

    send_json(
        &mut ws,
        json!({"jsonrpc":"2.0","id":5,"method":"chat.thread.delete","params":{"thread_id":"t1"}}),
    )
    .await;
    let seen = collect_until(&mut ws, |m| response_for(m, 5).is_some()).await;
    assert_eq!(response_for(&seen, 5).unwrap()["result"]["deleted"], true);

    send_json(
        &mut ws,
        json!({"jsonrpc":"2.0","id":6,"method":"chat.threads.list","params":{}}),
    )
    .await;
    let seen = collect_until(&mut ws, |m| response_for(m, 6).is_some()).await;
    assert_eq!(
        response_for(&seen, 6).unwrap()["result"]["threads"],
        json!(["t2"])
    );

    send_json(
        &mut ws,
        json!({"jsonrpc":"2.0","id":7,"method":"chat.search","params":{}}),
    )
    .await;
    let seen = collect_until(&mut ws, |m| response_for(m, 7).is_some()).await;
    assert_eq!(
        response_for(&seen, 7).unwrap()["error"]["code"],
        ERR_INVALID_PARAMS,
        "missing query is rejected"
    );
}

#[tokio::test]
async fn thread_rpc_without_a_store_lists_nothing_and_refuses_reads() {
    let addr = spawn_server(app(Duration::from_millis(5))).await;
    let mut ws = connect_ok(addr).await;

    send_json(
        &mut ws,
        json!({"jsonrpc":"2.0","id":2,"method":"chat.threads.list","params":{}}),
    )
    .await;
    let seen = collect_until(&mut ws, |m| response_for(m, 2).is_some()).await;
    assert_eq!(
        response_for(&seen, 2).unwrap()["result"]["threads"],
        json!([])
    );

    send_json(
        &mut ws,
        json!({"jsonrpc":"2.0","id":3,"method":"chat.thread.get","params":{"thread_id":"t1"}}),
    )
    .await;
    let seen = collect_until(&mut ws, |m| response_for(m, 3).is_some()).await;
    assert_eq!(
        response_for(&seen, 3).unwrap()["error"]["code"],
        ERR_INVALID_REQUEST
    );
}

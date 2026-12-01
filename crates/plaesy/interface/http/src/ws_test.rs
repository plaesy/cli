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

/// Membaca frame sampai response untuk `id` datang. Notification di antaranya dikumpulkan.
async fn read_until_response(ws: &mut Client, id: &Value) -> (Vec<Value>, Value) {
    let mut notifications = Vec::new();
    loop {
        let message = next_json(ws).await;
        if message.get("method").is_some() {
            notifications.push(message);
        } else if message.get("id") == Some(id) {
            return (notifications, message);
        } else {
            panic!("unexpected message while waiting for id {id}: {message}");
        }
    }
}

/// Respons HTTP penolakan handshake. Gagal jika handshake justru berhasil.
async fn rejection(
    addr: SocketAddr,
    token: Option<&str>,
    origin: Option<&str>,
) -> tokio_tungstenite::tungstenite::http::Response<Option<Vec<u8>>> {
    match connect(addr, token, origin).await.map_err(|error| *error) {
        Err(WsError::Http(response)) => response,
        other => panic!("expected HTTP rejection before upgrade, got {other:?}"),
    }
}

#[tokio::test]
async fn handshake_without_token_is_rejected_with_401() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let response = rejection(addr, None, Some(ORIGIN)).await;
    assert_eq!(response.status(), 401);
    assert_eq!(response.headers()["www-authenticate"], "Bearer");
}

#[tokio::test]
async fn handshake_with_invalid_token_is_rejected_with_401() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let response = rejection(addr, Some("not-a-jwt"), Some(ORIGIN)).await;
    assert_eq!(response.status(), 401);
}

#[tokio::test]
async fn handshake_with_disallowed_origin_is_rejected_with_403() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let token = valid_token();
    let response = rejection(addr, Some(&token), Some("https://evil.example.test")).await;
    assert_eq!(response.status(), 403);
}

#[tokio::test]
async fn handshake_without_origin_is_rejected_with_403() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let token = valid_token();
    let response = rejection(addr, Some(&token), None).await;
    assert_eq!(response.status(), 403);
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

    // Id string dikembalikan apa adanya; method tidak dikenal memberi -32601.
    send_json(
        &mut ws,
        json!({ "jsonrpc": "2.0", "id": "abc", "method": "nope", "params": {} }),
    )
    .await;
    let (_, response) = read_until_response(&mut ws, &json!("abc")).await;
    assert_eq!(response["error"]["code"], ERR_METHOD_NOT_FOUND);

    // Id numerik; chat.cancel tanpa aliran aktif berhasil dengan cancelled=false.
    send_json(
        &mut ws,
        json!({ "jsonrpc": "2.0", "id": 7, "method": "chat.cancel", "params": { "thread_id": "t1" } }),
    )
    .await;
    let (_, response) = read_until_response(&mut ws, &json!(7)).await;
    assert_eq!(
        response["result"],
        json!({ "thread_id": "t1", "cancelled": false })
    );

    // Params tidak lengkap memberi -32602.
    send_json(
        &mut ws,
        json!({ "jsonrpc": "2.0", "id": 8, "method": "chat.send", "params": { "thread_id": "t1" } }),
    )
    .await;
    let (_, response) = read_until_response(&mut ws, &json!(8)).await;
    assert_eq!(response["error"]["code"], ERR_INVALID_PARAMS);
}

#[tokio::test]
async fn chat_send_streams_deltas_before_final_response() {
    let addr = spawn_server(app(Duration::from_millis(5))).await;
    let mut ws = connect_ok(addr).await;

    send_json(
        &mut ws,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "chat.send",
            "params": { "thread_id": "thread-a", "text": "alpha beta  gamma" }
        }),
    )
    .await;
    let (deltas, response) = read_until_response(&mut ws, &json!(1)).await;

    assert_eq!(response["result"]["thread_id"], "thread-a");
    assert_eq!(response["result"]["text"], "alpha beta gamma");

    let mut joined = String::new();
    for delta in &deltas {
        assert_eq!(delta["method"], "chat.delta");
        assert!(delta.get("id").is_none());
        assert_eq!(delta["params"]["request_id"], 1);
        assert_eq!(delta["params"]["thread_id"], "thread-a");
        joined.push_str(delta["params"]["delta"].as_str().unwrap());
    }
    assert_eq!(deltas.len(), 3, "one delta per word");
    assert_eq!(joined, "alpha beta gamma");
}

#[tokio::test]
async fn chat_cancel_stops_stream_and_fails_pending_send() {
    let addr = spawn_server(app(Duration::from_millis(10))).await;
    let mut ws = connect_ok(addr).await;

    let text = (0..60)
        .map(|i| format!("w{i}"))
        .collect::<Vec<_>>()
        .join(" ");
    send_json(
        &mut ws,
        json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "chat.send",
            "params": { "thread_id": "thread-b", "text": text }
        }),
    )
    .await;

    // Tunggu delta pertama agar pembatalan pasti terjadi di tengah aliran.
    let first = next_json(&mut ws).await;
    assert_eq!(first["method"], "chat.delta");
    let mut deltas = 1;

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

    // Response cancel dan galat -32800 untuk send bisa datang dalam urutan apa pun.
    let mut cancel_result = None;
    let mut send_error = None;
    while cancel_result.is_none() || send_error.is_none() {
        let message = next_json(&mut ws).await;
        match message.get("method").and_then(Value::as_str) {
            Some("chat.delta") => {
                assert!(send_error.is_none(), "delta arrived after cancellation");
                deltas += 1;
            }
            Some(other) => panic!("unexpected notification {other}"),
            None => match message["id"].as_i64() {
                Some(11) => cancel_result = Some(message),
                Some(10) => send_error = Some(message),
                _ => panic!("unexpected response {message}"),
            },
        }
    }
    let cancel_result = cancel_result.unwrap();
    let send_error = send_error.unwrap();
    assert_eq!(cancel_result["result"]["cancelled"], true);
    assert_eq!(send_error["error"]["code"], ERR_CANCELLED);
    assert!(deltas < 60, "stream must stop before all words are sent");
}

#[tokio::test]
async fn second_send_on_busy_thread_is_rejected() {
    let addr = spawn_server(app(Duration::from_millis(50))).await;
    let mut ws = connect_ok(addr).await;

    for id in [20, 21] {
        send_json(
            &mut ws,
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "chat.send",
                "params": { "thread_id": "busy", "text": "one two three" }
            }),
        )
        .await;
    }
    // Permintaan kedua diproses setelah yang pertama terdaftar, jadi galat busy pasti.
    let (_, busy) = read_until_response(&mut ws, &json!(21)).await;
    assert_eq!(busy["error"]["code"], ERR_THREAD_BUSY);
    let (_, first) = read_until_response(&mut ws, &json!(20)).await;
    assert_eq!(first["result"]["text"], "one two three");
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
    let (_, response) = read_until_response(&mut ws, &json!(2)).await;
    assert_eq!(response["error"]["code"], ERR_INVALID_REQUEST);

    // Pesan tanpa id adalah notification: tidak ada balasan. Permintaan berikutnya tetap dijawab.
    send_json(
        &mut ws,
        json!({ "jsonrpc": "2.0", "method": "chat.cancel", "params": {} }),
    )
    .await;
    send_json(&mut ws, json!({ "jsonrpc": "2.0", "id": 3, "method": "x" })).await;
    let (_, response) = read_until_response(&mut ws, &json!(3)).await;
    assert_eq!(response["error"]["code"], ERR_METHOD_NOT_FOUND);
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
async fn message_at_size_limit_is_accepted() {
    let addr = spawn_server(app(Duration::ZERO)).await;
    let mut ws = connect_ok(addr).await;

    send_raw(&mut ws, &padded_request(MAX_MESSAGE_BYTES)).await;
    let (_, response) = read_until_response(&mut ws, &json!(1)).await;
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

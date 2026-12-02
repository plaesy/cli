//! Layar chat web (JSON-RPC 2.0 di `/v1/ws`). Build dengan `--example chat --features web`.
//! Alamat server diatur saat build lewat `PLAESY_CHAT_WS_URL`.
fn main() {
    plaesy_interface_client::platform::web_chat::run();
}

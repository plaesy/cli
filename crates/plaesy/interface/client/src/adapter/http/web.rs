//! Transport HTTP async untuk klien web (fitur `web`): `fetch` lewat gloo-net.
//! Jalur ini terpisah dari [`Transport`] sinkron di `mod.rs` karena browser fetch async.

use gloo_net::http::Request as FetchRequest;
use serde_json::Value;
use std::fmt;

/// Galat transport fetch di browser.
#[derive(Debug, Clone, PartialEq)]
pub enum FetchError {
    Network(String),
    InvalidJson(String),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(msg) => write!(f, "jaringan: {msg}"),
            Self::InvalidJson(msg) => write!(f, "JSON tidak valid: {msg}"),
        }
    }
}

impl std::error::Error for FetchError {}

/// Mengirim GET permintaan dan mengembalikan body sebagai JSON.
///
/// # Errors
///
/// Galat jaringan atau body bukan JSON.
pub async fn get_json(url: &str) -> Result<Value, FetchError> {
    let resp = FetchRequest::get(url)
        .send()
        .await
        .map_err(|e| FetchError::Network(e.to_string()))?;
    let text = resp
        .text()
        .await
        .map_err(|e| FetchError::Network(e.to_string()))?;
    serde_json::from_str(&text).map_err(|e| FetchError::InvalidJson(e.to_string()))
}

/// Mengirim PUT permintaan dengan body JSON.
///
/// # Errors
///
/// Galat jaringan.
pub async fn put_json(url: &str, body: &Value) -> Result<u16, FetchError> {
    let resp = FetchRequest::put(url)
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .map_err(|e| FetchError::Network(e.to_string()))?
        .send()
        .await
        .map_err(|e| FetchError::Network(e.to_string()))?;
    Ok(resp.status())
}

/// Memeriksa apakah server tersedia dengan GET `/v1/health`.
pub async fn is_server_available(base_url: &str) -> bool {
    let url = format!("{}/v1/health", base_url.trim_end_matches('/'));
    get_json(&url).await.is_ok()
}

//! Transport HTTP async untuk klien web (fitur `web`): `fetch` lewat gloo-net.
//! Jalur ini terpisah dari [`Transport`] sinkron di `mod.rs` karena browser fetch async.

use gloo_net::http::Request as FetchRequest;
use serde_json::Value;
use std::fmt;

/// Galat transport fetch di browser.
#[derive(Debug, Clone, PartialEq)]
pub enum FetchError {
    Network(String),
    HttpStatus(u16),
    InvalidJson(String),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(msg) => write!(f, "jaringan: {msg}"),
            Self::HttpStatus(status) => write!(f, "HTTP status: {status}"),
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

/// Hasil validasi flow yang dikembalikan oleh API server.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
}

/// Sumber report validasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationSource {
    Server,
    LocalFallback,
}

/// Report validasi beserta sumbernya.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidationOutcome {
    pub report: ValidationReport,
    pub source: ValidationSource,
}

/// Reject non-success HTTP responses before decoding an API body.
pub(super) fn ensure_success_status(status: u16) -> Result<(), FetchError> {
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(FetchError::HttpStatus(status))
    }
}

/// Membaca kontrak response `/v1/validate`.
///
/// Endpoint mengirim `{ "ir": Value, "valid": bool, "errors": [string] }` dengan
/// status 200 untuk hasil valid maupun tidak valid. Hanya `valid` dan `errors` yang
/// digunakan oleh adapter ini.
pub fn decode_validation_report(value: &Value) -> Result<ValidationReport, FetchError> {
    let valid = value.get("valid").and_then(Value::as_bool).ok_or_else(|| {
        FetchError::InvalidJson("field valid tidak ada atau bukan boolean".into())
    })?;
    let errors = value
        .get("errors")
        .and_then(Value::as_array)
        .ok_or_else(|| FetchError::InvalidJson("field errors tidak ada atau bukan array".into()))?
        .iter()
        .map(|error| {
            error
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| FetchError::InvalidJson("elemen errors harus berupa string".into()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ValidationReport { valid, errors })
}

/// Resolve an optional build-time API base URL, accepting HTTP(S) only.
pub fn configured_api_base_url(value: Option<&str>) -> Option<String> {
    let value = value?.trim().trim_end_matches('/');
    let parsed = url::Url::parse(value).ok()?;
    let host = parsed.host()?;
    let valid_host = match host {
        url::Host::Ipv4(_) | url::Host::Ipv6(_) => true,
        url::Host::Domain(domain) => valid_http_host(domain),
    };
    if !matches!(parsed.scheme(), "http" | "https")
        || !valid_host
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || !matches!(parsed.path(), "" | "/")
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || value.chars().any(char::is_whitespace)
    {
        return None;
    }
    Some(parsed.origin().ascii_serialization())
}

fn valid_http_host(host: &str) -> bool {
    if host.parse::<std::net::IpAddr>().is_ok() || host.eq_ignore_ascii_case("localhost") {
        return true;
    }

    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}

/// Memakai hasil server jika body sesuai kontrak; selain itu panggil fallback lokal.
pub fn decode_or_fallback(
    response: Result<Value, FetchError>,
    fallback: impl FnOnce() -> ValidationReport,
) -> ValidationOutcome {
    match response.and_then(|value| decode_validation_report(&value)) {
        Ok(report) => ValidationOutcome {
            report,
            source: ValidationSource::Server,
        },
        Err(_) => ValidationOutcome {
            report: fallback(),
            source: ValidationSource::LocalFallback,
        },
    }
}

/// Membuat endpoint dan request validasi menggunakan route builder kanonis.
#[must_use]
pub fn validation_request_url(base_url: &str, document: Value) -> (String, super::Request) {
    let request = super::validate(document);
    let url = format!("{}{}", base_url.trim_end_matches('/'), request.path);
    (url, request)
}

/// Memvalidasi dokumen lewat `POST {base_url}/v1/validate` menggunakan route builder kanonis.
///
/// # Errors
///
/// Galat jaringan atau balasan bukan JSON dengan field `valid` boolean dan `errors` string array.
pub async fn validate_document(
    base_url: &str,
    document: &Value,
) -> Result<ValidationReport, FetchError> {
    let (url, request) = validation_request_url(base_url, document.clone());
    let body = request.body.unwrap_or(Value::Null);
    let value = post_json(&url, &body).await?;
    decode_validation_report(&value)
}

/// Mengirim POST JSON dan membaca balasan JSON meski HTTP status non-2xx.
///
/// Validation endpoint currently returns 200 for both valid and invalid reports;
/// malformed requests and infrastructure errors remain network/HTTP errors.
///
/// # Errors
///
/// Galat jaringan atau body bukan JSON.
pub async fn post_json(url: &str, body: &Value) -> Result<Value, FetchError> {
    let response = FetchRequest::post(url)
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .map_err(|error| FetchError::Network(error.to_string()))?
        .send()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    ensure_success_status(response.status())?;
    let text = response
        .text()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    serde_json::from_str(&text).map_err(|error| FetchError::InvalidJson(error.to_string()))
}

/// Memeriksa apakah server tersedia dengan GET `/v1/health`.
pub async fn is_server_available(base_url: &str) -> bool {
    let url = format!("{}/v1/health", base_url.trim_end_matches('/'));
    get_json(&url).await.is_ok()
}

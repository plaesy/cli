//! Sign-in OIDC dengan pola backend-for-frontend (BFF) same-origin. Server menjalankan
//! authorization code flow dengan PKCE (S256) sebagai klien confidential. Token tidak pernah
//! sampai ke browser: browser hanya memegang cookie sesi `HttpOnly; SameSite=Lax` (dan `Secure`
//! bila redirect URI memakai https) serta token CSRF yang dikirim lewat header [`CSRF_HEADER`].
//!
//! Status: kerangka. Issuer, client ID, client secret, dan authorization endpoint belum terisi
//! (UNKNOWN, menunggu pemilik). Pertukaran kode nyata lewat [`TokenEndpoint`] belum ada; tanpa
//! implementasinya login nyata tidak berfungsi. Tes memakai issuer uji dan kunci uji.
//!
//! Sesi disimpan di memori proses. Restart server atau instance kedua tidak mengenali sesi yang
//! sudah ada; ini batasan yang tercatat di plan.
//!
//! Rute: `GET /auth/login`, `GET /auth/callback`, `GET /auth/session`, `POST /auth/logout`.
//! Bila BFF tidak dikonfigurasi, semua rute ini menjawab `503 sign_in_not_configured`.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::{
    extract::{Query, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ring::rand::{SecureRandom, SystemRandom};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::auth::Verifier;
use crate::tenancy::TenancyApp;

/// Nama cookie sesi. Karena `HttpOnly`, JavaScript di browser tidak bisa membacanya.
pub const SESSION_COOKIE: &str = "plaesy_session";

/// Header yang membawa token CSRF pada permintaan tak-aman yang memakai cookie sesi.
pub const CSRF_HEADER: &str = "x-plaesy-csrf";

/// Batas waktu antara `/auth/login` dan `/auth/callback`. Satu state hanya bisa dipakai sekali.
pub const LOGIN_TTL: Duration = Duration::from_secs(300);

/// Batas atas masa berlaku sesi.
const SESSION_TTL_MAX: Duration = Duration::from_secs(24 * 60 * 60);

/// Konfigurasi BFF. Semua nilai wajib; tidak ada nilai bawaan yang diam-diam dipakai.
#[derive(Clone, PartialEq, Eq)]
pub struct BffConfig {
    issuer: String,
    client_id: String,
    client_secret: String,
    redirect_uri: String,
    authorization_endpoint: String,
    session_ttl: Duration,
}

impl fmt::Debug for BffConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Client secret sengaja tidak pernah ditampilkan, termasuk di log.
        f.debug_struct("BffConfig")
            .field("issuer", &self.issuer)
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("redirect_uri", &self.redirect_uri)
            .field("authorization_endpoint", &self.authorization_endpoint)
            .field("session_ttl", &self.session_ttl)
            .finish()
    }
}

impl BffConfig {
    /// Memeriksa semua nilai konfigurasi. Galat hanya menyebut nama nilai, tidak menyebut isinya.
    ///
    /// # Errors
    ///
    /// Bila salah satu nilai tidak memenuhi aturan di bawah.
    pub fn new(
        issuer: impl Into<String>,
        client_id: impl Into<String>,
        client_secret: impl Into<String>,
        redirect_uri: impl Into<String>,
        authorization_endpoint: impl Into<String>,
        session_ttl: Duration,
    ) -> Result<Self, String> {
        let config = Self {
            issuer: issuer.into(),
            client_id: client_id.into(),
            client_secret: client_secret.into(),
            redirect_uri: redirect_uri.into(),
            authorization_endpoint: authorization_endpoint.into(),
            session_ttl,
        };
        check_url("issuer", &config.issuer)?;
        check_url("authorization endpoint", &config.authorization_endpoint)?;
        check_url("redirect URI", &config.redirect_uri)?;
        if url_path(&config.redirect_uri).is_none_or(|path| path.len() <= 1) {
            return Err("redirect URI harus punya path, misalnya /auth/callback".to_owned());
        }
        if config.client_id.is_empty()
            || config.client_id.len() > 255
            || !config.client_id.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err("client ID harus 1 sampai 255 karakter ASCII tanpa spasi".to_owned());
        }
        if config.client_secret.len() < 16
            || config.client_secret.len() > 512
            || !config.client_secret.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err("client secret harus 16 sampai 512 karakter ASCII tanpa spasi".to_owned());
        }
        if config.session_ttl.is_zero() || config.session_ttl > SESSION_TTL_MAX {
            return Err("masa berlaku sesi harus lebih dari 0 dan paling lama 24 jam".to_owned());
        }
        Ok(config)
    }

    /// Cookie hanya diberi atribut `Secure` bila redirect URI memakai https.
    fn cookie_secure(&self) -> bool {
        self.redirect_uri.starts_with("https://")
    }
}

fn is_loopback(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// Bagian host dari authority; untuk IPv6 berbentuk `[...]`, termasuk tanda kurung.
fn host_of(authority: &str) -> &str {
    match authority.strip_prefix('[') {
        Some(inner) => inner
            .find(']')
            .map_or(authority, |end| &authority[..end + 2]),
        None => authority.split(':').next().unwrap_or(""),
    }
}

/// Path sebuah URL absolut, dimulai dari `/`. `None` bila tidak ada path.
fn url_path(value: &str) -> Option<&str> {
    let (_, rest) = value.split_once("://")?;
    rest.find('/').map(|at| &rest[at..])
}

/// URL absolut: `https`, atau `http` hanya untuk loopback. Tanpa user info, query, atau fragment.
fn check_url(name: &str, value: &str) -> Result<(), String> {
    if value.is_empty() || value.chars().any(char::is_whitespace) {
        return Err(format!("{name} harus URL tanpa spasi"));
    }
    if value.contains('#') || value.contains('?') {
        return Err(format!("{name} tidak boleh berisi query atau fragment"));
    }
    let (scheme, rest) = value
        .split_once("://")
        .ok_or_else(|| format!("{name} harus URL absolut"))?;
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return Err(format!("{name} harus punya host dan tanpa user info"));
    }
    match scheme {
        "https" => Ok(()),
        "http" if is_loopback(host_of(authority)) => Ok(()),
        _ => Err(format!("{name} harus https (http hanya untuk localhost)")),
    }
}

/// Pertukaran kode di token endpoint. Implementasi nyata (HTTP POST dengan autentikasi klien)
/// belum ada. Tes memakai implementasi palsu yang merekam `code_verifier` yang dikirim.
pub trait TokenEndpoint: Send + Sync {
    /// Menukar `code` dan `code_verifier` PKCE menjadi `id_token`.
    ///
    /// # Errors
    ///
    /// Pesan galat dari token endpoint atau jaringan. Pesan ini tidak dikirim ke browser.
    fn exchange_code(
        &self,
        code: &str,
        code_verifier: &str,
        redirect_uri: &str,
    ) -> Result<String, String>;
}

struct PendingLogin {
    verifier: String,
    nonce: String,
    created: Instant,
}

struct Session {
    user: String,
    csrf: String,
    expires: Instant,
}

/// Sesi yang baru dibuat setelah login berhasil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedSession {
    /// Nilai cookie sesi.
    pub id: String,
    /// Identitas (`sub`) dari ID token.
    pub user: String,
    /// Token CSRF untuk permintaan tak-aman dari halaman ini.
    pub csrf: String,
}

#[derive(Debug, PartialEq, Eq)]
enum LoginError {
    InvalidIdToken,
    Unavailable,
}

/// Keadaan BFF: konfigurasi, pertukaran kode, verifier ID token, login tertunda, dan sesi.
pub struct BffState {
    config: BffConfig,
    tokens: Arc<dyn TokenEndpoint>,
    id_verifier: Verifier,
    random: SystemRandom,
    pending: Mutex<HashMap<String, PendingLogin>>,
    sessions: Mutex<HashMap<String, Session>>,
}

impl BffState {
    /// Membuat keadaan BFF. `id_verifier` harus dibuat dengan issuer `config` dan audience berupa
    /// client ID, karena OIDC mewajibkan `aud` ID token sama dengan client ID.
    #[must_use]
    pub fn new(config: BffConfig, tokens: Arc<dyn TokenEndpoint>, id_verifier: Verifier) -> Self {
        Self {
            config,
            tokens,
            id_verifier,
            random: SystemRandom::new(),
            pending: Mutex::new(HashMap::new()),
            sessions: Mutex::new(HashMap::new()),
        }
    }

    fn random_token(&self) -> String {
        let mut bytes = [0u8; 32];
        self.random
            .fill(&mut bytes)
            .expect("SystemRandom tidak gagal pada platform yang didukung");
        URL_SAFE_NO_PAD.encode(bytes)
    }

    /// Mencatat login tertunda dan mengembalikan URL authorization endpoint. `None` bila penyimpanan
    /// tidak bisa dikunci.
    fn start_login(&self, now: Instant) -> Option<String> {
        let state = self.random_token();
        let nonce = self.random_token();
        let verifier = self.random_token();
        let digest = Sha256::digest(verifier.as_bytes());
        let challenge = URL_SAFE_NO_PAD.encode(digest.as_slice());
        {
            let mut pending = self.pending.lock().ok()?;
            pending.retain(|_, login| now.duration_since(login.created) < LOGIN_TTL);
            pending.insert(
                state.clone(),
                PendingLogin {
                    verifier,
                    nonce: nonce.clone(),
                    created: now,
                },
            );
        }
        let query = encode_query(&[
            ("response_type", "code"),
            ("client_id", &self.config.client_id),
            ("redirect_uri", &self.config.redirect_uri),
            ("scope", "openid"),
            ("state", &state),
            ("nonce", &nonce),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ]);
        let separator = if self.config.authorization_endpoint.contains('?') {
            '&'
        } else {
            '?'
        };
        Some(format!(
            "{}{separator}{query}",
            self.config.authorization_endpoint
        ))
    }

    /// Mengambil login tertunda dan menghapusnya. Hanya berhasil sekali, dan hanya dalam [`LOGIN_TTL`].
    fn take_pending(&self, state: &str, now: Instant) -> Option<PendingLogin> {
        let login = self.pending.lock().ok()?.remove(state)?;
        (now.duration_since(login.created) < LOGIN_TTL).then_some(login)
    }

    /// Memeriksa ID token (issuer, audience, kedaluwarsa, tanda tangan, dan `nonce`), lalu membuka
    /// sesi untuk `sub` yang diperiksa.
    fn complete_login(
        &self,
        nonce: &str,
        id_token: &str,
        now: Instant,
    ) -> Result<IssuedSession, LoginError> {
        let claims = self
            .id_verifier
            .verify_claims(id_token)
            .map_err(|_| LoginError::InvalidIdToken)?;
        if claims.get("nonce").and_then(Value::as_str) != Some(nonce) {
            return Err(LoginError::InvalidIdToken);
        }
        let user = claims
            .get("sub")
            .and_then(Value::as_str)
            .ok_or(LoginError::InvalidIdToken)?
            .to_owned();
        self.open_session(user, now)
    }

    fn open_session(&self, user: String, now: Instant) -> Result<IssuedSession, LoginError> {
        let id = self.random_token();
        let csrf = self.random_token();
        let mut sessions = self.sessions.lock().map_err(|_| LoginError::Unavailable)?;
        sessions.retain(|_, session| session.expires > now);
        sessions.insert(
            id.clone(),
            Session {
                user: user.clone(),
                csrf: csrf.clone(),
                expires: now + self.config.session_ttl,
            },
        );
        Ok(IssuedSession { id, user, csrf })
    }

    /// Identitas dan token CSRF untuk sesi yang masih berlaku. Sesi kedaluwarsa dihapus.
    #[must_use]
    pub fn session_for(&self, id: &str, now: Instant) -> Option<(String, String)> {
        let mut sessions = self.sessions.lock().ok()?;
        let expired = sessions.get(id)?.expires <= now;
        if expired {
            sessions.remove(id);
            return None;
        }
        sessions
            .get(id)
            .map(|session| (session.user.clone(), session.csrf.clone()))
    }

    /// Mencabut sesi di server. Mengembalikan `true` bila sesi ada dan berhasil dicabut.
    #[must_use]
    pub fn revoke(&self, id: &str) -> bool {
        self.sessions
            .lock()
            .ok()
            .and_then(|mut sessions| sessions.remove(id))
            .is_some()
    }
}

/// Membentuk query string dengan persen-encoding untuk semua karakter selain unreserved (RFC 3986).
fn encode_query(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", percent_encode(key), percent_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn percent_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Nilai `Authorization: Bearer <token>`, bila ada.
#[must_use]
pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

/// Nilai cookie sesi dari header `Cookie`, bila ada.
#[must_use]
pub fn session_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| {
            let (name, value) = pair.trim().split_once('=')?;
            (name == SESSION_COOKIE).then(|| value.to_owned())
        })
}

fn set_session_cookie(id: &str, ttl: Duration, secure: bool) -> HeaderValue {
    let mut value = format!(
        "{SESSION_COOKIE}={id}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}",
        ttl.as_secs()
    );
    if secure {
        value.push_str("; Secure");
    }
    HeaderValue::from_str(&value).expect("nilai cookie hanya berisi karakter ASCII")
}

fn clear_session_cookie(secure: bool) -> HeaderValue {
    let mut value = format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    if secure {
        value.push_str("; Secure");
    }
    HeaderValue::from_str(&value).expect("nilai cookie hanya berisi karakter ASCII")
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn unavailable() -> Response {
    error(StatusCode::SERVICE_UNAVAILABLE, "sign_in_not_configured")
}

/// Rute BFF. Digabung ke router tenancy, yang menyediakan [`TenancyApp`] sebagai state.
pub fn routes() -> Router<TenancyApp> {
    Router::new()
        .route("/auth/login", get(login))
        .route("/auth/callback", get(callback))
        .route("/auth/session", get(session))
        .route("/auth/logout", post(logout))
}

async fn login(State(app): State<TenancyApp>) -> Response {
    let Some(bff) = app.bff.as_ref() else {
        return unavailable();
    };
    match bff.start_login(Instant::now()) {
        Some(location) => (StatusCode::FOUND, [(header::LOCATION, location)]).into_response(),
        None => error(StatusCode::SERVICE_UNAVAILABLE, "login_unavailable"),
    }
}

#[derive(Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

async fn callback(State(app): State<TenancyApp>, Query(query): Query<CallbackQuery>) -> Response {
    let Some(bff) = app.bff.clone() else {
        return unavailable();
    };
    // Pesan galat dari IdP tidak dipantulkan ke browser.
    if query.error.is_some() {
        return error(StatusCode::BAD_REQUEST, "authorization_denied");
    }
    let (Some(code), Some(state)) = (query.code, query.state) else {
        return error(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let Some(pending) = bff.take_pending(&state, Instant::now()) else {
        return error(StatusCode::BAD_REQUEST, "invalid_state");
    };
    let tokens = bff.tokens.clone();
    let verifier = pending.verifier.clone();
    let redirect_uri = bff.config.redirect_uri.clone();
    let exchanged =
        tokio::task::spawn_blocking(move || tokens.exchange_code(&code, &verifier, &redirect_uri))
            .await;
    let id_token = match exchanged {
        Ok(Ok(token)) => token,
        _ => return error(StatusCode::BAD_GATEWAY, "token_exchange_failed"),
    };
    match bff.complete_login(&pending.nonce, &id_token, Instant::now()) {
        Ok(issued) => {
            let mut response = (StatusCode::FOUND, [(header::LOCATION, "/")]).into_response();
            response.headers_mut().append(
                header::SET_COOKIE,
                set_session_cookie(
                    &issued.id,
                    bff.config.session_ttl,
                    bff.config.cookie_secure(),
                ),
            );
            response
        }
        Err(LoginError::InvalidIdToken) => error(StatusCode::UNAUTHORIZED, "invalid_id_token"),
        Err(LoginError::Unavailable) => error(StatusCode::SERVICE_UNAVAILABLE, "login_unavailable"),
    }
}

async fn session(State(app): State<TenancyApp>, headers: HeaderMap) -> Response {
    let Some(bff) = app.bff.as_ref() else {
        return unavailable();
    };
    match session_cookie(&headers).and_then(|id| bff.session_for(&id, Instant::now())) {
        Some((user, csrf)) => Json(json!({ "user": user, "csrf": csrf })).into_response(),
        None => error(StatusCode::UNAUTHORIZED, "unauthorized"),
    }
}

async fn logout(State(app): State<TenancyApp>, headers: HeaderMap) -> Response {
    let Some(bff) = app.bff.as_ref() else {
        return unavailable();
    };
    // Permintaan tak-aman dengan cookie sudah diperiksa CSRF-nya oleh `csrf_guard`.
    let Some(id) = session_cookie(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    };
    if !bff.revoke(&id) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().append(
        header::SET_COOKIE,
        clear_session_cookie(bff.config.cookie_secure()),
    );
    response
}

/// Menolak permintaan tak-aman yang memakai cookie sesi tanpa token CSRF yang benar. Permintaan
/// dengan bearer token, permintaan aman (GET, HEAD, OPTIONS), dan permintaan tanpa sesi valid
/// diteruskan apa adanya; autentikasi tetap dilakukan handler.
pub async fn csrf_guard(State(app): State<TenancyApp>, request: Request, next: Next) -> Response {
    let safe = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    if safe || bearer(request.headers()).is_some() {
        return next.run(request).await;
    }
    let Some(bff) = app.bff.as_ref() else {
        return next.run(request).await;
    };
    let Some(id) = session_cookie(request.headers()) else {
        return next.run(request).await;
    };
    let Some((_, csrf)) = bff.session_for(&id, Instant::now()) else {
        return next.run(request).await;
    };
    let presented = request
        .headers()
        .get(CSRF_HEADER)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let allowed = constant_time_eq(presented.as_bytes(), csrf.as_bytes());
    if allowed {
        next.run(request).await
    } else {
        error(StatusCode::FORBIDDEN, "csrf_failed")
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
#[path = "bff_test.rs"]
mod bff_test;

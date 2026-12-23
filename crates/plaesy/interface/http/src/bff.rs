//! Sign-in OIDC dengan pola backend-for-frontend (BFF) same-origin. Server menjalankan
//! authorization code flow dengan PKCE (S256) sebagai klien confidential. Token tidak pernah
//! sampai ke browser: browser hanya memegang cookie sesi `__Host-plaesy_session` (`HttpOnly`,
//! `Secure`, `SameSite=Strict`, `Path=/`, tanpa `Domain`) serta token CSRF yang dikirim lewat
//! header [`CSRF_HEADER`] untuk permintaan yang mengubah data. Token disimpan di server, di dalam
//! sesi.
//!
//! Modul ini memuat logika murni: pemeriksaan pengaturan, parsing discovery dan respons token,
//! pemeriksaan ID token, dan sesi. Pemanggilan HTTP (discovery, JWKS, token endpoint) dilakukan
//! oleh lapisan CLI lewat [`TokenEndpoint`] dan [`Verifier::with_source`].
//!
//! Yang belum diputuskan dan tetap pekerjaan lanjutan: penerusan token dari BFF ke API, dan
//! mapping audience di Keycloak. Token akses disimpan tetapi belum dipakai.
//!
//! Sesi disimpan di memori proses. Restart server atau instance kedua tidak mengenali sesi yang
//! sudah ada.
//!
//! Rute: `GET /auth/login`, `GET /auth/callback`, `GET /auth/session`, `POST /auth/logout`.
//! Bila pengaturan tidak lengkap atau tidak valid, rute ini menjawab `503` dan menyebut nama
//! pengaturan yang kurang.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::{
    body::{to_bytes, Body},
    extract::{Path, Query, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{any, get, post},
    Json, Router,
};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use ring::rand::{SecureRandom, SystemRandom};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

use crate::auth::Verifier;
use crate::tenancy::TenancyApp;

/// Nama cookie sesi. Prefiks `__Host-` mewajibkan `Secure`, `Path=/`, dan tanpa `Domain`, sehingga
/// cookie hanya terikat pada host ini. `HttpOnly` membuat JavaScript tidak bisa membacanya.
pub const SESSION_COOKIE: &str = "__Host-plaesy_session";

/// Header yang membawa token CSRF pada permintaan tak-aman yang memakai cookie sesi.
pub const CSRF_HEADER: &str = "x-plaesy-csrf";

/// Batas waktu antara `/auth/login` dan `/auth/callback`. Satu state hanya bisa dipakai sekali.
pub const LOGIN_TTL: Duration = Duration::from_secs(300);

/// Batas atas masa berlaku sesi.
const SESSION_TTL_MAX: Duration = Duration::from_secs(24 * 60 * 60);

/// Masa berlaku sesi bila `PLAESY_OIDC_SESSION_TTL_SECS` tidak diisi. Ini asumsi sementara; belum
/// ditetapkan pemilik.
pub const DEFAULT_SESSION_TTL: Duration = Duration::from_secs(8 * 60 * 60);

/// Nama pengaturan sign-in. Dibaca dari lingkungan saat startup.
pub const SETTING_ISSUER: &str = "PLAESY_OIDC_ISSUER";
pub const SETTING_CLIENT_ID: &str = "PLAESY_OIDC_CLIENT_ID";
pub const SETTING_CLIENT_SECRET: &str = "PLAESY_OIDC_CLIENT_SECRET";
pub const SETTING_CLIENT_SECRET_FILE: &str = "PLAESY_OIDC_CLIENT_SECRET_FILE";
pub const SETTING_REDIRECT_URI: &str = "PLAESY_OIDC_REDIRECT_URI";
pub const SETTING_AUDIENCE: &str = "PLAESY_OIDC_AUDIENCE";
/// Opsional. Bila diisi, discovery diambil dari URL ini, tetapi `issuer` di dalamnya tetap harus
/// sama dengan [`SETTING_ISSUER`].
pub const SETTING_DISCOVERY_URL: &str = "PLAESY_OIDC_DISCOVERY_URL";
/// Opsional. Masa berlaku sesi dalam detik, 1 sampai 86400.
pub const SETTING_SESSION_TTL_SECS: &str = "PLAESY_OIDC_SESSION_TTL_SECS";

/// Keadaan sebuah pengaturan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Tidak diisi.
    Missing,
    /// Diisi, tetapi tidak memenuhi aturan. Nilainya tidak pernah ditampilkan.
    Invalid,
}

/// Pengaturan yang kurang atau tidak valid, beserta namanya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingProblem {
    /// Nama pengaturan, misalnya `PLAESY_OIDC_CLIENT_ID`.
    pub name: &'static str,
    /// Apakah pengaturan itu kosong atau tidak valid.
    pub problem: Problem,
}

/// Pengaturan sign-in yang sudah diperiksa, sebelum discovery. Authorization endpoint belum
/// diketahui di tahap ini.
#[derive(Clone, PartialEq, Eq)]
pub struct SignInSettings {
    pub issuer: String,
    pub client_id: String,
    client_secret: String,
    pub redirect_uri: String,
    pub audience: String,
    pub discovery_url: Option<String>,
    pub session_ttl: Duration,
}

impl SignInSettings {
    /// Client secret, hanya untuk membangun klien token endpoint. Jangan dicatat atau dikirim.
    #[must_use]
    pub fn client_secret(&self) -> &str {
        &self.client_secret
    }
}

impl fmt::Debug for SignInSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignInSettings")
            .field("issuer", &self.issuer)
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("redirect_uri", &self.redirect_uri)
            .field("audience", &self.audience)
            .field("discovery_url", &self.discovery_url)
            .field("session_ttl", &self.session_ttl)
            .finish()
    }
}

fn non_blank(value: &str) -> bool {
    !value.trim().is_empty()
}

fn is_client_identifier(value: &str) -> bool {
    !value.is_empty() && value.len() <= 255 && value.bytes().all(|b| b.is_ascii_graphic())
}

fn is_client_secret(value: &str) -> bool {
    (16..=512).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_graphic())
}

fn is_redirect_uri(value: &str) -> bool {
    check_url("redirect URI", value).is_ok() && url_path(value).is_some_and(|path| path.len() > 1)
}

/// Memeriksa satu nilai. Nilai kosong atau tidak valid dicatat ke `problems`, tanpa nilainya.
fn check_setting(
    problems: &mut Vec<SettingProblem>,
    name: &'static str,
    value: Option<String>,
    valid: fn(&str) -> bool,
) -> Option<String> {
    match value {
        None => {
            problems.push(SettingProblem {
                name,
                problem: Problem::Missing,
            });
            None
        }
        Some(value) if valid(&value) => Some(value),
        Some(_) => {
            problems.push(SettingProblem {
                name,
                problem: Problem::Invalid,
            });
            None
        }
    }
}

/// Memeriksa semua pengaturan sign-in dari `lookup` (nilai lingkungan) dan `read_file` (isi berkas
/// rahasia). Semua masalah dikumpulkan sekaligus, sehingga operator melihat daftar lengkap.
///
/// # Errors
///
/// Daftar pengaturan yang kosong atau tidak valid. Nilai tidak pernah ikut dalam daftar.
pub fn load_settings(
    lookup: impl Fn(&str) -> Option<String>,
    read_file: impl Fn(&str) -> Result<String, String>,
) -> Result<SignInSettings, Vec<SettingProblem>> {
    let mut problems = Vec::new();
    let value = |name: &str| lookup(name).filter(|v| non_blank(v));

    let issuer = check_setting(&mut problems, SETTING_ISSUER, value(SETTING_ISSUER), |v| {
        check_url("issuer", v).is_ok()
    });
    let client_id = check_setting(
        &mut problems,
        SETTING_CLIENT_ID,
        value(SETTING_CLIENT_ID),
        is_client_identifier,
    );
    let redirect_uri = check_setting(
        &mut problems,
        SETTING_REDIRECT_URI,
        value(SETTING_REDIRECT_URI),
        is_redirect_uri,
    );
    let audience = check_setting(
        &mut problems,
        SETTING_AUDIENCE,
        value(SETTING_AUDIENCE),
        is_client_identifier,
    );

    // Client secret dari lingkungan, atau dari berkas bila `PLAESY_OIDC_CLIENT_SECRET_FILE` diisi.
    let client_secret = if let Some(secret) = value(SETTING_CLIENT_SECRET) {
        check_setting(
            &mut problems,
            SETTING_CLIENT_SECRET,
            Some(secret),
            is_client_secret,
        )
    } else if let Some(path) = value(SETTING_CLIENT_SECRET_FILE) {
        match read_file(&path) {
            Ok(text) if non_blank(&text) => check_setting(
                &mut problems,
                SETTING_CLIENT_SECRET,
                Some(text.trim_end().to_owned()),
                is_client_secret,
            ),
            _ => {
                problems.push(SettingProblem {
                    name: SETTING_CLIENT_SECRET_FILE,
                    problem: Problem::Invalid,
                });
                None
            }
        }
    } else {
        check_setting(&mut problems, SETTING_CLIENT_SECRET, None, is_client_secret)
    };

    let discovery_url = value(SETTING_DISCOVERY_URL).and_then(|v| {
        check_setting(&mut problems, SETTING_DISCOVERY_URL, Some(v), |v| {
            check_url("discovery URL", v).is_ok()
        })
    });

    let session_ttl = match value(SETTING_SESSION_TTL_SECS) {
        None => Some(DEFAULT_SESSION_TTL),
        Some(text) => match text.trim().parse::<u64>() {
            Ok(secs) if (1..=SESSION_TTL_MAX.as_secs()).contains(&secs) => {
                Some(Duration::from_secs(secs))
            }
            _ => {
                problems.push(SettingProblem {
                    name: SETTING_SESSION_TTL_SECS,
                    problem: Problem::Invalid,
                });
                None
            }
        },
    };

    if !problems.is_empty() {
        return Err(problems);
    }
    match (
        issuer,
        client_id,
        client_secret,
        redirect_uri,
        audience,
        session_ttl,
    ) {
        (
            Some(issuer),
            Some(client_id),
            Some(client_secret),
            Some(redirect_uri),
            Some(audience),
            Some(session_ttl),
        ) => Ok(SignInSettings {
            issuer,
            client_id,
            client_secret,
            redirect_uri,
            audience,
            discovery_url,
            session_ttl,
        }),
        _ => Err(problems),
    }
}

/// Hasil discovery OpenID Connect yang dipakai BFF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discovery {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub jwks_uri: String,
}

/// Memeriksa dokumen discovery. `issuer` di dalamnya harus sama persis dengan `expected_issuer`
/// (issuer publik), walaupun dokumen itu diambil dari URL lokal.
///
/// # Errors
///
/// Dokumen tidak valid, issuer tidak sama, atau endpoint tidak memenuhi aturan URL.
pub fn parse_discovery(json: &str, expected_issuer: &str) -> Result<Discovery, String> {
    let doc: Value =
        serde_json::from_str(json).map_err(|_| "dokumen discovery bukan JSON".to_owned())?;
    let issuer = doc
        .get("issuer")
        .and_then(Value::as_str)
        .ok_or_else(|| "dokumen discovery tanpa issuer".to_owned())?;
    if issuer != expected_issuer {
        return Err("issuer di dokumen discovery tidak sama dengan PLAESY_OIDC_ISSUER".to_owned());
    }
    let endpoint = |field: &str| -> Result<String, String> {
        let value = doc
            .get(field)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("dokumen discovery tanpa {field}"))?;
        check_url(field, value)?;
        Ok(value.to_owned())
    };
    Ok(Discovery {
        authorization_endpoint: endpoint("authorization_endpoint")?,
        token_endpoint: endpoint("token_endpoint")?,
        jwks_uri: endpoint("jwks_uri")?,
    })
}

/// Respons sukses dari token endpoint. Nilai token tidak pernah ditampilkan, termasuk di `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct TokenSet {
    pub id_token: String,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: Option<u64>,
}

impl fmt::Debug for TokenSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenSet")
            .field("id_token", &"<redacted>")
            .field("access_token", &"<redacted>")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("expires_in", &self.expires_in)
            .finish()
    }
}

/// Membaca respons token endpoint. `id_token` dan `access_token` wajib ada.
///
/// # Errors
///
/// Respons bukan JSON, atau tidak memuat `id_token` dan `access_token` berupa teks.
pub fn parse_token_response(json: &str) -> Result<TokenSet, String> {
    let doc: Value =
        serde_json::from_str(json).map_err(|_| "respons token endpoint bukan JSON".to_owned())?;
    let text = |field: &str| -> Result<String, String> {
        doc.get(field)
            .and_then(Value::as_str)
            .filter(|v| non_blank(v))
            .map(str::to_owned)
            .ok_or_else(|| format!("respons token tanpa {field}"))
    };
    Ok(TokenSet {
        id_token: text("id_token")?,
        access_token: text("access_token")?,
        refresh_token: doc
            .get("refresh_token")
            .and_then(Value::as_str)
            .map(str::to_owned),
        expires_in: doc.get("expires_in").and_then(Value::as_u64),
    })
}

/// Parameter form untuk menukar kode di token endpoint (RFC 6749 dan RFC 7636).
#[must_use]
pub fn authorization_code_form<'a>(
    code: &'a str,
    code_verifier: &'a str,
    redirect_uri: &'a str,
) -> [(&'static str, &'a str); 4] {
    [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("code_verifier", code_verifier),
        ("redirect_uri", redirect_uri),
    ]
}

/// Nilai header `Authorization` untuk autentikasi klien `client_secret_basic`.
#[must_use]
pub fn basic_auth_value(client_id: &str, client_secret: &str) -> String {
    format!(
        "Basic {}",
        STANDARD.encode(format!("{client_id}:{client_secret}"))
    )
}

/// Konfigurasi BFF setelah discovery. Semua nilai wajib, tanpa bawaan diam-diam.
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
    /// Bila salah satu nilai tidak memenuhi aturan.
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
        if !is_redirect_uri(&config.redirect_uri) {
            return Err("redirect URI harus punya path, misalnya /auth/callback".to_owned());
        }
        if !is_client_identifier(&config.client_id) {
            return Err("client ID harus 1 sampai 255 karakter ASCII tanpa spasi".to_owned());
        }
        if !is_client_secret(&config.client_secret) {
            return Err("client secret harus 16 sampai 512 karakter ASCII tanpa spasi".to_owned());
        }
        if config.session_ttl.is_zero() || config.session_ttl > SESSION_TTL_MAX {
            return Err("masa berlaku sesi harus lebih dari 0 dan paling lama 24 jam".to_owned());
        }
        Ok(config)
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

/// Pertukaran kode di token endpoint. Implementasi HTTP ada di lapisan CLI. Tes memakai
/// implementasi palsu yang merekam argumen.
pub trait TokenEndpoint: Send + Sync {
    /// Menukar `code` dan `code_verifier` PKCE menjadi token.
    ///
    /// # Errors
    ///
    /// Pesan galat dari token endpoint atau jaringan. Pesan ini tidak dikirim ke browser.
    fn exchange_code(
        &self,
        code: &str,
        code_verifier: &str,
        redirect_uri: &str,
    ) -> Result<TokenSet, String>;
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
    tokens: TokenSet,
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
    /// sesi berisi token untuk `sub` yang diperiksa.
    fn complete_login(
        &self,
        nonce: &str,
        tokens: TokenSet,
        now: Instant,
    ) -> Result<IssuedSession, LoginError> {
        let claims = self
            .id_verifier
            .verify_claims(&tokens.id_token)
            .map_err(|_| LoginError::InvalidIdToken)?;
        if claims.get("nonce").and_then(Value::as_str) != Some(nonce) {
            return Err(LoginError::InvalidIdToken);
        }
        let user = claims
            .get("sub")
            .and_then(Value::as_str)
            .ok_or(LoginError::InvalidIdToken)?
            .to_owned();
        self.open_session(user, tokens, now)
    }

    fn open_session(
        &self,
        user: String,
        tokens: TokenSet,
        now: Instant,
    ) -> Result<IssuedSession, LoginError> {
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
                tokens,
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

    /// Token akses yang disimpan di server untuk sesi ini. Belum dipakai untuk memanggil API.
    #[must_use]
    pub fn session_access_token(&self, id: &str, now: Instant) -> Option<String> {
        let sessions = self.sessions.lock().ok()?;
        let session = sessions.get(id)?;
        (session.expires > now).then(|| session.tokens.access_token.clone())
    }

    /// Token CSRF dan token akses sebuah sesi yang masih berlaku, untuk proxy.
    fn session_proxy_material(&self, id: &str, now: Instant) -> Option<(String, String)> {
        let sessions = self.sessions.lock().ok()?;
        let session = sessions.get(id)?;
        (session.expires > now).then(|| (session.csrf.clone(), session.tokens.access_token.clone()))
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

/// Keadaan sign-in di tingkat server. Hanya [`BffSetup::Enabled`] yang melayani login.
#[derive(Clone)]
pub enum BffSetup {
    /// Pengaturan kosong atau tidak valid. Berisi daftar pengaturan itu.
    Disabled(Vec<SettingProblem>),
    /// Discovery atau JWKS gagal saat startup. Alasan rinci dicatat ke stderr, bukan ke browser.
    Unavailable,
    /// Siap melayani sign-in.
    Enabled(Arc<BffState>),
}

impl BffSetup {
    /// Keadaan BFF bila siap, `None` bila tidak.
    #[must_use]
    pub fn enabled(&self) -> Option<&Arc<BffState>> {
        match self {
            Self::Enabled(state) => Some(state),
            _ => None,
        }
    }

    /// Jawaban `503` untuk rute `/auth/*` bila BFF tidak siap. Menyebut nama pengaturan yang kurang,
    /// tetapi tidak menyebut nilainya.
    #[must_use]
    pub fn unavailable_response(&self) -> Response {
        match self {
            Self::Disabled(problems) => {
                let settings: Vec<Value> = problems
                    .iter()
                    .map(|p| {
                        json!({
                            "name": p.name,
                            "problem": match p.problem {
                                Problem::Missing => "missing",
                                Problem::Invalid => "invalid",
                            },
                        })
                    })
                    .collect();
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    Json(json!({ "error": "sign_in_not_configured", "settings": settings })),
                )
                    .into_response()
            }
            Self::Unavailable | Self::Enabled(_) => {
                error(StatusCode::SERVICE_UNAVAILABLE, "sign_in_unavailable")
            }
        }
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

/// Cookie sesi baru. Atribut ditetapkan untuk `__Host-`: `Path=/`, `Secure`, dan tanpa `Domain`.
fn set_session_cookie(id: &str, ttl: Duration) -> HeaderValue {
    let value = format!(
        "{SESSION_COOKIE}={id}; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age={}",
        ttl.as_secs()
    );
    HeaderValue::from_str(&value).expect("nilai cookie hanya berisi karakter ASCII")
}

/// Cookie kosong dengan `Max-Age=0`, untuk menghapus cookie di browser.
fn clear_session_cookie() -> HeaderValue {
    let value = format!("{SESSION_COOKIE}=; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age=0");
    HeaderValue::from_str(&value).expect("nilai cookie hanya berisi karakter ASCII")
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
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
    let Some(bff) = app.bff.enabled() else {
        return app.bff.unavailable_response();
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
    let Some(bff) = app.bff.enabled().cloned() else {
        return app.bff.unavailable_response();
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
    let token_set = match exchanged {
        Ok(Ok(set)) => set,
        _ => return error(StatusCode::BAD_GATEWAY, "token_exchange_failed"),
    };
    match bff.complete_login(&pending.nonce, token_set, Instant::now()) {
        Ok(issued) => {
            let mut response = (StatusCode::FOUND, [(header::LOCATION, "/")]).into_response();
            response.headers_mut().append(
                header::SET_COOKIE,
                set_session_cookie(&issued.id, bff.config.session_ttl),
            );
            response
        }
        Err(LoginError::InvalidIdToken) => error(StatusCode::UNAUTHORIZED, "invalid_id_token"),
        Err(LoginError::Unavailable) => error(StatusCode::SERVICE_UNAVAILABLE, "login_unavailable"),
    }
}

async fn session(State(app): State<TenancyApp>, headers: HeaderMap) -> Response {
    let Some(bff) = app.bff.enabled() else {
        return app.bff.unavailable_response();
    };
    match session_cookie(&headers).and_then(|id| bff.session_for(&id, Instant::now())) {
        Some((user, csrf)) => Json(json!({ "user": user, "csrf": csrf })).into_response(),
        None => error(StatusCode::UNAUTHORIZED, "unauthorized"),
    }
}

async fn logout(State(app): State<TenancyApp>, headers: HeaderMap) -> Response {
    let Some(bff) = app.bff.enabled() else {
        return app.bff.unavailable_response();
    };
    // Permintaan tak-aman dengan cookie sudah diperiksa CSRF-nya oleh `csrf_guard`.
    let Some(id) = session_cookie(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    };
    if !bff.revoke(&id) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    response
        .headers_mut()
        .append(header::SET_COOKIE, clear_session_cookie());
    response
}

/// Menolak permintaan tak-aman yang memakai cookie sesi tanpa token CSRF yang benar. Hanya dipasang
/// pada rute BFF. Permintaan dengan bearer token, permintaan aman (GET, HEAD, OPTIONS), dan
/// permintaan tanpa sesi valid diteruskan apa adanya.
pub async fn csrf_guard(State(app): State<TenancyApp>, request: Request, next: Next) -> Response {
    let safe = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    if safe || bearer(request.headers()).is_some() {
        return next.run(request).await;
    }
    let Some(bff) = app.bff.enabled() else {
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

/// Batas ukuran body permintaan dan tanggapan yang diteruskan lewat proxy.
const PROXY_BODY_LIMIT: usize = 64 * 1024;

/// Permintaan API yang boleh diteruskan lewat `/bff/api`. Segmen `*` cocok dengan satu segmen tidak
/// kosong. Permintaan lain ditolak `404`.
const PROXY_ALLOWLIST: &[(&str, &[&str])] = &[
    ("GET", &["v1", "tenancy", "orgs"]),
    ("GET", &["v1", "tenancy", "orgs", "*", "members"]),
    ("GET", &["v1", "tenancy", "orgs", "*", "workspaces"]),
    ("GET", &["v1", "tenancy", "workspaces", "*", "projects"]),
    ("POST", &["v1", "tenancy", "orgs"]),
    ("POST", &["v1", "tenancy", "orgs", "*", "members"]),
    ("POST", &["v1", "tenancy", "workspaces"]),
    ("POST", &["v1", "tenancy", "projects"]),
    ("PUT", &["v1", "tenancy", "workspaces", "*", "roles", "*"]),
    ("PUT", &["v1", "tenancy", "workspaces", "*", "members", "*"]),
    // Tab Task di layar chat web. Router API yang dipakai proxy ini harus memuat `/v1/tasks`.
    ("GET", &["v1", "tasks"]),
    // Structured chat transcript reload after WebSocket resync.
    ("GET", &["v1", "chat", "history", "*"]),
];

/// Path API tujuan bila `method` dan `rest` (sisa path setelah `/bff/api/`) diizinkan. Segmen
/// hanya boleh berisi huruf, angka, `-`, `_`, `.`, dan `~`, dan tidak boleh `.` atau `..`.
#[must_use]
pub fn proxied_api_path(method: &Method, rest: &str) -> Option<String> {
    let segments: Vec<&str> = rest.split('/').collect();
    let well_formed = segments.iter().all(|segment| {
        !segment.is_empty()
            && *segment != "."
            && *segment != ".."
            && segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~'))
    });
    if !well_formed {
        return None;
    }
    PROXY_ALLOWLIST
        .iter()
        .any(|(allowed_method, pattern)| {
            method.as_str() == *allowed_method
                && pattern.len() == segments.len()
                && pattern
                    .iter()
                    .zip(&segments)
                    .all(|(part, segment)| *part == "*" || part == segment)
        })
        .then(|| format!("/{rest}"))
}

/// Header yang diteruskan ke API: `Content-Type` dari klien, dan `Authorization` dari token akses
/// sesi. Cookie dan `Authorization` milik klien tidak pernah ikut.
#[must_use]
pub fn forwarded_headers(client: &HeaderMap, access_token: &str) -> HeaderMap {
    let mut out = HeaderMap::new();
    if let Some(content_type) = client.get(header::CONTENT_TYPE) {
        out.insert(header::CONTENT_TYPE, content_type.clone());
    }
    if let Ok(value) = HeaderValue::from_str(&format!("Bearer {access_token}")) {
        out.insert(header::AUTHORIZATION, value);
    }
    out
}

#[derive(Clone)]
struct ProxyState {
    app: TenancyApp,
    api: Router,
}

/// Rute proxy `/bff/api/*`. Meneruskan permintaan yang diizinkan ke router API di proses ini, dengan
/// bearer dari sesi. Pemanggil harus punya cookie sesi; cookie dan `Authorization` dari klien tidak
/// diteruskan. Permintaan tak-aman wajib membawa token CSRF.
pub fn proxy_routes(app: TenancyApp, api: Router) -> Router {
    Router::new()
        .route("/bff/api/{*rest}", any(proxy))
        .with_state(ProxyState { app, api })
}

async fn proxy(
    State(state): State<ProxyState>,
    Path(rest): Path<String>,
    request: Request,
) -> Response {
    let (parts, body) = request.into_parts();
    let Some(api_path) = proxied_api_path(&parts.method, &rest) else {
        return error(StatusCode::NOT_FOUND, "not_found");
    };
    let Some(bff) = state.app.bff.enabled() else {
        return state.app.bff.unavailable_response();
    };
    let Some((csrf, token)) = session_cookie(&parts.headers)
        .and_then(|id| bff.session_proxy_material(&id, Instant::now()))
    else {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    };
    let safe = matches!(parts.method, Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe {
        let presented = parts
            .headers
            .get(CSRF_HEADER)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("");
        if !constant_time_eq(presented.as_bytes(), csrf.as_bytes()) {
            return error(StatusCode::FORBIDDEN, "csrf_failed");
        }
    }
    let bytes = match to_bytes(body, PROXY_BODY_LIMIT).await {
        Ok(bytes) => bytes,
        Err(_) => return error(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large"),
    };
    let Ok(mut inner) = Request::builder()
        .method(parts.method.clone())
        .uri(api_path)
        .body(Body::from(bytes))
    else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "proxy_failed");
    };
    *inner.headers_mut() = forwarded_headers(&parts.headers, &token);
    let response = state
        .api
        .clone()
        .oneshot(inner)
        .await
        .unwrap_or_else(|never| match never {});
    let (response_parts, response_body) = response.into_parts();
    let bytes = match to_bytes(response_body, PROXY_BODY_LIMIT).await {
        Ok(bytes) => bytes,
        Err(_) => return error(StatusCode::BAD_GATEWAY, "proxy_failed"),
    };
    let mut out = Response::new(Body::from(bytes));
    *out.status_mut() = response_parts.status;
    // Hanya `Content-Type` dan tantangan `WWW-Authenticate` dari API yang diteruskan.
    for name in [header::CONTENT_TYPE, header::WWW_AUTHENTICATE] {
        if let Some(value) = response_parts.headers.get(&name) {
            out.headers_mut().insert(name, value.clone());
        }
    }
    out
}

#[derive(Clone)]
struct WsProxyState {
    app: TenancyApp,
    ws: Router,
}

/// Rute `/bff/ws`: handshake WebSocket untuk chat web. Browser tidak bisa mengirim header
/// `Authorization` pada handshake WebSocket, jadi cookie sesi ditukar menjadi bearer di server.
/// Permintaan lalu diteruskan ke router WebSocket (`/v1/ws`) tanpa menyentuh `Upgrade`,
/// `Sec-WebSocket-*`, dan `Origin`, supaya upgrade dan pemeriksaan origin tetap berlaku.
///
/// Rute ini sengaja dipasang di luar router tenancy, seperti `/v1/ws`: lapisan batas body dan
/// timeout dokumen tidak berlaku untuk koneksi WebSocket.
pub fn ws_proxy_routes(app: TenancyApp, ws: Router) -> Router {
    Router::new()
        .route("/bff/ws", get(ws_proxy))
        .with_state(WsProxyState { app, ws })
}

async fn ws_proxy(State(state): State<WsProxyState>, mut request: Request) -> Response {
    let Some(bff) = state.app.bff.enabled() else {
        return state.app.bff.unavailable_response();
    };
    let Some(token) = session_cookie(request.headers())
        .and_then(|id| bff.session_proxy_material(&id, Instant::now()))
        .map(|(_, token)| token)
    else {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    };
    let headers = request.headers_mut();
    headers.remove(header::COOKIE);
    headers.remove(header::AUTHORIZATION);
    let Ok(bearer_value) = HeaderValue::from_str(&format!("Bearer {token}")) else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "proxy_failed");
    };
    headers.insert(header::AUTHORIZATION, bearer_value);
    *request.uri_mut() = Uri::from_static("/v1/ws");
    state
        .ws
        .clone()
        .oneshot(request)
        .await
        .unwrap_or_else(|never| match never {})
}

#[cfg(test)]
#[path = "bff_test.rs"]
mod bff_test;

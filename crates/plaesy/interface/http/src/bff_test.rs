//! Tes BFF terhadap issuer palsu dan kunci uji. Tidak ada tes yang menghubungi identity provider
//! nyata, dan tes ini tidak membuktikan login nyata berfungsi.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::{to_bytes, Body};
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use jsonwebtoken::{encode, Algorithm, DecodingKey, EncodingKey, Header};
use plaesy_domain_identity::tenancy::{Snapshot, Tenancy};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

use super::{
    authorization_code_form, basic_auth_value, forwarded_headers, load_settings, parse_discovery,
    parse_token_response, proxied_api_path, ws_proxy_routes, BffConfig, BffSetup, BffState,
    Problem, SettingProblem, TokenEndpoint, TokenSet, CSRF_HEADER, DEFAULT_SESSION_TTL, LOGIN_TTL,
    SESSION_COOKIE, SETTING_AUDIENCE, SETTING_CLIENT_ID, SETTING_CLIENT_SECRET,
    SETTING_CLIENT_SECRET_FILE, SETTING_ISSUER, SETTING_REDIRECT_URI, SETTING_SESSION_TTL_SECS,
};
use crate::auth::{KeySource, Verifier};
use crate::tenancy::{
    tenancy_router, tenancy_router_with, SharedTenancy, TenancyApp, TenancyStorage,
};
use axum::routing::get;
use axum::Json;

// Issuer palsu dan nilai uji. Bukan nilai produksi; semuanya UNKNOWN sampai pemilik mengisinya.
const ISSUER: &str = "https://auth.example.test/realms/plaesy";
const AUTHZ: &str = "https://auth.example.test/realms/plaesy/protocol/openid-connect/auth";
const CLIENT_ID: &str = "plaesy-admin";
const CLIENT_SECRET: &str = "uji-rahasia-0123456789";
const REDIRECT: &str = "https://admin.example.test/callback";
const PRIVATE_PEM: &[u8] = include_bytes!("testdata/auth/private.pem");
const PUBLIC_PEM: &[u8] = include_bytes!("testdata/auth/public.pem");
const JWKS_INITIAL: &str = include_str!("testdata/auth/jwks.json");

/// Token endpoint palsu: merekam argumen yang dikirim dan mengembalikan jawaban yang disiapkan.
#[derive(Default)]
struct FakeTokens {
    reply: Mutex<Option<Result<TokenSet, String>>>,
    seen: Mutex<Vec<(String, String, String)>>,
}

impl FakeTokens {
    /// Menyiapkan jawaban berupa `id_token`. Token akses dan token segar bernilai tetap uji.
    /// Menyiapkan token dengan `access_token` tertentu, untuk tes yang memeriksa token akses.
    fn answer_tokens(&self, id_token: String, access_token: &str) {
        *self.reply.lock().unwrap() = Some(Ok(TokenSet {
            id_token,
            access_token: access_token.to_owned(),
            refresh_token: None,
            expires_in: Some(300),
        }));
    }

    fn answer(&self, reply: Result<String, String>) {
        let reply = reply.map(|id_token| TokenSet {
            id_token,
            access_token: "access-uji".to_owned(),
            refresh_token: Some("refresh-uji".to_owned()),
            expires_in: Some(300),
        });
        *self.reply.lock().unwrap() = Some(reply);
    }
}

impl TokenEndpoint for FakeTokens {
    fn exchange_code(
        &self,
        code: &str,
        code_verifier: &str,
        redirect_uri: &str,
    ) -> Result<TokenSet, String> {
        self.seen.lock().unwrap().push((
            code.to_owned(),
            code_verifier.to_owned(),
            redirect_uri.to_owned(),
        ));
        self.reply
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| Err("tidak ada jawaban uji".to_owned()))
    }
}

struct MemStore {
    snapshot: Snapshot,
}

impl TenancyStorage for MemStore {
    fn load(&mut self) -> Result<Tenancy, String> {
        Ok(Tenancy::from_snapshot(self.snapshot.clone()))
    }

    fn save(&mut self, tenancy: &Tenancy) -> Result<(), String> {
        self.snapshot = tenancy.snapshot();
        Ok(())
    }
}

struct Fixture {
    app: Router,
    tokens: Arc<FakeTokens>,
}

fn key(pem: &[u8]) -> DecodingKey {
    DecodingKey::from_rsa_pem(pem).unwrap()
}

fn fixture(ttl: Duration) -> Fixture {
    let config = BffConfig::new(ISSUER, CLIENT_ID, CLIENT_SECRET, REDIRECT, AUTHZ, ttl).unwrap();
    let tokens = Arc::new(FakeTokens::default());
    // Verifier ID token: issuer yang sama, audience berupa client ID.
    let id_verifier = Verifier::new(
        ISSUER,
        CLIENT_ID,
        [("kid-1".to_owned(), Algorithm::RS256, key(PUBLIC_PEM))],
    );
    let bff = Arc::new(BffState::new(config, tokens.clone(), id_verifier));
    let api_verifier = Verifier::new(
        ISSUER,
        "plaesy-api",
        [("kid-1".to_owned(), Algorithm::RS256, key(PUBLIC_PEM))],
    );
    let store: SharedTenancy = Arc::new(Mutex::new(MemStore {
        snapshot: Tenancy::new().snapshot(),
    }));
    let app = tenancy_router(TenancyApp {
        store,
        verifier: Arc::new(api_verifier),
        bff: BffSetup::Enabled(bff.clone()),
    });
    Fixture { app, tokens }
}

fn unconfigured_app() -> Router {
    let store: SharedTenancy = Arc::new(Mutex::new(MemStore {
        snapshot: Tenancy::new().snapshot(),
    }));
    let api_verifier = Verifier::new(
        ISSUER,
        "plaesy-api",
        [("kid-1".to_owned(), Algorithm::RS256, key(PUBLIC_PEM))],
    );
    tenancy_router(TenancyApp {
        store,
        verifier: Arc::new(api_verifier),
        bff: BffSetup::Disabled(vec![SettingProblem {
            name: SETTING_CLIENT_ID,
            problem: Problem::Missing,
        }]),
    })
}

async fn call(
    app: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, HeaderMap, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let response = app
        .clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let response_headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, response_headers, body)
}

/// Permintaan dengan body JSON `{}`. Dipakai untuk rute tulis, agar ekstraktor JSON tidak menjawab
/// `415` sebelum pemeriksaan autentikasi.
async fn call_json(
    app: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, HeaderMap, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let response = app
        .clone()
        .oneshot(builder.body(Body::from("{}")).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let response_headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, response_headers, body)
}

fn param(url: &str, key: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == key).then(|| value.to_owned())
    })
}

fn location(headers: &HeaderMap) -> String {
    headers
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned()
}

fn set_cookies(headers: &HeaderMap) -> Vec<String> {
    headers
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|value| value.to_str().unwrap().to_owned())
        .collect()
}

/// Nilai cookie sesi dari `Set-Cookie`, bila ada.
fn session_value(headers: &HeaderMap) -> Option<String> {
    let prefix = format!("{SESSION_COOKIE}=");
    set_cookies(headers).iter().find_map(|cookie| {
        cookie
            .strip_prefix(prefix.as_str())
            .map(|rest| rest.split(';').next().unwrap_or("").to_owned())
    })
}

fn cookie_header(session: &str) -> String {
    format!("{SESSION_COOKIE}={session}")
}

/// Memulai login dan mengembalikan `(state, nonce, code_challenge)` dari URL authorization.
async fn start_login(app: &Router) -> (String, String, String) {
    let (status, headers, _) = call(app, "GET", "/auth/login", &[]).await;
    assert_eq!(status, StatusCode::FOUND);
    let url = location(&headers);
    (
        param(&url, "state").unwrap(),
        param(&url, "nonce").unwrap(),
        param(&url, "code_challenge").unwrap(),
    )
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn claims(iss: &str, aud: &str, sub: &str, nonce: &str) -> Value {
    let now = now_secs();
    json!({"iss": iss, "aud": aud, "sub": sub, "exp": now + 300, "iat": now, "nonce": nonce})
}

fn id_token(claims: &Value) -> String {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("kid-1".to_owned());
    encode(
        &header,
        claims,
        &EncodingKey::from_rsa_pem(PRIVATE_PEM).unwrap(),
    )
    .unwrap()
}

/// Access token bearer untuk API (audience `plaesy-api`), ditandatangani kunci uji.
fn access_token(sub: &str) -> String {
    let now = now_secs();
    id_token(&json!({
        "iss": ISSUER,
        "aud": "plaesy-api",
        "sub": sub,
        "exp": now + 300,
        "iat": now,
    }))
}

/// Menyelesaikan login: jawaban token endpoint disiapkan dengan `nonce` dari login ini.
async fn finish_login(fx: &Fixture, sub: &str) -> (StatusCode, HeaderMap, Value) {
    let (state, nonce, _) = start_login(&fx.app).await;
    fx.tokens
        .answer(Ok(id_token(&claims(ISSUER, CLIENT_ID, sub, &nonce))));
    call(
        &fx.app,
        "GET",
        &format!("/auth/callback?code=kode-uji&state={state}"),
        &[],
    )
    .await
}

#[test]
fn config_accepts_complete_https_values_and_rejects_unsafe_ones() {
    let ttl = Duration::from_secs(3600);
    assert!(BffConfig::new(ISSUER, CLIENT_ID, CLIENT_SECRET, REDIRECT, AUTHZ, ttl).is_ok());
    // Loopback http untuk pengembangan lokal diizinkan.
    assert!(BffConfig::new(
        "http://localhost:8080/realms/plaesy",
        CLIENT_ID,
        CLIENT_SECRET,
        "http://localhost:3000/auth/callback",
        "http://localhost:8080/auth",
        ttl
    )
    .is_ok());

    let bad = [
        // issuer
        BffConfig::new(
            "http://idp.example.test",
            CLIENT_ID,
            CLIENT_SECRET,
            REDIRECT,
            AUTHZ,
            ttl,
        ),
        BffConfig::new(
            "https://auth.example.test/?x=1",
            CLIENT_ID,
            CLIENT_SECRET,
            REDIRECT,
            AUTHZ,
            ttl,
        ),
        BffConfig::new(
            "https://user:pw@auth.example.test",
            CLIENT_ID,
            CLIENT_SECRET,
            REDIRECT,
            AUTHZ,
            ttl,
        ),
        // client ID dan client secret
        BffConfig::new(ISSUER, "has space", CLIENT_SECRET, REDIRECT, AUTHZ, ttl),
        BffConfig::new(ISSUER, "", CLIENT_SECRET, REDIRECT, AUTHZ, ttl),
        BffConfig::new(ISSUER, CLIENT_ID, "pendek", REDIRECT, AUTHZ, ttl),
        // redirect URI tanpa path, atau http untuk host biasa
        BffConfig::new(
            ISSUER,
            CLIENT_ID,
            CLIENT_SECRET,
            "https://admin.example.test",
            AUTHZ,
            ttl,
        ),
        BffConfig::new(
            ISSUER,
            CLIENT_ID,
            CLIENT_SECRET,
            "http://admin.example.test/auth/callback",
            AUTHZ,
            ttl,
        ),
        // masa berlaku sesi
        BffConfig::new(
            ISSUER,
            CLIENT_ID,
            CLIENT_SECRET,
            REDIRECT,
            AUTHZ,
            Duration::ZERO,
        ),
        BffConfig::new(
            ISSUER,
            CLIENT_ID,
            CLIENT_SECRET,
            REDIRECT,
            AUTHZ,
            Duration::from_secs(25 * 60 * 60),
        ),
    ];
    for (index, result) in bad.iter().enumerate() {
        assert!(
            result.is_err(),
            "config {index} diterima padahal tidak valid"
        );
    }
}

#[test]
fn config_debug_output_never_contains_the_client_secret() {
    let config = BffConfig::new(
        ISSUER,
        CLIENT_ID,
        CLIENT_SECRET,
        REDIRECT,
        AUTHZ,
        Duration::from_secs(60),
    )
    .unwrap();
    let shown = format!("{config:?}");
    assert!(shown.contains("<redacted>"));
    assert!(!shown.contains(CLIENT_SECRET));
}

#[test]
fn pending_login_is_single_use_and_expires_after_the_window() {
    let config = BffConfig::new(
        ISSUER,
        CLIENT_ID,
        CLIENT_SECRET,
        REDIRECT,
        AUTHZ,
        Duration::from_secs(60),
    )
    .unwrap();
    let id_verifier = Verifier::new(
        ISSUER,
        CLIENT_ID,
        [("kid-1".to_owned(), Algorithm::RS256, key(PUBLIC_PEM))],
    );
    let bff = BffState::new(config, Arc::new(FakeTokens::default()), id_verifier);
    let t0 = Instant::now();

    let url = bff.start_login(t0).unwrap();
    let state = param(&url, "state").unwrap();
    // Tepat pada batas waktu sudah dianggap kedaluwarsa.
    assert!(bff.take_pending(&state, t0 + LOGIN_TTL).is_none());

    let url = bff.start_login(t0).unwrap();
    let state = param(&url, "state").unwrap();
    assert!(bff
        .take_pending(&state, t0 + Duration::from_secs(1))
        .is_some());
    assert!(bff
        .take_pending(&state, t0 + Duration::from_secs(1))
        .is_none());
}

#[tokio::test]
async fn login_redirects_with_pkce_state_and_nonce_without_the_secret() {
    let fx = fixture(Duration::from_secs(3600));
    let (status, headers, _) = call(&fx.app, "GET", "/auth/login", &[]).await;
    assert_eq!(status, StatusCode::FOUND);
    let url = location(&headers);
    assert!(url.starts_with(&format!("{AUTHZ}?")));
    assert_eq!(param(&url, "response_type").as_deref(), Some("code"));
    assert_eq!(
        param(&url, "code_challenge_method").as_deref(),
        Some("S256")
    );
    assert_eq!(param(&url, "client_id").as_deref(), Some(CLIENT_ID));
    assert_eq!(
        param(&url, "redirect_uri").as_deref(),
        Some("https%3A%2F%2Fadmin.example.test%2Fcallback")
    );
    assert!(param(&url, "state").is_some_and(|s| s.len() >= 40));
    assert!(param(&url, "nonce").is_some_and(|s| s.len() >= 40));
    assert_eq!(param(&url, "code_challenge").map(|c| c.len()), Some(43));
    assert!(!url.contains(CLIENT_SECRET));
    // Cookie tidak diberikan pada tahap login; sesi hanya lahir dari callback yang valid.
    assert!(session_value(&headers).is_none());
}

#[tokio::test]
async fn callback_opens_a_cookie_session_bound_to_the_pkce_verifier() {
    let fx = fixture(Duration::from_secs(3600));
    let (state, nonce, challenge) = start_login(&fx.app).await;
    fx.tokens
        .answer(Ok(id_token(&claims(ISSUER, CLIENT_ID, "alice", &nonce))));

    let (status, headers, _) = call(
        &fx.app,
        "GET",
        &format!("/auth/callback?code=kode-uji&state={state}"),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::FOUND);
    assert_eq!(location(&headers), "/");

    let cookie = set_cookies(&headers).pop().unwrap();
    // Atribut `__Host-`: nama dengan prefiks, Secure, Path=/, dan tanpa Domain.
    assert_eq!(SESSION_COOKIE, "__Host-plaesy_session");
    assert!(cookie.starts_with("__Host-plaesy_session="));
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Strict"));
    assert!(cookie.contains("Secure"));
    assert!(cookie.contains("Path=/"));
    assert!(!cookie.contains("Domain"));

    // Token endpoint menerima verifier yang hash-nya sama dengan challenge di URL login.
    let seen = fx.tokens.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    let (code, verifier, redirect) = &seen[0];
    assert_eq!(code, "kode-uji");
    assert_eq!(redirect, REDIRECT);
    assert_eq!(
        URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
        challenge
    );

    // Sesi menghasilkan identitas dan token CSRF, dan API menerima cookie tanpa bearer token.
    let session = session_value(&headers).unwrap();
    let cookie_value = cookie_header(&session);
    let (status, _, body) = call(
        &fx.app,
        "GET",
        "/auth/session",
        &[("cookie", cookie_value.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["user"], "alice");
    assert!(body["csrf"].as_str().is_some_and(|c| c.len() >= 40));

    // Cookie sesi tidak diterima di rute API: hanya bearer token yang dikenali.
    let (status, _, _) = call(
        &fx.app,
        "GET",
        "/v1/tenancy/orgs",
        &[("cookie", cookie_value.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let bearer = format!("Bearer {}", access_token("alice"));
    let (status, _, body) = call(
        &fx.app,
        "GET",
        "/v1/tenancy/orgs",
        &[("authorization", bearer.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([]));
    let (status, _, _) = call(&fx.app, "GET", "/v1/tenancy/orgs", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn callback_rejects_unknown_and_reused_state() {
    let fx = fixture(Duration::from_secs(3600));
    let (status, _, body) = call(
        &fx.app,
        "GET",
        "/auth/callback?code=kode-uji&state=tidak-dikenal",
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, json!({"error": "invalid_state"}));

    let (state, nonce, _) = start_login(&fx.app).await;
    fx.tokens
        .answer(Ok(id_token(&claims(ISSUER, CLIENT_ID, "alice", &nonce))));
    let uri = format!("/auth/callback?code=kode-uji&state={state}");
    let (first, _, _) = call(&fx.app, "GET", &uri, &[]).await;
    assert_eq!(first, StatusCode::FOUND);
    let (second, _, body) = call(&fx.app, "GET", &uri, &[]).await;
    assert_eq!(second, StatusCode::BAD_REQUEST);
    assert_eq!(body, json!({"error": "invalid_state"}));
}

#[tokio::test]
async fn callback_rejects_a_forged_id_token_and_sets_no_session() {
    let fx = fixture(Duration::from_secs(3600));
    let cases = [
        (
            "nonce lain",
            claims(ISSUER, CLIENT_ID, "alice", "nonce-lain"),
        ),
        (
            "audience lain",
            claims(ISSUER, "klien-lain", "alice", "NONCE"),
        ),
        (
            "issuer lain",
            claims(
                "https://evil.example.test/realms/plaesy",
                CLIENT_ID,
                "alice",
                "NONCE",
            ),
        ),
    ];
    for (label, template) in cases {
        let (state, nonce, _) = start_login(&fx.app).await;
        let mut token_claims = template.clone();
        if token_claims["nonce"] == "NONCE" {
            token_claims["nonce"] = Value::String(nonce);
        }
        fx.tokens.answer(Ok(id_token(&token_claims)));
        let (status, headers, body) = call(
            &fx.app,
            "GET",
            &format!("/auth/callback?code=kode-uji&state={state}"),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{label}");
        assert_eq!(body, json!({"error": "invalid_id_token"}), "{label}");
        assert!(session_value(&headers).is_none(), "{label}");
    }
}

#[tokio::test]
async fn token_exchange_failure_is_bad_gateway_without_a_session() {
    let fx = fixture(Duration::from_secs(3600));
    let (state, _, _) = start_login(&fx.app).await;
    fx.tokens.answer(Err("token endpoint menolak".to_owned()));
    let (status, headers, body) = call(
        &fx.app,
        "GET",
        &format!("/auth/callback?code=kode-uji&state={state}"),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(body, json!({"error": "token_exchange_failed"}));
    assert!(session_value(&headers).is_none());
}

#[tokio::test]
async fn idp_error_is_not_reflected_to_the_browser() {
    let fx = fixture(Duration::from_secs(3600));
    let (status, _, body) = call(
        &fx.app,
        "GET",
        "/auth/callback?error=access_denied&error_description=rahasia-internal",
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, json!({"error": "authorization_denied"}));
    assert!(!body.to_string().contains("rahasia-internal"));
}

#[tokio::test]
async fn logout_needs_the_csrf_token_and_then_revokes_the_session() {
    let fx = fixture(Duration::from_secs(3600));
    let (status, headers, _) = finish_login(&fx, "alice").await;
    assert_eq!(status, StatusCode::FOUND);
    let cookie_value = cookie_header(&session_value(&headers).unwrap());

    let (_, _, session_body) = call(
        &fx.app,
        "GET",
        "/auth/session",
        &[("cookie", cookie_value.as_str())],
    )
    .await;
    let csrf = session_body["csrf"].as_str().unwrap().to_owned();

    // Tanpa token CSRF, atau dengan token yang salah, permintaan tak-aman ditolak.
    let (status, _, body) = call(
        &fx.app,
        "POST",
        "/auth/logout",
        &[("cookie", cookie_value.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({"error": "csrf_failed"}));
    let (status, _, _) = call(
        &fx.app,
        "POST",
        "/auth/logout",
        &[
            ("cookie", cookie_value.as_str()),
            (CSRF_HEADER, "token-salah"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Dengan token yang benar, sesi dicabut di server dan cookie dihapus.
    let (status, headers, _) = call(
        &fx.app,
        "POST",
        "/auth/logout",
        &[
            ("cookie", cookie_value.as_str()),
            (CSRF_HEADER, csrf.as_str()),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(set_cookies(&headers)
        .iter()
        .any(|cookie| cookie.contains("Max-Age=0")));

    let (status, _, _) = call(
        &fx.app,
        "GET",
        "/auth/session",
        &[("cookie", cookie_value.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = call(
        &fx.app,
        "GET",
        "/v1/tenancy/orgs",
        &[("cookie", cookie_value.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn cookie_alone_is_refused_with_401_on_api_routes() {
    let fx = fixture(Duration::from_secs(3600));
    let (_, headers, _) = finish_login(&fx, "alice").await;
    let cookie_value = cookie_header(&session_value(&headers).unwrap());
    // Sesi BFF yang sah tetap tidak diterima oleh API, termasuk saat header CSRF dikirim.
    let csrf_value = call(
        &fx.app,
        "GET",
        "/auth/session",
        &[("cookie", cookie_value.as_str())],
    )
    .await
    .2["csrf"]
        .as_str()
        .unwrap()
        .to_owned();

    let routes = [
        ("GET", "/v1/tenancy/orgs"),
        ("GET", "/v1/tenancy/orgs/org-a/members"),
        ("GET", "/v1/tenancy/orgs/org-a/workspaces"),
        ("GET", "/v1/tenancy/workspaces/w1/projects"),
        ("POST", "/v1/tenancy/orgs"),
        ("POST", "/v1/tenancy/orgs/org-a/members"),
        ("POST", "/v1/tenancy/workspaces"),
    ];
    for (method, path) in routes {
        for csrf in [None, Some(csrf_value.as_str())] {
            let mut headers = vec![("cookie", cookie_value.as_str())];
            if let Some(csrf) = csrf {
                headers.push((CSRF_HEADER, csrf));
            }
            let (status, response_headers, body) = if method == "GET" {
                call(&fx.app, method, path, &headers).await
            } else {
                call_json(&fx.app, method, path, &headers).await
            };
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{method} {path} csrf={csrf:?}"
            );
            assert_eq!(body, json!({"error": "unauthorized"}), "{method} {path}");
            assert_eq!(
                response_headers
                    .get(header::WWW_AUTHENTICATE)
                    .map(|v| v.to_str().unwrap()),
                Some("Bearer"),
                "{method} {path}"
            );
        }
    }
}

#[tokio::test]
async fn expired_session_is_refused() {
    let fx = fixture(Duration::from_secs(1));
    let (_, headers, _) = finish_login(&fx, "alice").await;
    let cookie_value = cookie_header(&session_value(&headers).unwrap());
    let (status, _, _) = call(
        &fx.app,
        "GET",
        "/auth/session",
        &[("cookie", cookie_value.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let (status, _, _) = call(
        &fx.app,
        "GET",
        "/auth/session",
        &[("cookie", cookie_value.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn sign_in_is_unavailable_when_not_configured() {
    let app = unconfigured_app();
    for (method, path) in [
        ("GET", "/auth/login"),
        ("GET", "/auth/callback?code=a&state=b"),
        ("GET", "/auth/session"),
        ("POST", "/auth/logout"),
    ] {
        let (status, _, body) = call(&app, method, path, &[]).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{method} {path}");
        assert_eq!(body["error"], "sign_in_not_configured");
        // Respons menyebut nama pengaturan yang kurang, tanpa nilainya.
        assert_eq!(body["settings"][0]["name"], SETTING_CLIENT_ID);
        assert_eq!(body["settings"][0]["problem"], "missing");
    }
}

// --- Pengaturan startup ---------------------------------------------------------------------

fn settings_lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    move |name| map.get(name).cloned()
}

fn full_env() -> Vec<(&'static str, &'static str)> {
    vec![
        (SETTING_ISSUER, ISSUER),
        (SETTING_CLIENT_ID, CLIENT_ID),
        (SETTING_CLIENT_SECRET, CLIENT_SECRET),
        (SETTING_REDIRECT_URI, REDIRECT),
        (SETTING_AUDIENCE, "plaesy-api"),
    ]
}

fn no_file(_: &str) -> Result<String, String> {
    Err("tidak ada berkas".to_owned())
}

#[test]
fn settings_name_every_missing_value_and_never_echo_one() {
    let problems = load_settings(settings_lookup(&[]), no_file).unwrap_err();
    let names: Vec<&str> = problems.iter().map(|p| p.name).collect();
    assert_eq!(
        names,
        vec![
            SETTING_ISSUER,
            SETTING_CLIENT_ID,
            SETTING_REDIRECT_URI,
            SETTING_AUDIENCE,
            SETTING_CLIENT_SECRET,
        ]
    );
    assert!(problems.iter().all(|p| p.problem == Problem::Missing));
}

#[test]
fn settings_flag_an_invalid_issuer_without_showing_its_value() {
    let mut env = full_env();
    env.retain(|(name, _)| *name != SETTING_ISSUER);
    env.push((
        SETTING_ISSUER,
        "http://idp.example.test/realms/plaesy-admin",
    ));
    env.retain(|(name, _)| *name != SETTING_CLIENT_ID);
    let problems = load_settings(settings_lookup(&env), no_file).unwrap_err();
    assert!(problems.contains(&SettingProblem {
        name: SETTING_ISSUER,
        problem: Problem::Invalid,
    }));
    assert!(problems.contains(&SettingProblem {
        name: SETTING_CLIENT_ID,
        problem: Problem::Missing,
    }));
    assert_eq!(problems.len(), 2);
    assert!(!format!("{problems:?}").contains("idp.example.test"));
}

#[test]
fn complete_settings_load_with_the_default_session_lifetime() {
    let settings = load_settings(settings_lookup(&full_env()), no_file).unwrap();
    assert_eq!(settings.issuer, ISSUER);
    assert_eq!(settings.client_id, CLIENT_ID);
    assert_eq!(settings.audience, "plaesy-api");
    assert_eq!(settings.session_ttl, DEFAULT_SESSION_TTL);
    assert_eq!(settings.client_secret(), CLIENT_SECRET);
    assert!(!format!("{settings:?}").contains(CLIENT_SECRET));
}

#[test]
fn client_secret_comes_from_a_file_and_the_environment_value_wins() {
    let mut env = full_env();
    env.retain(|(name, _)| *name != SETTING_CLIENT_SECRET);
    env.push((SETTING_CLIENT_SECRET_FILE, "/run/secrets/oidc"));
    let from_file = |path: &str| -> Result<String, String> {
        assert_eq!(path, "/run/secrets/oidc");
        Ok(format!("{CLIENT_SECRET}\n"))
    };
    let settings = load_settings(settings_lookup(&env), from_file).unwrap();
    assert_eq!(settings.client_secret(), CLIENT_SECRET);

    env.push((SETTING_CLIENT_SECRET, "rahasia-dari-env-0123"));
    let settings =
        load_settings(settings_lookup(&env), |_| Err("tidak dibaca".to_owned())).unwrap();
    assert_eq!(settings.client_secret(), "rahasia-dari-env-0123");
}

#[test]
fn unreadable_secret_file_is_reported_by_its_setting_name() {
    let mut env = full_env();
    env.retain(|(name, _)| *name != SETTING_CLIENT_SECRET);
    env.push((SETTING_CLIENT_SECRET_FILE, "/tidak/ada"));
    let problems = load_settings(settings_lookup(&env), no_file).unwrap_err();
    assert_eq!(
        problems,
        vec![SettingProblem {
            name: SETTING_CLIENT_SECRET_FILE,
            problem: Problem::Invalid,
        }]
    );
}

#[test]
fn session_lifetime_must_be_between_one_second_and_one_day() {
    for bad in ["0", "86401", "abc"] {
        let mut env = full_env();
        env.push((SETTING_SESSION_TTL_SECS, bad));
        let problems = load_settings(settings_lookup(&env), no_file).unwrap_err();
        assert_eq!(
            problems,
            vec![SettingProblem {
                name: SETTING_SESSION_TTL_SECS,
                problem: Problem::Invalid,
            }],
            "{bad}"
        );
    }
    let mut env = full_env();
    env.push((SETTING_SESSION_TTL_SECS, "600"));
    let settings = load_settings(settings_lookup(&env), no_file).unwrap();
    assert_eq!(settings.session_ttl, Duration::from_secs(600));
}

// --- Discovery dan respons token -------------------------------------------------------------

fn discovery_doc(issuer: &str) -> String {
    json!({
        "issuer": issuer,
        "authorization_endpoint": "https://auth.example.test/realms/plaesy-admin/protocol/openid-connect/auth",
        "token_endpoint": "https://auth.example.test/realms/plaesy-admin/protocol/openid-connect/token",
        "jwks_uri": "https://auth.example.test/realms/plaesy-admin/protocol/openid-connect/certs",
    })
    .to_string()
}

#[test]
fn discovery_from_a_local_url_is_refused_when_its_issuer_is_not_the_public_one() {
    // Diambil dari URL lokal, tetapi dokumennya mengaku issuer lain: ditolak.
    let local_document = discovery_doc("http://127.0.0.1:8080/realms/plaesy-admin");
    let err = parse_discovery(&local_document, ISSUER).unwrap_err();
    assert!(err.contains("tidak sama"), "{err}");
    // Dokumen yang sama diterima bila issuer-nya adalah issuer publik.
    let discovery = parse_discovery(&discovery_doc(ISSUER), ISSUER).unwrap();
    assert_eq!(
        discovery.token_endpoint,
        "https://auth.example.test/realms/plaesy-admin/protocol/openid-connect/token"
    );
}

#[test]
fn discovery_endpoints_must_be_https_and_present() {
    let insecure = json!({
        "issuer": ISSUER,
        "authorization_endpoint": "https://auth.example.test/auth",
        "token_endpoint": "http://evil.example.test/token",
        "jwks_uri": "https://auth.example.test/certs",
    })
    .to_string();
    assert!(parse_discovery(&insecure, ISSUER).is_err());
    let missing = json!({
        "issuer": ISSUER,
        "authorization_endpoint": "https://auth.example.test/auth",
        "jwks_uri": "https://auth.example.test/certs",
    })
    .to_string();
    assert!(parse_discovery(&missing, ISSUER).is_err());
}

#[test]
fn token_response_needs_id_and_access_tokens_and_never_shows_them() {
    let set = parse_token_response(
        r#"{"id_token":"a.b.c","access_token":"at-uji","refresh_token":"rt-uji","expires_in":300}"#,
    )
    .unwrap();
    assert_eq!(set.expires_in, Some(300));
    let shown = format!("{set:?}");
    assert!(!shown.contains("at-uji"));
    assert!(!shown.contains("rt-uji"));
    assert!(!shown.contains("a.b.c"));
    assert!(parse_token_response(r#"{"access_token":"x"}"#).is_err());
    assert!(parse_token_response(r#"{"id_token":"a","access_token":""}"#).is_err());
}

#[test]
fn code_exchange_carries_the_pkce_verifier_and_basic_client_auth() {
    let form = authorization_code_form("kode-uji", "verifier-uji", REDIRECT);
    assert!(form.contains(&("grant_type", "authorization_code")));
    assert!(form.contains(&("code", "kode-uji")));
    assert!(form.contains(&("code_verifier", "verifier-uji")));
    assert!(form.contains(&("redirect_uri", REDIRECT)));

    let basic = basic_auth_value(CLIENT_ID, CLIENT_SECRET);
    let encoded = basic.strip_prefix("Basic ").unwrap();
    assert_eq!(
        STANDARD.decode(encoded).unwrap(),
        format!("{CLIENT_ID}:{CLIENT_SECRET}").as_bytes()
    );
}

// --- ID token dengan JWKS palsu ------------------------------------------------------------

/// Fixture dengan verifier ID token yang memakai JWKS uji, bukan kunci langsung.
fn jwks_fixture() -> (Router, Arc<BffState>, Arc<FakeTokens>) {
    let (app, bff, tokens) = tenancy_app_fixture();
    (tenancy_router(app), bff, tokens)
}

fn tenancy_app_fixture() -> (TenancyApp, Arc<BffState>, Arc<FakeTokens>) {
    let config = BffConfig::new(
        ISSUER,
        CLIENT_ID,
        CLIENT_SECRET,
        REDIRECT,
        AUTHZ,
        Duration::from_secs(3600),
    )
    .unwrap();
    let tokens = Arc::new(FakeTokens::default());
    let source: KeySource = Arc::new(|| Ok(JWKS_INITIAL.to_owned()));
    let id_verifier = Verifier::with_source(ISSUER, CLIENT_ID, source).unwrap();
    let bff = Arc::new(BffState::new(config, tokens.clone(), id_verifier));
    let store: SharedTenancy = Arc::new(Mutex::new(MemStore {
        snapshot: Tenancy::new().snapshot(),
    }));
    let api_verifier = Verifier::new(
        ISSUER,
        "plaesy-api",
        [("kid-1".to_owned(), Algorithm::RS256, key(PUBLIC_PEM))],
    );
    let app = TenancyApp {
        store,
        verifier: Arc::new(api_verifier),
        bff: BffSetup::Enabled(bff.clone()),
    };
    (app, bff, tokens)
}

/// Router tenancy dengan `/v1/tasks` palsu di proses yang sama, plus `/bff/ws` ke `/v1/ws` palsu.
fn realtime_fixture() -> (Router, Arc<FakeTokens>) {
    let (app, _bff, tokens) = tenancy_app_fixture();
    let api = Router::new().route("/v1/tasks", get(|| async { Json(json!({"tasks": []})) }));
    let ws = Router::new().route("/v1/ws", get(echo_handshake));
    let router = tenancy_router_with(app.clone(), api).merge(ws_proxy_routes(app, ws));
    (router, tokens)
}

/// Balasan palsu untuk handshake: memperlihatkan header yang sampai ke router WebSocket.
async fn echo_handshake(headers: HeaderMap) -> Json<Value> {
    let text = |name: header::HeaderName| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    Json(json!({
        "authorization": text(header::AUTHORIZATION),
        "cookie": text(header::COOKIE),
        "origin": text(header::ORIGIN),
    }))
}

/// Masuk lewat `/auth/login` dan `/auth/callback` dengan token akses `access`. Mengembalikan cookie.
async fn login_cookie(app: &Router, tokens: &FakeTokens, access: &str) -> String {
    let (state, nonce, _) = start_login(app).await;
    tokens.answer_tokens(
        id_token(&claims(ISSUER, CLIENT_ID, "alice", &nonce)),
        access,
    );
    let (status, headers, body) = call(
        app,
        "GET",
        &format!("/auth/callback?code=kode-uji&state={state}"),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::FOUND, "{body}");
    cookie_header(&session_value(&headers).unwrap())
}

#[tokio::test]
async fn ws_proxy_needs_a_session_and_hands_only_the_session_bearer_to_the_ws_router() {
    let (app, tokens) = realtime_fixture();
    let (status, _, body) = call(&app, "GET", "/bff/ws", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({"error": "unauthorized"}));

    let cookie = login_cookie(&app, &tokens, "access-ws").await;
    let client_bearer = format!("Bearer {}", access_token("alice"));
    let (status, _, body) = call(
        &app,
        "GET",
        "/bff/ws",
        &[
            ("cookie", cookie.as_str()),
            ("authorization", client_bearer.as_str()),
            ("origin", "http://localhost:8080"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Bearer dari sesi yang sampai ke router WS; cookie dan Authorization klien tidak ikut.
    assert_eq!(body["authorization"], json!("Bearer access-ws"));
    assert_eq!(body["cookie"], Value::Null);
    assert_eq!(body["origin"], json!("http://localhost:8080"));
}

#[tokio::test]
async fn proxy_serves_tasks_only_as_get_and_needs_the_session() {
    let (app, tokens) = realtime_fixture();
    let cookie = login_cookie(&app, &tokens, "access-task").await;
    let (status, _, body) = call(
        &app,
        "GET",
        "/bff/api/v1/tasks",
        &[("cookie", cookie.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"tasks": []}));

    // Hanya GET yang diizinkan; POST ke path yang sama ditolak proxy sebelum sampai ke API.
    let (status, _, body) = call(
        &app,
        "POST",
        "/bff/api/v1/tasks",
        &[("cookie", cookie.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, json!({"error": "not_found"}));

    let (status, _, _) = call(&app, "GET", "/bff/api/v1/tasks", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn id_token_is_checked_against_the_jwks_and_tokens_stay_on_the_server() {
    let (app, bff, tokens) = jwks_fixture();
    let (state, nonce, _) = start_login(&app).await;
    tokens.answer(Ok(id_token(&claims(ISSUER, CLIENT_ID, "alice", &nonce))));
    let (status, headers, body) = call(
        &app,
        "GET",
        &format!("/auth/callback?code=kode-uji&state={state}"),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::FOUND, "{body}");

    let session = session_value(&headers).unwrap();
    assert!(!session.contains("access-uji"));
    // Token akses disimpan di server, tidak di cookie dan tidak di respons.
    assert_eq!(
        bff.session_access_token(&session, Instant::now())
            .as_deref(),
        Some("access-uji")
    );
    assert!(!body.to_string().contains("access-uji"));
}

#[tokio::test]
async fn id_token_from_another_issuer_is_refused_even_with_a_valid_signature() {
    let (app, _bff, tokens) = jwks_fixture();
    let (state, nonce, _) = start_login(&app).await;
    let local = "http://127.0.0.1:8080/realms/plaesy-admin";
    tokens.answer(Ok(id_token(&claims(local, CLIENT_ID, "alice", &nonce))));
    let (status, headers, _) = call(
        &app,
        "GET",
        &format!("/auth/callback?code=kode-uji&state={state}"),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(session_value(&headers).is_none());
}

// --- Proxy /bff/api -------------------------------------------------------------------------

/// Login penuh dengan token akses tertentu. Mengembalikan router, nilai cookie, dan token CSRF.
async fn proxy_session(access: &str) -> (Router, String, String) {
    let (app, _bff, tokens) = jwks_fixture();
    let (state, nonce, _) = start_login(&app).await;
    tokens.answer_tokens(
        id_token(&claims(ISSUER, CLIENT_ID, "alice", &nonce)),
        access,
    );
    let (status, headers, body) = call(
        &app,
        "GET",
        &format!("/auth/callback?code=kode-uji&state={state}"),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::FOUND, "{body}");
    let cookie = cookie_header(&session_value(&headers).unwrap());
    let (_, _, session) = call(&app, "GET", "/auth/session", &[("cookie", cookie.as_str())]).await;
    let csrf = session["csrf"].as_str().unwrap().to_owned();
    (app, cookie, csrf)
}

#[tokio::test]
async fn proxy_forwards_the_session_bearer_to_the_api() {
    let (app, cookie, _) = proxy_session(&access_token("alice")).await;
    // Permintaan yang diizinkan sampai ke API: jawaban API sendiri yang kembali.
    let (status, _, body) = call(
        &app,
        "GET",
        "/bff/api/v1/tenancy/orgs",
        &[("cookie", cookie.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([]));

    let (status, _, body) = call(
        &app,
        "GET",
        "/bff/api/v1/tenancy/orgs/org-a/members",
        &[("cookie", cookie.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Jawaban dari API (`unknown_scope`), bukan dari proxy (`not_found`).
    assert_eq!(body, json!({"error": "unknown_scope"}));
}

#[tokio::test]
async fn proxy_uses_the_session_token_and_never_the_client_authorization() {
    // Token akses sesi tidak valid di API. Bearer yang valid dari klien tidak boleh menggantikannya.
    let (app, cookie, _) = proxy_session("access-uji").await;
    let client_bearer = format!("Bearer {}", access_token("alice"));
    let (status, headers, body) = call(
        &app,
        "GET",
        "/bff/api/v1/tenancy/orgs",
        &[
            ("cookie", cookie.as_str()),
            ("authorization", client_bearer.as_str()),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({"error": "unauthorized"}));
    // `WWW-Authenticate` hanya dikirim oleh API, jadi 401 ini berasal dari API.
    assert!(headers.get(header::WWW_AUTHENTICATE).is_some());
}

#[tokio::test]
async fn proxy_refuses_paths_and_methods_outside_the_allowlist() {
    let (app, cookie, csrf) = proxy_session(&access_token("alice")).await;
    for (method, path) in [
        ("GET", "/bff/api/v1/tenancy/bootstrap"),
        ("GET", "/bff/api/v1/tenancy/orgs/org-a/members/extra"),
        ("DELETE", "/bff/api/v1/tenancy/orgs"),
        ("GET", "/bff/api/v1/tenancy/../orgs"),
        ("GET", "/bff/api/v1/tenancy/orgs/"),
        ("POST", "/bff/api/v1/tenancy/orgs/org-a/workspaces"),
    ] {
        let (status, _, body) = call(
            &app,
            method,
            path,
            &[("cookie", cookie.as_str()), (CSRF_HEADER, csrf.as_str())],
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
        assert_eq!(body, json!({"error": "not_found"}), "{method} {path}");
    }
}

#[tokio::test]
async fn proxy_requires_a_session_and_a_bearer_alone_is_not_enough() {
    let (app, _bff, _tokens) = jwks_fixture();
    let bearer = format!("Bearer {}", access_token("alice"));
    let (status, _, body) = call(
        &app,
        "GET",
        "/bff/api/v1/tenancy/orgs",
        &[("authorization", bearer.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({"error": "unauthorized"}));
}

#[tokio::test]
async fn proxy_writes_need_the_csrf_token_even_when_a_bearer_is_sent() {
    let token = access_token("alice");
    let (app, cookie, csrf) = proxy_session(&token).await;
    let bearer = format!("Bearer {token}");
    let (status, _, body) = call_json(
        &app,
        "POST",
        "/bff/api/v1/tenancy/orgs",
        &[
            ("cookie", cookie.as_str()),
            ("authorization", bearer.as_str()),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({"error": "csrf_failed"}));

    // Dengan token CSRF yang benar, permintaan diteruskan. API menolak body kosong dengan 400.
    let (status, _, body) = call_json(
        &app,
        "POST",
        "/bff/api/v1/tenancy/orgs",
        &[("cookie", cookie.as_str()), (CSRF_HEADER, csrf.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_ne!(body, json!({"error": "csrf_failed"}));
}

#[test]
fn proxy_allowlist_matches_only_the_declared_method_and_shape() {
    assert_eq!(
        proxied_api_path(&Method::GET, "v1/tenancy/orgs"),
        Some("/v1/tenancy/orgs".to_owned())
    );
    assert_eq!(
        proxied_api_path(&Method::GET, "v1/tenancy/orgs/org-a/members"),
        Some("/v1/tenancy/orgs/org-a/members".to_owned())
    );
    assert_eq!(
        proxied_api_path(&Method::POST, "v1/tenancy/orgs/org-a/members"),
        Some("/v1/tenancy/orgs/org-a/members".to_owned())
    );
    assert!(proxied_api_path(&Method::DELETE, "v1/tenancy/orgs").is_none());
    assert!(proxied_api_path(&Method::POST, "v1/tenancy/orgs/org-a/workspaces").is_none());
    assert!(proxied_api_path(&Method::GET, "v1/tenancy/bootstrap").is_none());
    assert!(proxied_api_path(&Method::GET, "v1/tenancy/orgs/../members").is_none());
    assert!(proxied_api_path(&Method::GET, "v1/tenancy/orgs//members").is_none());
    assert!(proxied_api_path(&Method::GET, "v1/tenancy/orgs/a b/members").is_none());
    // Admin web role dan penugasan workspace: PUT hanya pada bentuk path yang dideklarasikan.
    assert_eq!(
        proxied_api_path(&Method::PUT, "v1/tenancy/workspaces/ws-a/roles/editor"),
        Some("/v1/tenancy/workspaces/ws-a/roles/editor".to_owned())
    );
    assert_eq!(
        proxied_api_path(&Method::PUT, "v1/tenancy/workspaces/ws-a/members/u-a"),
        Some("/v1/tenancy/workspaces/ws-a/members/u-a".to_owned())
    );
    assert!(proxied_api_path(&Method::PUT, "v1/tenancy/workspaces/ws-a/roles").is_none());
    assert!(proxied_api_path(&Method::PUT, "v1/tenancy/orgs/org-a/members/u-a").is_none());
    assert!(proxied_api_path(&Method::DELETE, "v1/tenancy/workspaces/ws-a/roles/editor").is_none());
    assert!(proxied_api_path(&Method::PUT, "v1/tenancy/bootstrap/x").is_none());
    // Tab Task: GET saja.
    assert_eq!(
        proxied_api_path(&Method::GET, "v1/tasks"),
        Some("/v1/tasks".to_owned())
    );
    assert!(proxied_api_path(&Method::POST, "v1/tasks").is_none());
    assert!(proxied_api_path(&Method::GET, "v1/tasks/x").is_none());
}

#[test]
fn forwarded_headers_keep_only_the_content_type_and_the_session_token() {
    let mut client = HeaderMap::new();
    client.insert(header::COOKIE, "__Host-plaesy_session=abc".parse().unwrap());
    client.insert(header::AUTHORIZATION, "Bearer dari-klien".parse().unwrap());
    client.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    client.insert(CSRF_HEADER, "csrf".parse().unwrap());
    let out = forwarded_headers(&client, "token-sesi");
    assert_eq!(out.get(header::AUTHORIZATION).unwrap(), "Bearer token-sesi");
    assert_eq!(out.get(header::CONTENT_TYPE).unwrap(), "application/json");
    assert!(out.get(header::COOKIE).is_none());
    assert!(out.get(CSRF_HEADER).is_none());
    assert_eq!(out.len(), 2);
}

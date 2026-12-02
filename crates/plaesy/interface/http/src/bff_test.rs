//! Tes BFF terhadap issuer palsu dan kunci uji. Tidak ada tes yang menghubungi identity provider
//! nyata, dan tes ini tidak membuktikan login nyata berfungsi.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::{to_bytes, Body};
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::Router;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use jsonwebtoken::{encode, Algorithm, DecodingKey, EncodingKey, Header};
use plaesy_domain_identity::tenancy::{Snapshot, Tenancy};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

use super::{BffConfig, BffState, TokenEndpoint, CSRF_HEADER, LOGIN_TTL, SESSION_COOKIE};
use crate::auth::Verifier;
use crate::tenancy::{tenancy_router, SharedTenancy, TenancyApp, TenancyStorage};

// Issuer palsu dan nilai uji. Bukan nilai produksi; semuanya UNKNOWN sampai pemilik mengisinya.
const ISSUER: &str = "https://auth.example.test/realms/plaesy";
const AUTHZ: &str = "https://auth.example.test/realms/plaesy/protocol/openid-connect/auth";
const CLIENT_ID: &str = "plaesy-admin";
const CLIENT_SECRET: &str = "uji-rahasia-0123456789";
const REDIRECT: &str = "https://admin.example.test/callback";
const PRIVATE_PEM: &[u8] = include_bytes!("testdata/auth/private.pem");
const PUBLIC_PEM: &[u8] = include_bytes!("testdata/auth/public.pem");

/// Token endpoint palsu: merekam argumen yang dikirim dan mengembalikan jawaban yang disiapkan.
#[derive(Default)]
struct FakeTokens {
    reply: Mutex<Option<Result<String, String>>>,
    seen: Mutex<Vec<(String, String, String)>>,
}

impl FakeTokens {
    fn answer(&self, reply: Result<String, String>) {
        *self.reply.lock().unwrap() = Some(reply);
    }
}

impl TokenEndpoint for FakeTokens {
    fn exchange_code(
        &self,
        code: &str,
        code_verifier: &str,
        redirect_uri: &str,
    ) -> Result<String, String> {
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
        bff: Some(bff.clone()),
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
        bff: None,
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
        assert_eq!(body, json!({"error": "sign_in_not_configured"}));
    }
}

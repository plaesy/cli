use super::KeySource;
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use jsonwebtoken::{encode, EncodingKey, Header};
use serde_json::json;

// Kunci uji (lihat testdata/auth/README.txt). Bukan rahasia produksi.
const PRIVATE_PEM: &[u8] = include_bytes!("testdata/auth/private.pem");
const PUBLIC_PEM: &[u8] = include_bytes!("testdata/auth/public.pem");

const ISSUER: &str = "https://auth.example.test/realms/plaesy";
const AUDIENCE: &str = "plaesy-api";

fn verifier() -> Verifier {
    let key = DecodingKey::from_rsa_pem(PUBLIC_PEM).unwrap();
    Verifier::new(
        ISSUER,
        AUDIENCE,
        [("kid-1".to_owned(), Algorithm::RS256, key)],
    )
}

fn sign(kid: &str, claims: serde_json::Value) -> String {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some(kid.to_owned());
    let key = EncodingKey::from_rsa_pem(PRIVATE_PEM).unwrap();
    encode(&header, &claims, &key).unwrap()
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn valid_claims() -> serde_json::Value {
    json!({
        "iss": ISSUER,
        "aud": AUDIENCE,
        "sub": "alice-sub",
        "exp": now() + 300,
        "iat": now(),
    })
}

#[test]
fn valid_token_yields_subject() {
    let token = sign("kid-1", valid_claims());
    assert_eq!(verifier().verify(&token), Ok("alice-sub".to_owned()));
}

#[test]
fn empty_token_is_missing() {
    assert_eq!(verifier().verify(""), Err(AuthError::Missing));
}

#[test]
fn wrong_audience_is_rejected() {
    let mut claims = valid_claims();
    claims["aud"] = json!("another-api");
    let token = sign("kid-1", claims);
    assert_eq!(verifier().verify(&token), Err(AuthError::Invalid));
}

#[test]
fn wrong_issuer_is_rejected() {
    let mut claims = valid_claims();
    claims["iss"] = json!("https://evil.example.test/realms/x");
    let token = sign("kid-1", claims);
    assert_eq!(verifier().verify(&token), Err(AuthError::Invalid));
}

#[test]
fn expired_token_is_rejected() {
    let mut claims = valid_claims();
    claims["exp"] = json!(now() - 3600);
    let token = sign("kid-1", claims);
    assert_eq!(verifier().verify(&token), Err(AuthError::Invalid));
}

#[test]
fn missing_subject_is_rejected() {
    let mut claims = valid_claims();
    claims.as_object_mut().unwrap().remove("sub");
    let token = sign("kid-1", claims);
    assert_eq!(verifier().verify(&token), Err(AuthError::Invalid));
}

#[test]
fn unknown_key_id_is_rejected() {
    let token = sign("kid-unknown", valid_claims());
    assert_eq!(verifier().verify(&token), Err(AuthError::Invalid));
}

#[test]
fn unsigned_token_is_rejected() {
    // alg "none": header dan payload tanpa tanda tangan.
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"none","typ":"JWT","kid":"kid-1"}"#);
    let payload = URL_SAFE_NO_PAD.encode(valid_claims().to_string());
    let token = format!("{header}.{payload}.");
    assert_eq!(verifier().verify(&token), Err(AuthError::Invalid));
}

#[test]
fn tampered_payload_is_rejected() {
    let token = sign("kid-1", valid_claims());
    let mut parts: Vec<&str> = token.split('.').collect();
    let forged = URL_SAFE_NO_PAD.encode(
        json!({"iss": ISSUER, "aud": AUDIENCE, "sub": "mallory", "exp": now() + 300}).to_string(),
    );
    parts[1] = &forged;
    let tampered = parts.join(".");
    assert_eq!(verifier().verify(&tampered), Err(AuthError::Invalid));
}

const JWKS_ROTATED: &str = include_str!("testdata/auth/jwks-rotated.json");
const JWKS_INITIAL: &str = include_str!("testdata/auth/jwks.json");

/// Sumber JWKS yang isinya bisa diganti saat test, untuk meniru rotasi atau issuer yang mati.
fn controllable_source(
    initial: &str,
) -> (
    KeySource,
    std::sync::Arc<std::sync::Mutex<Result<String, String>>>,
) {
    let state = std::sync::Arc::new(std::sync::Mutex::new(Ok(initial.to_owned())));
    let handle = state.clone();
    let source: KeySource = std::sync::Arc::new(move || handle.lock().unwrap().clone());
    (source, state)
}

#[test]
fn refresh_adopts_rotated_key_and_drops_old_one() {
    let (source, state) = controllable_source(JWKS_INITIAL);
    let verifier = Verifier::with_source(ISSUER, AUDIENCE, source).unwrap();
    assert_eq!(
        verifier.verify(&sign("kid-1", valid_claims())),
        Ok("alice-sub".to_owned())
    );

    *state.lock().unwrap() = Ok(JWKS_ROTATED.to_owned());
    verifier.refresh().unwrap();

    assert_eq!(
        verifier.verify(&sign("kid-2", valid_claims())),
        Ok("alice-sub".to_owned())
    );
    assert_eq!(
        verifier.verify(&sign("kid-1", valid_claims())),
        Err(AuthError::Invalid)
    );
}

#[test]
fn failed_refresh_keeps_last_good_keys() {
    let (source, state) = controllable_source(JWKS_INITIAL);
    let verifier = Verifier::with_source(ISSUER, AUDIENCE, source).unwrap();

    *state.lock().unwrap() = Err("issuer tidak terjangkau".to_owned());
    assert!(verifier.refresh().is_err());

    assert_eq!(
        verifier.verify(&sign("kid-1", valid_claims())),
        Ok("alice-sub".to_owned())
    );
}

#[test]
fn verifier_without_source_cannot_refresh() {
    let verifier = verifier();
    assert!(verifier.refresh().is_err());
}

#[test]
fn startup_fails_when_initial_jwks_is_unavailable() {
    let (source, _state) = controllable_source("bukan json");
    assert!(Verifier::with_source(ISSUER, AUDIENCE, source).is_err());
}

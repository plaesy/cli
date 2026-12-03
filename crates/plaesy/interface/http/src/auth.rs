//! Verifikasi access token OAuth 2.0 / OpenID Connect (JWT, RFC 9068). Modul ini tidak menerbitkan
//! token; token dibuat identity provider (misalnya Keycloak). Identitas pemanggil adalah `sub`.
//!
//! Aturan: algoritma hanya dari daftar izin (RS256, ES256), `alg` di header harus sama dengan
//! algoritma kunci yang dipilih lewat `kid`, dan `iss`, `aud`, `exp`, serta `sub` wajib ada dan
//! cocok. `none` dan HS* ditolak.
//!
//! Pembaruan kunci otomatis: JWKS diambil ulang secara berkala ([`REFRESH_INTERVAL`]). Bila token
//! datang dengan `kid` yang belum dikenal, pembaruan dipicu di latar belakang, dibatasi sekali per
//! [`MISS_COOLDOWN`]. Kegagalan pembaruan tidak menghapus kunci lama; kegagalan itu dicatat ke
//! stderr. Permintaan dengan `kid` baru ditolak sampai pembaruan berikutnya selesai.

use std::collections::HashMap;
use std::sync::{Arc, RwLock, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use std::sync::atomic::{AtomicU64, Ordering};

/// Algoritma yang diizinkan. Di luar daftar ini token ditolak.
pub const ALLOWED_ALGORITHMS: &[Algorithm] = &[Algorithm::RS256, Algorithm::ES256];

/// Toleransi selisih jam antara server dan issuer, dalam detik.
const LEEWAY_SECS: u64 = 30;

/// Jarak pengambilan JWKS berkala.
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(300);

/// Jeda minimum antara dua pembaruan yang dipicu oleh `kid` yang tidak dikenal.
pub const MISS_COOLDOWN: Duration = Duration::from_secs(60);

/// Sumber JWKS: mengembalikan dokumen JWKS sebagai teks.
pub type KeySource = Arc<dyn Fn() -> Result<String, String> + Send + Sync>;

/// Alasan token ditolak. Sengaja tidak merinci penyebabnya ke pemanggil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthError {
    /// Tidak ada token.
    Missing,
    /// Token tidak valid.
    Invalid,
}

#[derive(Debug, Deserialize)]
struct Claims {
    sub: String,
}

type KeyMap = HashMap<String, (Algorithm, DecodingKey)>;

struct Inner {
    issuer: String,
    audience: String,
    keys: RwLock<KeyMap>,
    source: Option<KeySource>,
    /// Waktu (detik Unix) terakhir pembaruan dimulai, untuk membatasi frekuensinya.
    last_attempt: AtomicU64,
}

/// Memeriksa access token terhadap satu issuer dan satu audience. Murah untuk di-clone.
#[derive(Clone)]
pub struct Verifier {
    inner: Arc<Inner>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Membaca dokumen JWKS menjadi peta `kid -> (algoritma, kunci)`. Kunci tanpa `kid`, atau dengan
/// algoritma di luar daftar izin, dilewati.
fn parse_jwks(jwks_json: &str) -> Result<KeyMap, String> {
    let set: JwkSet = serde_json::from_str(jwks_json).map_err(|e| e.to_string())?;
    let mut keys = HashMap::new();
    for jwk in &set.keys {
        let Some(kid) = jwk.common.key_id.clone() else {
            continue;
        };
        let alg = match jwk.common.key_algorithm {
            Some(jsonwebtoken::jwk::KeyAlgorithm::RS256) => Algorithm::RS256,
            Some(jsonwebtoken::jwk::KeyAlgorithm::ES256) => Algorithm::ES256,
            _ => continue,
        };
        if let Ok(key) = DecodingKey::from_jwk(jwk) {
            keys.insert(kid, (alg, key));
        }
    }
    Ok(keys)
}

impl Verifier {
    /// Membuat verifier dari kunci yang sudah dikenali (kid, algoritma, kunci publik). Tanpa
    /// sumber JWKS, sehingga tidak ada pembaruan otomatis.
    #[must_use]
    pub fn new(
        issuer: impl Into<String>,
        audience: impl Into<String>,
        keys: impl IntoIterator<Item = (String, Algorithm, DecodingKey)>,
    ) -> Self {
        let map = keys
            .into_iter()
            .map(|(kid, alg, key)| (kid, (alg, key)))
            .collect();
        Self {
            inner: Arc::new(Inner {
                issuer: issuer.into(),
                audience: audience.into(),
                keys: RwLock::new(map),
                source: None,
                last_attempt: AtomicU64::new(now_secs()),
            }),
        }
    }

    /// Membuat verifier dengan sumber JWKS dan pembaruan otomatis. Kunci awal diambil sekarang;
    /// kalau gagal, konstruksi ditolak supaya server tidak mulai tanpa kunci.
    ///
    /// # Errors
    ///
    /// Bila sumber gagal atau JWKS tidak bisa dibaca.
    pub fn with_source(
        issuer: impl Into<String>,
        audience: impl Into<String>,
        source: KeySource,
    ) -> Result<Self, String> {
        let initial = parse_jwks(&source()?)?;
        let inner = Arc::new(Inner {
            issuer: issuer.into(),
            audience: audience.into(),
            keys: RwLock::new(initial),
            source: Some(source),
            last_attempt: AtomicU64::new(now_secs()),
        });
        spawn_periodic_refresh(Arc::downgrade(&inner));
        Ok(Self { inner })
    }

    /// Mengambil ulang JWKS dari sumber dan mengganti kunci. Kunci lama tetap dipakai bila gagal.
    ///
    /// # Errors
    ///
    /// Bila tidak ada sumber, atau sumber/JWKS gagal dibaca.
    pub fn refresh(&self) -> Result<(), String> {
        let source = self
            .inner
            .source
            .as_ref()
            .ok_or_else(|| "verifier ini tidak punya sumber JWKS".to_owned())?;
        self.inner.last_attempt.store(now_secs(), Ordering::Relaxed);
        let keys = parse_jwks(&source()?)?;
        let mut guard = self
            .inner
            .keys
            .write()
            .map_err(|_| "kunci terkunci".to_owned())?;
        *guard = keys;
        Ok(())
    }

    /// Memeriksa token dan mengembalikan `sub`.
    ///
    /// # Errors
    ///
    /// [`AuthError::Missing`] bila `token` kosong, [`AuthError::Invalid`] untuk semua penolakan lain.
    pub fn verify(&self, token: &str) -> Result<String, AuthError> {
        self.verify_with::<Claims>(token).map(|claims| claims.sub)
    }

    /// Memeriksa token dan mengembalikan seluruh klaim, termasuk `nonce`. Dipakai untuk ID token.
    /// Pemeriksaan yang sama dengan [`Verifier::verify`] berlaku, dan `sub` harus berupa teks.
    ///
    /// # Errors
    ///
    /// [`AuthError::Missing`] bila `token` kosong, [`AuthError::Invalid`] untuk semua penolakan lain.
    pub fn verify_claims(
        &self,
        token: &str,
    ) -> Result<serde_json::Map<String, serde_json::Value>, AuthError> {
        let claims: serde_json::Map<String, serde_json::Value> = self.verify_with(token)?;
        match claims.get("sub") {
            Some(serde_json::Value::String(_)) => Ok(claims),
            _ => Err(AuthError::Invalid),
        }
    }

    fn verify_with<T: serde::de::DeserializeOwned>(&self, token: &str) -> Result<T, AuthError> {
        if token.is_empty() {
            return Err(AuthError::Missing);
        }
        let header = decode_header(token).map_err(|_| AuthError::Invalid)?;
        if !ALLOWED_ALGORITHMS.contains(&header.alg) {
            return Err(AuthError::Invalid);
        }
        let kid = header.kid.ok_or(AuthError::Invalid)?;

        let found = {
            let keys = self.inner.keys.read().map_err(|_| AuthError::Invalid)?;
            keys.get(&kid).cloned()
        };
        let Some((key_alg, key)) = found else {
            self.refresh_on_unknown_kid();
            return Err(AuthError::Invalid);
        };
        if key_alg != header.alg {
            return Err(AuthError::Invalid);
        }

        let mut validation = Validation::new(header.alg);
        validation.set_issuer(&[self.inner.issuer.as_str()]);
        validation.set_audience(&[self.inner.audience.as_str()]);
        validation.leeway = LEEWAY_SECS;
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);

        decode::<T>(token, &key, &validation)
            .map(|data| data.claims)
            .map_err(|_| AuthError::Invalid)
    }

    /// Memicu pembaruan di latar belakang bila `kid` tidak dikenal. Tidak menunggu, dan dibatasi
    /// oleh [`MISS_COOLDOWN`] agar satu klien tidak bisa memaksa pengambilan terus-menerus.
    fn refresh_on_unknown_kid(&self) {
        if self.inner.source.is_none() {
            return;
        }
        let last = self.inner.last_attempt.load(Ordering::Relaxed);
        if now_secs().saturating_sub(last) < MISS_COOLDOWN.as_secs() {
            return;
        }
        let weak = Arc::downgrade(&self.inner);
        std::thread::spawn(move || {
            if let Some(inner) = weak.upgrade() {
                let verifier = Verifier { inner };
                if let Err(error) = verifier.refresh() {
                    eprintln!("pembaruan JWKS gagal (kunci lama tetap dipakai): {error}");
                }
            }
        });
    }
}

/// Thread latar belakang yang mengambil ulang JWKS berkala. Berhenti sendiri setelah verifier
/// tidak dipakai lagi.
fn spawn_periodic_refresh(weak: Weak<Inner>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(REFRESH_INTERVAL);
        let Some(inner) = weak.upgrade() else {
            return;
        };
        let verifier = Verifier { inner };
        if let Err(error) = verifier.refresh() {
            eprintln!("pembaruan JWKS gagal (kunci lama tetap dipakai): {error}");
        }
    });
}

#[cfg(test)]
#[path = "auth_test.rs"]
mod auth_test;

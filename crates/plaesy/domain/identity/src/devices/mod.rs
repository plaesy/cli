//! Perangkat dan token klien (backend plan, slice 3). Murni: tanpa I/O. Entropi dan jam dibawa
//! pemanggil. Modul ini memutuskan hash, masa berlaku, rotasi, pencabutan, dan penukaran kode pairing.
//! Hanya hash yang disimpan; token dan kode pairing berbentuk plaintext hanya sekali saat dibuat.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

/// Awalan token perangkat. Memudahkan pemindai secret mendeteksi kebocoran.
pub const TOKEN_PREFIX: &str = "plt_";
/// Awalan kode pairing.
pub const PAIRING_PREFIX: &str = "PAIR-";
/// Masa berlaku kode pairing, dalam detik (5 menit).
pub const PAIRING_TTL_SECS: u64 = 300;
/// Masa berlaku default token perangkat, dalam detik (90 hari).
pub const DEFAULT_TOKEN_TTL_SECS: u64 = 90 * 24 * 60 * 60;
/// Token lama tetap berlaku selama ini setelah rotasi, dalam detik.
pub const ROTATION_GRACE_SECS: u64 = 300;
/// Alfabet kode pairing tanpa 0, O, 1, I, L, dan U agar mudah dibaca dan diketik.
const PAIRING_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTVWXYZ23456789";
/// Jumlah karakter kode pairing (sekitar 59 bit).
const PAIRING_LEN: usize = 12;

/// Izin satu project. Dipakai authz pada slice 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Permission {
    Read,
    Write,
}

/// Cakupan perangkat: satu project dengan izinnya.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scope {
    pub project: String,
    pub permissions: Vec<Permission>,
}

impl Scope {
    /// Membaca `prj_<id>:read,write`. Project harus berbentuk `prj_` diikuti 1 sampai 58 `[a-z0-9]`.
    ///
    /// # Errors
    ///
    /// Format project atau izin tidak dikenal.
    pub fn parse(text: &str) -> Result<Self, String> {
        let (project, permissions) = text
            .split_once(':')
            .ok_or_else(|| format!("cakupan {text:?} harus berbentuk prj_<id>:read[,write]"))?;
        validate_project_id(project)?;
        let mut parsed = Vec::new();
        for name in permissions.split(',') {
            let permission = match name.trim() {
                "read" => Permission::Read,
                "write" => Permission::Write,
                other => return Err(format!("izin {other:?} tidak dikenal (read atau write)")),
            };
            if !parsed.contains(&permission) {
                parsed.push(permission);
            }
        }
        if parsed.is_empty() {
            return Err(format!("cakupan {text:?} tanpa izin"));
        }
        Ok(Self {
            project: project.to_owned(),
            permissions: parsed,
        })
    }
}

/// Memeriksa bentuk id project: `prj_` diikuti 1 sampai 58 karakter `[a-z0-9]`.
///
/// # Errors
///
/// Bentuk id tidak sesuai.
pub fn validate_project_id(project: &str) -> Result<(), String> {
    let suffix = project
        .strip_prefix("prj_")
        .ok_or_else(|| format!("id project {project:?} harus diawali prj_"))?;
    let valid = (1..=58).contains(&suffix.len())
        && suffix
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
    if valid {
        Ok(())
    } else {
        Err(format!(
            "id project {project:?} tidak valid (prj_ diikuti 1 sampai 58 karakter a-z atau 0-9)"
        ))
    }
}

/// Satu perangkat yang terdaftar. Hanya hash token yang disimpan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub label: String,
    pub scopes: Vec<Scope>,
    pub token_hash: String,
    pub token_expires_at: u64,
    pub previous_hash: Option<String>,
    pub previous_valid_until: u64,
    pub revoked_at: Option<u64>,
}

/// Kode pairing sekali pakai. Hanya hash kode yang disimpan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pairing {
    pub code_hash: String,
    pub expires_at: u64,
    pub scopes: Vec<Scope>,
    pub redeemed_at: Option<u64>,
}

/// Alasan token tidak diterima. Pemanggil menjawab keduanya dengan 401 yang sama, kecuali kedaluwarsa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthError {
    Unknown,
    Expired,
    Revoked,
}

/// Kode pairing ditolak. Penyebabnya sengaja tidak dibedakan ke pemanggil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairingError;

/// Galat dari penyimpanan perangkat, dalam bentuk teks untuk dicatat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceStoreError(pub String);

/// Port penyimpanan perangkat. Implementasi ada di adapter.
pub trait DeviceStore {
    /// Menyimpan atau menimpa perangkat.
    fn put_device(&self, device: &Device) -> Result<(), DeviceStoreError>;
    /// Mengambil perangkat berdasarkan id.
    fn get_device(&self, id: &str) -> Result<Option<Device>, DeviceStoreError>;
    /// Semua perangkat, terurut menurut id.
    fn list_devices(&self) -> Result<Vec<Device>, DeviceStoreError>;
    /// Menyimpan kode pairing yang baru dibuat.
    fn put_pairing(&self, pairing: &Pairing) -> Result<(), DeviceStoreError>;
    /// Menandai kode pairing terpakai secara atomik bila masih berlaku, lalu mengembalikan cakupannya.
    /// `Ok(None)` berarti kode tidak ada, sudah terpakai, atau kedaluwarsa.
    fn redeem_pairing(
        &self,
        code_hash: &str,
        now: u64,
    ) -> Result<Option<Vec<Scope>>, DeviceStoreError>;
}

/// Hash SHA-256 heksadesimal dari sebuah rahasia.
#[must_use]
pub fn hash_secret(secret: &str) -> String {
    let digest = Sha256::digest(secret.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        // Menulis ke String tidak pernah gagal.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Perbandingan yang waktunya tidak bergantung pada posisi byte yang berbeda.
#[must_use]
pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

/// Token dari 32 byte entropi: `plt_` diikuti 64 heksadesimal.
#[must_use]
pub fn token_from_entropy(entropy: &[u8; 32]) -> String {
    format!("{TOKEN_PREFIX}{}", hex(entropy))
}

/// Id perangkat dari 6 byte entropi: `dev_` diikuti 12 heksadesimal.
#[must_use]
pub fn device_id_from_entropy(entropy: &[u8; 6]) -> String {
    format!("dev_{}", hex(entropy))
}

/// Kode pairing dari entropi. Byte di atas 239 dibuang agar distribusi huruf seragam.
/// `None` bila entropi tidak cukup untuk 12 karakter.
#[must_use]
pub fn pairing_code_from_entropy(entropy: &[u8]) -> Option<String> {
    let alphabet = PAIRING_ALPHABET.len();
    let limit = (256 / alphabet) * alphabet;
    let mut code = String::with_capacity(PAIRING_PREFIX.len() + PAIRING_LEN);
    code.push_str(PAIRING_PREFIX);
    let mut taken = 0;
    for &byte in entropy {
        if usize::from(byte) >= limit {
            continue;
        }
        code.push(char::from(PAIRING_ALPHABET[usize::from(byte) % alphabet]));
        taken += 1;
        if taken == PAIRING_LEN {
            return Some(code);
        }
    }
    None
}

/// Membentuk kode pairing dari teks yang diketik: tanpa spasi di ujung dan huruf besar.
#[must_use]
pub fn normalize_pairing_code(code: &str) -> String {
    code.trim().to_ascii_uppercase()
}

/// Membuat catatan pairing untuk kode `code` yang berlaku mulai `now`.
#[must_use]
pub fn new_pairing(code: &str, scopes: Vec<Scope>, now: u64) -> Pairing {
    Pairing {
        code_hash: hash_secret(&normalize_pairing_code(code)),
        expires_at: now.saturating_add(PAIRING_TTL_SECS),
        scopes,
        redeemed_at: None,
    }
}

/// Menandai kode pairing terpakai bila kode cocok, belum terpakai, dan masih berlaku.
///
/// # Errors
///
/// [`PairingError`] untuk semua kegagalan, supaya penyebabnya tidak bocor.
pub fn redeem_pairing(pairing: &mut Pairing, code: &str, now: u64) -> Result<(), PairingError> {
    let presented = hash_secret(&normalize_pairing_code(code));
    let matches = constant_time_eq(presented.as_bytes(), pairing.code_hash.as_bytes());
    if !matches || pairing.redeemed_at.is_some() || now >= pairing.expires_at {
        return Err(PairingError);
    }
    pairing.redeemed_at = Some(now);
    Ok(())
}

/// Membuat perangkat baru dengan token awal yang berlaku `ttl` detik.
#[must_use]
pub fn enroll(
    id: &str,
    label: &str,
    scopes: Vec<Scope>,
    token: &str,
    now: u64,
    ttl: u64,
) -> Device {
    Device {
        id: id.to_owned(),
        label: label.to_owned(),
        scopes,
        token_hash: hash_secret(token),
        token_expires_at: now.saturating_add(ttl),
        previous_hash: None,
        previous_valid_until: 0,
        revoked_at: None,
    }
}

/// Memeriksa token yang dikirim. Token saat ini berlaku sampai `token_expires_at`. Token sebelum
/// rotasi berlaku sampai `previous_valid_until`.
///
/// # Errors
///
/// [`AuthError::Revoked`] bila perangkat dicabut, [`AuthError::Expired`] bila token kedaluwarsa,
/// dan [`AuthError::Unknown`] bila token tidak cocok dengan yang tersimpan.
pub fn authenticate(device: &Device, presented: &str, now: u64) -> Result<(), AuthError> {
    if device.revoked_at.is_some() {
        return Err(AuthError::Revoked);
    }
    let hash = hash_secret(presented);
    if constant_time_eq(hash.as_bytes(), device.token_hash.as_bytes()) {
        return if now < device.token_expires_at {
            Ok(())
        } else {
            Err(AuthError::Expired)
        };
    }
    if let Some(previous) = &device.previous_hash {
        if constant_time_eq(hash.as_bytes(), previous.as_bytes()) {
            return if now < device.previous_valid_until {
                Ok(())
            } else {
                Err(AuthError::Expired)
            };
        }
    }
    Err(AuthError::Unknown)
}

/// Mengganti token. Token lama tetap berlaku selama [`ROTATION_GRACE_SECS`].
///
/// # Errors
///
/// [`AuthError::Revoked`] bila perangkat sudah dicabut.
pub fn rotate(device: &mut Device, new_token: &str, now: u64, ttl: u64) -> Result<(), AuthError> {
    if device.revoked_at.is_some() {
        return Err(AuthError::Revoked);
    }
    device.previous_hash = Some(device.token_hash.clone());
    device.previous_valid_until = now.saturating_add(ROTATION_GRACE_SECS);
    device.token_hash = hash_secret(new_token);
    device.token_expires_at = now.saturating_add(ttl);
    Ok(())
}

/// Mencabut perangkat. Pencabutan berlaku pada permintaan berikutnya; pencabutan ulang tidak mengubah waktunya.
pub fn revoke(device: &mut Device, now: u64) {
    if device.revoked_at.is_none() {
        device.revoked_at = Some(now);
    }
}

/// Menukar kode pairing menjadi perangkat baru dan token awal. Entropi dibawa pemanggil.
/// `Ok(None)` berarti kode ditolak (salah, sudah terpakai, atau kedaluwarsa), tanpa rincian.
///
/// # Errors
///
/// Galat penyimpanan.
pub fn exchange(
    store: &dyn DeviceStore,
    code: &str,
    id_entropy: &[u8; 6],
    token_entropy: &[u8; 32],
    now: u64,
) -> Result<Option<(Device, String)>, DeviceStoreError> {
    let code_hash = hash_secret(&normalize_pairing_code(code));
    let Some(scopes) = store.redeem_pairing(&code_hash, now)? else {
        return Ok(None);
    };
    let id = device_id_from_entropy(id_entropy);
    let token = token_from_entropy(token_entropy);
    let device = enroll(
        &id,
        "perangkat",
        scopes,
        &token,
        now,
        DEFAULT_TOKEN_TTL_SECS,
    );
    store.put_device(&device)?;
    Ok(Some((device, token)))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Menulis ke String tidak pernah gagal.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
#[path = "devices_test.rs"]
mod devices_test;

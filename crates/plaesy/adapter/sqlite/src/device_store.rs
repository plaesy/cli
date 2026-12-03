//! Penyimpanan perangkat dan kode pairing di SQLite (port `DeviceStore` dari domain identity).
//! `redeem_pairing` menandai kode terpakai dalam satu pernyataan UPDATE di bawah kunci koneksi,
//! sehingga dua penukaran serentak tidak bisa memakai kode yang sama.

use crate::SqliteStore;
use plaesy_domain_identity::devices::{Device, DeviceStore, DeviceStoreError, Pairing, Scope};
use rusqlite::{params, OptionalExtension, Row};

fn store_error(error: &rusqlite::Error) -> DeviceStoreError {
    DeviceStoreError(error.to_string())
}

fn lock_error() -> DeviceStoreError {
    DeviceStoreError("koneksi terkunci karena panik sebelumnya".to_owned())
}

fn to_i64(value: u64) -> Result<i64, DeviceStoreError> {
    i64::try_from(value).map_err(|_| DeviceStoreError(format!("waktu {value} di luar jangkauan")))
}

/// Nilai waktu yang tersimpan tidak pernah negatif; nilai negatif dibaca sebagai 0.
fn from_stored(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

fn encode_scopes(scopes: &[Scope]) -> Result<String, DeviceStoreError> {
    serde_json::to_string(scopes)
        .map_err(|e| DeviceStoreError(format!("cakupan tidak bisa ditulis: {e}")))
}

fn decode_scopes(raw: &str) -> Result<Vec<Scope>, DeviceStoreError> {
    serde_json::from_str(raw).map_err(|e| DeviceStoreError(format!("cakupan rusak: {e}")))
}

/// Membaca baris perangkat. Cakupan dibaca sebagai teks dan diurai setelah keluar dari baris,
/// supaya galat JSON tidak perlu diubah menjadi galat SQLite.
fn device_row(row: &Row<'_>) -> rusqlite::Result<(Device, String)> {
    let scopes: String = row.get(2)?;
    let device = Device {
        id: row.get(0)?,
        label: row.get(1)?,
        scopes: Vec::new(),
        token_hash: row.get(3)?,
        token_expires_at: from_stored(row.get(4)?),
        previous_hash: row.get(5)?,
        previous_valid_until: from_stored(row.get(6)?),
        revoked_at: row.get::<_, Option<i64>>(7)?.map(from_stored),
    };
    Ok((device, scopes))
}

fn with_scopes((mut device, raw): (Device, String)) -> Result<Device, DeviceStoreError> {
    device.scopes = decode_scopes(&raw)?;
    Ok(device)
}

const DEVICE_COLUMNS: &str = "id, label, scopes, token_hash, token_expires_at, previous_hash, previous_valid_until, revoked_at";

impl DeviceStore for SqliteStore {
    fn put_device(&self, device: &Device) -> Result<(), DeviceStoreError> {
        let scopes = encode_scopes(&device.scopes)?;
        let token_expires_at = to_i64(device.token_expires_at)?;
        let previous_valid_until = to_i64(device.previous_valid_until)?;
        let revoked_at = device.revoked_at.map(to_i64).transpose()?;
        let conn = self.conn.lock().map_err(|_| lock_error())?;
        conn.execute(
            "INSERT INTO devices (id, label, scopes, token_hash, token_expires_at, previous_hash, previous_valid_until, revoked_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (id) DO UPDATE SET
                 label = excluded.label,
                 scopes = excluded.scopes,
                 token_hash = excluded.token_hash,
                 token_expires_at = excluded.token_expires_at,
                 previous_hash = excluded.previous_hash,
                 previous_valid_until = excluded.previous_valid_until,
                 revoked_at = excluded.revoked_at",
            params![
                device.id,
                device.label,
                scopes,
                device.token_hash,
                token_expires_at,
                device.previous_hash,
                previous_valid_until,
                revoked_at
            ],
        )
        .map(|_| ())
        .map_err(|e| store_error(&e))
    }

    fn get_device(&self, id: &str) -> Result<Option<Device>, DeviceStoreError> {
        let conn = self.conn.lock().map_err(|_| lock_error())?;
        let row = conn
            .query_row(
                &format!("SELECT {DEVICE_COLUMNS} FROM devices WHERE id = ?1"),
                params![id],
                device_row,
            )
            .optional()
            .map_err(|e| store_error(&e))?;
        row.map(with_scopes).transpose()
    }

    fn list_devices(&self) -> Result<Vec<Device>, DeviceStoreError> {
        let conn = self.conn.lock().map_err(|_| lock_error())?;
        let mut statement = conn
            .prepare(&format!("SELECT {DEVICE_COLUMNS} FROM devices ORDER BY id"))
            .map_err(|e| store_error(&e))?;
        let rows = statement
            .query_map([], device_row)
            .map_err(|e| store_error(&e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| store_error(&e))?;
        rows.into_iter().map(with_scopes).collect()
    }

    fn put_pairing(&self, pairing: &Pairing) -> Result<(), DeviceStoreError> {
        let scopes = encode_scopes(&pairing.scopes)?;
        let expires_at = to_i64(pairing.expires_at)?;
        let conn = self.conn.lock().map_err(|_| lock_error())?;
        conn.execute(
            "INSERT INTO pairings (code_hash, expires_at, scopes, redeemed_at) VALUES (?1, ?2, ?3, NULL)",
            params![pairing.code_hash, expires_at, scopes],
        )
        .map(|_| ())
        .map_err(|e| store_error(&e))
    }

    fn redeem_pairing(
        &self,
        code_hash: &str,
        now: u64,
    ) -> Result<Option<Vec<Scope>>, DeviceStoreError> {
        let now = to_i64(now)?;
        let conn = self.conn.lock().map_err(|_| lock_error())?;
        // Aturan yang sama dengan `devices::redeem_pairing`: belum terpakai dan now < expires_at.
        let changed = conn
            .execute(
                "UPDATE pairings SET redeemed_at = ?1
                 WHERE code_hash = ?2 AND redeemed_at IS NULL AND expires_at > ?1",
                params![now, code_hash],
            )
            .map_err(|e| store_error(&e))?;
        if changed == 0 {
            return Ok(None);
        }
        let raw: String = conn
            .query_row(
                "SELECT scopes FROM pairings WHERE code_hash = ?1",
                params![code_hash],
                |row| row.get(0),
            )
            .map_err(|e| store_error(&e))?;
        decode_scopes(&raw).map(Some)
    }
}

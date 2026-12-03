//! `plaesy device`: pairing codes, device tokens, rotation, and revocation (backend plan, slice 3).
//! Works on the server's document database (`--db`). It never prints a stored hash, and a plaintext
//! token or pairing code is printed only once, to stdout, when it is created.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use plaesy_adapter_sqlite::SqliteStore;
use plaesy_domain_identity::devices::{self, Device, DeviceStore, Scope};

use super::server::DEFAULT_DB;
use super::CliResult;

#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, clap::Subcommand)]
pub enum Command {
    /// Create a one-time pairing code for a device; it is valid for 5 minutes
    Pair {
        /// Scope as prj_<id>:read[,write]; repeat for more projects
        #[arg(long = "scope", required = true)]
        scopes: Vec<String>,
        /// Document database file
        #[arg(long, default_value = DEFAULT_DB)]
        db: std::path::PathBuf,
    },
    /// Redeem a pairing code and print the new device token once
    Exchange {
        /// Pairing code from `device pair`
        #[arg(long)]
        code: String,
        /// Document database file
        #[arg(long, default_value = DEFAULT_DB)]
        db: std::path::PathBuf,
    },
    /// List devices with their status; tokens are never shown
    Ls {
        /// Document database file
        #[arg(long, default_value = DEFAULT_DB)]
        db: std::path::PathBuf,
    },
    /// Revoke a device; its token stops working on the next request
    Revoke {
        /// Device id, for example dev_0123456789ab
        id: String,
        /// Document database file
        #[arg(long, default_value = DEFAULT_DB)]
        db: std::path::PathBuf,
    },
    /// Rotate a device token; the old one keeps working for 5 minutes
    Rotate {
        /// Device id
        id: String,
        /// Document database file
        #[arg(long, default_value = DEFAULT_DB)]
        db: std::path::PathBuf,
    },
}

/// Entry point for `plaesy device`.
pub fn run(args: &Args) -> CliResult {
    match &args.command {
        Command::Pair { scopes, db } => {
            let code = issue_pairing(db, scopes, now())?;
            println!("{code}");
            eprintln!("kode berlaku 5 menit dan hanya bisa dipakai sekali");
            Ok(())
        }
        Command::Exchange { code, db } => {
            let token = exchange_code(db, code, now())?;
            println!("{token}");
            eprintln!("token hanya ditampilkan sekali; simpan di perangkat");
            Ok(())
        }
        Command::Ls { db } => list(db, now()),
        Command::Revoke { id, db } => revoke(db, id, now()),
        Command::Rotate { id, db } => {
            let token = rotate(db, id, now())?;
            println!("{token}");
            eprintln!("token lama tetap berlaku 5 menit; token baru hanya ditampilkan sekali");
            Ok(())
        }
    }
}

/// Membuat kode pairing untuk cakupan yang diberikan dan menyimpan hash-nya.
///
/// # Errors
///
/// Cakupan tidak valid, entropi OS tidak tersedia, atau penyimpanan gagal.
pub fn issue_pairing(
    db: &Path,
    scopes: &[String],
    now: u64,
) -> Result<String, Box<dyn std::error::Error>> {
    let parsed = scopes
        .iter()
        .map(|text| Scope::parse(text))
        .collect::<Result<Vec<_>, _>>()?;
    let store = open(db)?;
    let entropy = random::<64>()?;
    let code = devices::pairing_code_from_entropy(&entropy)
        .ok_or("entropi tidak cukup untuk kode pairing")?;
    let pairing = devices::new_pairing(&code, parsed, now);
    store.put_pairing(&pairing).map_err(|error| error.0)?;
    Ok(code)
}

/// Menukar kode pairing menjadi token perangkat. Token dikembalikan sekali.
///
/// # Errors
///
/// Kode ditolak, entropi OS tidak tersedia, atau penyimpanan gagal.
pub fn exchange_code(
    db: &Path,
    code: &str,
    now: u64,
) -> Result<String, Box<dyn std::error::Error>> {
    let store = open(db)?;
    let id_entropy = random::<6>()?;
    let token_entropy = random::<32>()?;
    let outcome = devices::exchange(&store, code, &id_entropy, &token_entropy, now)
        .map_err(|error| error.0)?;
    match outcome {
        Some((_device, token)) => Ok(token),
        None => Err("kode pairing tidak valid".into()),
    }
}

fn list(db: &Path, now: u64) -> CliResult {
    let store = open(db)?;
    for device in store.list_devices().map_err(|error| error.0)? {
        println!(
            "{}\t{}\t{}\t{}",
            device.id,
            device.label,
            describe_scopes(&device.scopes),
            status(&device, now)
        );
    }
    Ok(())
}

fn revoke(db: &Path, id: &str, now: u64) -> CliResult {
    let store = open(db)?;
    let mut device = find(&store, id)?;
    devices::revoke(&mut device, now);
    store.put_device(&device).map_err(|error| error.0)?;
    eprintln!("perangkat {id} dicabut");
    Ok(())
}

fn rotate(db: &Path, id: &str, now: u64) -> Result<String, Box<dyn std::error::Error>> {
    let store = open(db)?;
    let mut device = find(&store, id)?;
    let token = devices::token_from_entropy(&random::<32>()?);
    devices::rotate(&mut device, &token, now, devices::DEFAULT_TOKEN_TTL_SECS)
        .map_err(|_| "perangkat sudah dicabut")?;
    store.put_device(&device).map_err(|error| error.0)?;
    Ok(token)
}

/// Keadaan perangkat untuk tampilan: dicabut, kedaluwarsa, atau aktif.
#[must_use]
pub fn status(device: &Device, now: u64) -> &'static str {
    if device.revoked_at.is_some() {
        "dicabut"
    } else if now >= device.token_expires_at {
        "kedaluwarsa"
    } else {
        "aktif"
    }
}

fn describe_scopes(scopes: &[Scope]) -> String {
    scopes
        .iter()
        .map(|scope| {
            let permissions: Vec<&str> = scope
                .permissions
                .iter()
                .map(|permission| match permission {
                    devices::Permission::Read => "read",
                    devices::Permission::Write => "write",
                })
                .collect();
            format!("{}:{}", scope.project, permissions.join(","))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn open(db: &Path) -> Result<SqliteStore, Box<dyn std::error::Error>> {
    Ok(SqliteStore::open(db)?)
}

fn find(store: &SqliteStore, id: &str) -> Result<Device, Box<dyn std::error::Error>> {
    store
        .get_device(id)
        .map_err(|error| error.0)?
        .ok_or_else(|| format!("perangkat {id} tidak ditemukan").into())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

/// Entropi dari sistem operasi. Galatnya dibawa sebagai teks.
fn random<const N: usize>() -> Result<[u8; N], Box<dyn std::error::Error>> {
    let mut buffer = [0u8; N];
    getrandom::fill(&mut buffer).map_err(|error| format!("entropi OS tidak tersedia: {error}"))?;
    Ok(buffer)
}

#[cfg(test)]
#[path = "device_test.rs"]
mod device_test;

//! Compare-and-swap writes for shared project files (spec `files-realtime-collaboration`, R8).
//!
//! Advisory claims in [`crate::files`] are not write locks. This module is the enforced
//! boundary for writers that use `plaesy`: a write lands only when the file still has the
//! digest the writer read as its base. Otherwise the file is left unchanged and the
//! proposed content is kept under `.plaesy/presence/proposals/`, so neither side's work is
//! lost. The check and the rename are serialized by `.plaesy/presence/.write.lock`.
//!
//! Limits: a writer that does not use this module is not fenced. Its change is detected
//! on the next guarded write, not prevented, and a write from such a writer that lands
//! between this module's digest check and its rename is not caught. Lock acquisition is
//! bounded; when it times out, nothing is written (fail-safe).

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::files;

/// Default bound for waiting on the write lock.
pub const DEFAULT_LOCK_TIMEOUT: Duration = Duration::from_secs(5);

const STATE_DIR: &str = ".plaesy/presence";
const LOCK_FILE: &str = ".write.lock";
const PROPOSAL_DIR: &str = "proposals";
const LOCK_POLL: Duration = Duration::from_millis(20);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid project-relative path: {0}")]
    InvalidPath(String),
    #[error(
        "write coordination unavailable: write lock not acquired within {timeout_ms} ms; nothing was written"
    )]
    CoordinationUnavailable { timeout_ms: u64 },
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// The state of a file when a writer read it. `digest` is `None` when the file was absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    pub path: String,
    pub digest: Option<String>,
}

/// Result of a guarded write attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The base matched and the new content is in place.
    Written { digest: String },
    /// The file changed since the base was read. The file is untouched; `proposal` holds the
    /// content that was not written. `current` is the digest now on disk (`None` if absent).
    Stale {
        current: Option<String>,
        proposal: PathBuf,
    },
}

/// Lower-case hex SHA-256 of `bytes`.
pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn relative(root: &Path, raw: &str) -> Result<String, Error> {
    files::normalize(root, raw).map_err(|e| match e {
        files::Error::InvalidPath(p) => Error::InvalidPath(p),
        files::Error::Io(io) => Error::Io(io),
        other => Error::Io(io::Error::other(other.to_string())),
    })
}

fn read_digest(path: &Path) -> io::Result<Option<String>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(digest(&bytes))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Reads the current base (path and digest) of a project-relative file.
pub fn read_base(root: &Path, raw_path: &str) -> Result<Base, Error> {
    let path = relative(root, raw_path)?;
    let digest = read_digest(&root.join(&path))?;
    Ok(Base { path, digest })
}

/// Writes `content` only if the file still matches `base`. Waits at most `lock_timeout`
/// for the write lock; on timeout it returns [`Error::CoordinationUnavailable`] and writes
/// nothing.
pub fn write_if_unchanged(
    root: &Path,
    base: &Base,
    content: &[u8],
    lock_timeout: Duration,
) -> Result<Outcome, Error> {
    let path = relative(root, &base.path)?;
    let target = root.join(&path);
    let state = root.join(STATE_DIR);
    fs::create_dir_all(&state)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(state.join(LOCK_FILE))?;
    acquire(&lock, lock_timeout)?;
    let result = compare_and_swap(root, &path, &target, base, content);
    let _ = lock.unlock();
    result
}

fn acquire(lock: &File, timeout: Duration) -> Result<(), Error> {
    let deadline = Instant::now() + timeout;
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::WouldBlock) => {
                if Instant::now() >= deadline {
                    let timeout_ms = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
                    return Err(Error::CoordinationUnavailable { timeout_ms });
                }
                thread::sleep(LOCK_POLL);
            }
            Err(TryLockError::Error(e)) => return Err(Error::Io(e)),
        }
    }
}

fn compare_and_swap(
    root: &Path,
    rel: &str,
    target: &Path,
    base: &Base,
    content: &[u8],
) -> Result<Outcome, Error> {
    let current = read_digest(target)?;
    if current != base.digest {
        let proposal = save_proposal(root, rel, content)?;
        return Ok(Outcome::Stale { current, proposal });
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Temp file in the target's own directory so the rename stays on one volume.
    let tmp = target.with_file_name(format!(".{name}.{}.tmp", uuid::Uuid::new_v4()));
    if let Err(e) = write_then_rename(&tmp, target, content) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(Outcome::Written {
        digest: digest(content),
    })
}

fn write_then_rename(tmp: &Path, target: &Path, content: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(tmp)?;
    file.write_all(content)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, target)
}

fn save_proposal(root: &Path, rel: &str, content: &[u8]) -> io::Result<PathBuf> {
    let dir = root.join(STATE_DIR).join(PROPOSAL_DIR);
    fs::create_dir_all(&dir)?;
    let file_key = &digest(rel.as_bytes())[..16];
    let path = dir.join(format!("{file_key}-{}.proposed", uuid::Uuid::new_v4()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    file.write_all(content)?;
    file.sync_all()?;
    Ok(path)
}

#[cfg(test)]
#[path = "isolation_test.rs"]
mod isolation_test;

//! Read-only comparison of a vault with the index database: files that are new, changed, or
//! deleted, queued index work (the outbox), and the time of the last sync.
//!
//! The rules mirror `SearchEngine::index_directory`, so a completed sync leaves nothing pending.
//! Nothing here writes to the index or starts indexing. A stored hash of `None` (set by a schema
//! or embedding-model change) counts as changed, because a sync would re-index it.

use crate::memory::error::{MemoryError, Result};
use crate::memory::indexer::{is_excluded, scan_dir, Extractor};
use crate::memory::lifecycle::{content_hash_is_forgotten, is_forgotten};
use crate::memory::storage::Database;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

/// A vault file that could not be read or parsed, with the reason.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct PendingError {
    /// Path relative to the vault, with forward slashes.
    pub path: String,
    /// Error message from the extractor.
    pub error: String,
}

/// What differs between the vault and the index.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct PendingReport {
    /// Absolute path of the vault that was compared.
    pub vault: String,
    /// Absolute path of the index database that was read (`:memory:` if in memory).
    pub database: String,
    /// RFC 3339 time of the last completed sync of this vault, or `None` if never synced.
    pub last_indexed_at: Option<String>,
    /// Vault files with no stored document.
    pub new: Vec<String>,
    /// Vault files whose content hash differs from the stored hash (or has no stored hash).
    pub changed: Vec<String>,
    /// Stored documents whose file is gone from the vault (or now excluded or forgotten).
    pub deleted: Vec<String>,
    /// Index work queued by note publication (the `pending_index` outbox) that a sync has not
    /// replayed yet, oldest first. A file can be in this list and in one of the lists above.
    pub outbox: Vec<String>,
    /// Vault files that could not be read or parsed. The index keeps any older copy of them.
    pub unreadable: Vec<PendingError>,
    /// Empty files. The index never stores these, so they are not pending.
    pub skipped_empty: usize,
    /// Files whose path or content is forgotten. A sync removes them, so they are not pending.
    pub skipped_forgotten: usize,
}

impl PendingReport {
    /// Distinct paths across new, changed, deleted, and outbox. A path listed in several of them
    /// counts once, so this can be smaller than the sum of the four lists.
    pub fn pending_total(&self) -> usize {
        self.new
            .iter()
            .chain(&self.changed)
            .chain(&self.deleted)
            .chain(&self.outbox)
            .collect::<BTreeSet<_>>()
            .len()
    }
}

/// Key under which a vault's last sync time is stored: the absolute path with forward slashes.
/// Writers and readers must both use this function, or the lookup silently misses.
pub fn vault_key(root: &Path) -> String {
    let absolute = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    absolute
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string()
}

fn database_label(db: &Database) -> String {
    match db.path() {
        Some(path) => std::path::absolute(path)
            .unwrap_or_else(|_| path.to_path_buf())
            .display()
            .to_string(),
        None => ":memory:".to_string(),
    }
}

fn relative_key(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Compare the vault at `root` with the documents stored in `db`.
///
/// `exclude_dirs` must be the same list the index was built with, or excluded folders show up as
/// deleted. Opening the database may create its schema, as every command does, but no document
/// or sync time is written.
///
/// # Errors
///
/// - `ConfigError` if `root` is not a directory. A missing vault would otherwise report every
///   stored document as deleted.
/// - Database or I/O errors from reading the index or the vault.
pub async fn pending_report(
    db: &Database,
    root: &Path,
    exclude_dirs: &[String],
) -> Result<PendingReport> {
    if !root.is_dir() {
        return Err(MemoryError::ConfigError(format!(
            "vault is not a directory: {}",
            root.display()
        )));
    }
    let extractor = Extractor::new();
    let stored: BTreeMap<String, Option<String>> = db.indexed_hashes().await?.into_iter().collect();
    let key = vault_key(root);
    let mut report = PendingReport {
        vault: key.clone(),
        database: database_label(db),
        last_indexed_at: db.last_indexed_at(&key).await?,
        new: Vec::new(),
        changed: Vec::new(),
        deleted: Vec::new(),
        outbox: db.pending_indexes().await?,
        unreadable: Vec::new(),
        skipped_empty: 0,
        skipped_forgotten: 0,
    };

    let mut present: HashSet<String> = HashSet::new();
    for file in scan_dir(root)
        .into_iter()
        .filter(|f| !is_excluded(root, f, exclude_dirs))
    {
        let rel = relative_key(root, &file);
        let doc = match extractor.extract_file(&file) {
            Ok(doc) => doc,
            Err(MemoryError::ExtractionError { reason, .. }) if reason == "file is empty" => {
                report.skipped_empty += 1;
                present.insert(rel);
                continue;
            }
            Err(e) => {
                // A sync keeps the stored document for an unreadable file, so it is not deleted.
                report.unreadable.push(PendingError {
                    path: rel.clone(),
                    error: e.to_string(),
                });
                present.insert(rel);
                continue;
            }
        };
        let note_id = doc.metadata.get("id").and_then(serde_json::Value::as_str);
        let forgotten = is_forgotten(root, &rel, note_id)?
            || match doc.hash.as_deref() {
                Some(hash) => content_hash_is_forgotten(root, hash)?,
                None => false,
            };
        if forgotten {
            report.skipped_forgotten += 1;
            continue;
        }
        present.insert(rel.clone());
        match stored.get(&rel) {
            None => report.new.push(rel),
            Some(stored_hash) if stored_hash.as_deref() == doc.hash.as_deref() => {}
            Some(_) => report.changed.push(rel),
        }
    }
    report.deleted = stored
        .keys()
        .filter(|path| !present.contains(*path))
        .cloned()
        .collect();
    report.unreadable.sort_by(|a, b| a.path.cmp(&b.path));
    report.new.sort();
    report.changed.sort();
    Ok(report)
}

/// Human-readable form of a report. Always starts with the vault and database paths, so the reader
/// can tell which index was checked.
pub fn render_text(report: &PendingReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("vault:       {}\n", report.vault));
    out.push_str(&format!("database:    {}\n", report.database));
    out.push_str(&format!(
        "last indexed: {}\n",
        report.last_indexed_at.as_deref().unwrap_or("never")
    ));
    out.push_str(&format!(
        "pending:     {} (new {}, changed {}, deleted {}, outbox {})\n",
        report.pending_total(),
        report.new.len(),
        report.changed.len(),
        report.deleted.len(),
        report.outbox.len()
    ));
    out.push_str(&format!(
        "skipped:     {} empty, {} forgotten\n",
        report.skipped_empty, report.skipped_forgotten
    ));
    for (label, paths) in [
        ("new", &report.new),
        ("changed", &report.changed),
        ("deleted", &report.deleted),
        ("outbox", &report.outbox),
    ] {
        if paths.is_empty() {
            continue;
        }
        out.push_str(&format!("{label} ({}):\n", paths.len()));
        for path in paths {
            out.push_str(&format!("  {path}\n"));
        }
    }
    if !report.unreadable.is_empty() {
        out.push_str(&format!("unreadable ({}):\n", report.unreadable.len()));
        for item in &report.unreadable {
            out.push_str(&format!("  {}: {}\n", item.path, item.error));
        }
    }
    out
}

#[cfg(test)]
#[path = "pending_test.rs"]
mod pending_test;

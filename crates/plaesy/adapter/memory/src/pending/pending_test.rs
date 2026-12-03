//! Tests for `pending`. Included via `#[path]` from `pending/mod.rs`.

use super::*;
use crate::memory::config::SearchConfig;
use crate::memory::indexer::content_hash;
use crate::memory::search::SearchEngine;
use crate::memory::storage::DatabaseConfig;
use std::sync::Arc;

fn write(dir: &Path, name: &str, content: &str) {
    let p = dir.join(name);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).expect("mkdir");
    }
    std::fs::write(p, content).expect("write");
}

async fn memory_db() -> Database {
    Database::new(DatabaseConfig {
        db_path: ":memory:".into(),
        ..DatabaseConfig::default()
    })
    .await
    .expect("db")
}

async fn file_db(path: &Path) -> Database {
    Database::new(DatabaseConfig {
        db_path: path.to_path_buf(),
        ..DatabaseConfig::default()
    })
    .await
    .expect("db")
}

async fn synced_engine(root: &Path) -> SearchEngine {
    let db = Arc::new(memory_db().await);
    let engine = SearchEngine::new(db, None, SearchConfig::default())
        .await
        .expect("engine");
    engine.index_directory(root).await.expect("sync");
    engine
}

#[tokio::test]
async fn empty_vault_has_nothing_pending() {
    let dir = tempfile::tempdir().expect("tmp");
    let db = memory_db().await;
    let report = pending_report(&db, dir.path(), &[]).await.expect("report");
    assert_eq!(report.pending_total(), 0);
    assert_eq!(report.last_indexed_at, None);
    assert_eq!(report.database, ":memory:");
    assert!(report.skipped_empty == 0 && report.unreadable.is_empty());
}

#[tokio::test]
async fn new_file_is_listed_and_pending_does_not_index_it() {
    let dir = tempfile::tempdir().expect("tmp");
    write(dir.path(), "a.md", "# A\n\nisi catatan a\n");
    let db = memory_db().await;
    let report = pending_report(&db, dir.path(), &[]).await.expect("report");
    assert_eq!(report.new, vec!["a.md".to_string()]);
    assert!(report.changed.is_empty() && report.deleted.is_empty());
    // Read-only: the index still holds nothing and no sync time was written.
    assert!(db.indexed_hashes().await.expect("hashes").is_empty());
    assert_eq!(
        db.last_indexed_at(&vault_key(dir.path()))
            .await
            .expect("last"),
        None
    );
}

#[tokio::test]
async fn sync_leaves_nothing_pending_and_records_time() {
    let dir = tempfile::tempdir().expect("tmp");
    write(dir.path(), "a.md", "# A\n\nisi a\n");
    write(dir.path(), "sub/b.md", "# B\n\nisi b\n");
    let engine = synced_engine(dir.path()).await;
    let report = pending_report(&engine.database(), dir.path(), &[])
        .await
        .expect("report");
    assert_eq!(report.pending_total(), 0, "{report:?}");
    assert!(report.last_indexed_at.is_some());
}

#[tokio::test]
async fn changed_file_is_listed() {
    let dir = tempfile::tempdir().expect("tmp");
    write(dir.path(), "a.md", "# A\n\nversi satu\n");
    let engine = synced_engine(dir.path()).await;
    write(dir.path(), "a.md", "# A\n\nversi dua, lebih panjang\n");
    let report = pending_report(&engine.database(), dir.path(), &[])
        .await
        .expect("report");
    assert_eq!(report.changed, vec!["a.md".to_string()]);
    assert!(report.new.is_empty() && report.deleted.is_empty());
}

#[tokio::test]
async fn deleted_file_is_listed() {
    let dir = tempfile::tempdir().expect("tmp");
    write(dir.path(), "a.md", "# A\n\nakan dihapus\n");
    write(dir.path(), "tetap.md", "# T\n\ntetap ada\n");
    let engine = synced_engine(dir.path()).await;
    std::fs::remove_file(dir.path().join("a.md")).expect("remove");
    let report = pending_report(&engine.database(), dir.path(), &[])
        .await
        .expect("report");
    assert_eq!(report.deleted, vec!["a.md".to_string()]);
    assert!(report.new.is_empty() && report.changed.is_empty());
}

#[tokio::test]
async fn empty_file_is_skipped_not_new() {
    let dir = tempfile::tempdir().expect("tmp");
    write(dir.path(), "kosong.md", "");
    let db = memory_db().await;
    let report = pending_report(&db, dir.path(), &[]).await.expect("report");
    assert!(report.new.is_empty());
    assert_eq!(report.skipped_empty, 1);
}

#[tokio::test]
async fn missing_vault_is_an_error_not_everything_deleted() {
    let dir = tempfile::tempdir().expect("tmp");
    let db = memory_db().await;
    let missing = dir.path().join("tidak-ada");
    let err = pending_report(&db, &missing, &[])
        .await
        .expect_err("missing vault");
    assert!(matches!(err, MemoryError::ConfigError(_)), "{err:?}");
}

#[tokio::test]
async fn database_created_before_sync_times_opens_and_compares() {
    // A database written by an older build: no `vault_index_state` table, schema version 2,
    // and one document whose stored hash matches the file on disk.
    let dir = tempfile::tempdir().expect("tmp");
    let vault = dir.path().join("vault");
    std::fs::create_dir_all(&vault).expect("mkdir");
    write(&vault, "lama.md", "# Lama\n\nisi dari versi lama\n");
    let db_file = dir.path().join("lama.db");
    {
        let conn = rusqlite::Connection::open(&db_file).expect("open raw");
        conn.execute_batch(
            "CREATE TABLE documents (
                id INTEGER PRIMARY KEY,
                source_path TEXT NOT NULL UNIQUE,
                hash TEXT,
                revision TEXT,
                metadata TEXT NOT NULL DEFAULT '{}',
                body TEXT NOT NULL,
                indexed_at TEXT NOT NULL
             );
             CREATE TABLE index_metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO index_metadata(key, value) VALUES ('schema_version', '2');",
        )
        .expect("old schema");
        let content = std::fs::read_to_string(vault.join("lama.md")).expect("read");
        conn.execute(
            "INSERT INTO documents(source_path, hash, metadata, body, indexed_at)
             VALUES ('lama.md', ?1, '{}', 'isi', '2026-01-01T00:00:00+00:00')",
            rusqlite::params![content_hash(&content)],
        )
        .expect("old row");
    }

    let db = file_db(&db_file).await;
    let report = pending_report(&db, &vault, &[]).await.expect("report");
    assert_eq!(report.pending_total(), 0, "{report:?}");
    assert_eq!(report.last_indexed_at, None);

    // The upgraded database accepts a sync and records its time.
    let engine = SearchEngine::new(Arc::new(db), None, SearchConfig::default())
        .await
        .expect("engine");
    engine.index_directory(&vault).await.expect("sync");
    let after = pending_report(&engine.database(), &vault, &[])
        .await
        .expect("report");
    assert!(after.last_indexed_at.is_some());
}

#[tokio::test]
async fn queued_outbox_work_is_listed_and_counted_once() {
    // A file queued by note publication but not yet indexed: listed under outbox, and counted
    // once even though it is also new.
    let dir = tempfile::tempdir().expect("tmp");
    write(dir.path(), "inbox/a.md", "# A\n\nisi a\n");
    let db = memory_db().await;
    db.enqueue_index("inbox/a.md").await.expect("enqueue");
    let report = pending_report(&db, dir.path(), &[]).await.expect("report");
    assert_eq!(report.outbox, vec!["inbox/a.md".to_string()]);
    assert_eq!(report.new, vec!["inbox/a.md".to_string()]);
    assert_eq!(report.pending_total(), 1, "{report:?}");
    // Read-only: the outbox entry is still there after the check.
    assert_eq!(db.pending_indexes().await.expect("queue").len(), 1);
    let text = render_text(&report);
    assert!(text.contains("outbox (1):"), "{text}");
}

#[tokio::test]
async fn sync_replays_outbox_and_clears_it() {
    let dir = tempfile::tempdir().expect("tmp");
    write(dir.path(), "inbox/a.md", "# A\n\nisi a\n");
    let engine = synced_engine(dir.path()).await;
    engine
        .database()
        .enqueue_index("inbox/a.md")
        .await
        .expect("enqueue");
    let before = pending_report(&engine.database(), dir.path(), &[])
        .await
        .expect("report");
    assert_eq!(before.outbox, vec!["inbox/a.md".to_string()]);
    assert_eq!(before.pending_total(), 1, "{before:?}");
    engine.index_directory(dir.path()).await.expect("sync");
    let after = pending_report(&engine.database(), dir.path(), &[])
        .await
        .expect("report");
    assert!(after.outbox.is_empty(), "{after:?}");
    assert_eq!(after.pending_total(), 0, "{after:?}");
}

#[tokio::test]
async fn output_names_vault_and_database_paths() {
    let dir = tempfile::tempdir().expect("tmp");
    let vault = dir.path().join("vault");
    std::fs::create_dir_all(&vault).expect("mkdir");
    write(&vault, "a.md", "# A\n\nisi\n");
    let db_file = dir.path().join("indeks.db");
    let db = file_db(&db_file).await;
    let report = pending_report(&db, &vault, &[]).await.expect("report");
    let text = render_text(&report);
    let db_abs = std::path::absolute(&db_file)
        .expect("abs")
        .display()
        .to_string();
    let vault_abs = vault_key(&vault);
    assert!(text.contains(&format!("database:    {db_abs}")), "{text}");
    assert!(
        text.contains(&format!("vault:       {vault_abs}")),
        "{text}"
    );
    assert!(text.contains("last indexed: never"), "{text}");
    assert!(text.contains("new (1):"), "{text}");
}

//! Per-vault sync bookkeeping: when each vault last completed a sync, plus the stored hashes that
//! `pending` compares against. The table is created by `SCHEMA` on every open.

use super::*;

impl Database {
    /// Time (RFC 3339) of the last completed sync of `vault`, or `None` if it was never synced.
    pub async fn last_indexed_at(&self, vault: &str) -> Result<Option<String>> {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT last_indexed_at FROM vault_index_state WHERE vault = ?1",
            params![vault],
            |r| r.get(0),
        )
        .optional()
        .map_err(db_err)
    }

    /// Record that a sync of `vault` completed at `at` (RFC 3339), replacing the previous time.
    pub async fn record_indexed_at(&self, vault: &str, at: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO vault_index_state(vault, last_indexed_at) VALUES (?1, ?2)
             ON CONFLICT(vault) DO UPDATE SET last_indexed_at = excluded.last_indexed_at",
            params![vault, at],
        )
        .map_err(db_err)?;
        Ok(())
    }

    /// Every stored document as `(source_path, content hash)`. A `None` hash marks a document
    /// that must be re-indexed before it counts as current.
    pub async fn indexed_hashes(&self) -> Result<Vec<(String, Option<String>)>> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT source_path, hash FROM documents ORDER BY source_path")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(db_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_err)
    }
}

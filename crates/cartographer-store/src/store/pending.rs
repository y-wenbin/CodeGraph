//! What is still to be done after files changed, so that a process that stops in between loses nothing.

use super::{get_meta_in, set_meta_in, GraphStore};
use crate::models::PendingEnrichment;
use anyhow::Result;
use rusqlite::{params, Connection, Transaction};
use std::collections::HashMap;

const CROSS_FILE_EDGES_STALE: &str = "cross_file_edges_stale";
const ENRICHMENT_PENDING: &str = "enrichment_pending";
/// Which rules the database was built with
const BUILT_WITH_RULES: &str = "extraction_rules";
const LAST_CHANGE: &str = "last_change";

/// Each value is unique. So whoever did the work that a key stands for can tell whether more came in meanwhile,
/// and whoever compares the last change sees every one.
fn set_token(conn: &Connection, key: &str) -> Result<()> {
    conn.prepare_cached("INSERT OR REPLACE INTO meta(key, value) VALUES (?1, hex(randomblob(8)))")?.execute([key])?;
    Ok(())
}

pub(super) fn flag_cross_file_edges(tx: &Transaction<'_>) -> Result<()> {
    set_token(tx, CROSS_FILE_EDGES_STALE)
}

/// False when more files changed since `token` was read.
pub(super) fn clear_cross_file_edges(tx: &Transaction<'_>, token: &str) -> Result<bool> {
    Ok(tx.execute("DELETE FROM meta WHERE key = ?1 AND value = ?2", [CROSS_FILE_EDGES_STALE, token])? == 1)
}

pub(super) fn flag_enrichment(tx: &Transaction<'_>) -> Result<()> {
    set_token(tx, ENRICHMENT_PENDING)
}

pub(super) fn flag_change(conn: &Connection) -> Result<()> {
    set_token(conn, LAST_CHANGE)
}

impl GraphStore {
    /// Set from the first changed or deleted file until [`Self::replace_cross_file_edges`] has run, also
    /// when the process stopped in between.
    pub fn stale_cross_file_edges(&self) -> Result<Option<String>> {
        self.get_meta(CROSS_FILE_EDGES_STALE)
    }

    pub fn list_file_enriched_hashes(&self) -> Result<HashMap<String, String>> {
        let rows = self.query("SELECT path, enriched_hash FROM files", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.into_iter().collect())
    }

    /// What the enrichment has to do now. Read it before the enrichment starts, and pass it to
    /// [`Self::finish_enrichment`].
    pub fn pending_enrichment(&self) -> Result<PendingEnrichment> {
        let token = self.get_meta(ENRICHMENT_PENDING)?;
        let sql = "SELECT path, content_hash FROM files WHERE enriched_hash != content_hash";
        let files = self.query(sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(PendingEnrichment { files, token })
    }

    /// Files that another process changed since stay pending.
    pub fn finish_enrichment(&mut self, done: &PendingEnrichment) -> Result<()> {
        self.transact(|tx| {
            let mut finish =
                tx.prepare("UPDATE files SET enriched_hash = ?2 WHERE path = ?1 AND content_hash = ?2")?;
            for (path, hash) in &done.files {
                finish.execute([path, hash])?;
            }
            tx.execute("DELETE FROM meta WHERE key = ?1 AND value = ?2", params![ENRICHMENT_PENDING, done.token])?;
            Ok(())
        })
    }

    /// Makes the enrichment pending if `stamp` is another one than at the last call. It stands for files
    /// that the enrichment reads and that are not indexed themselves. With `rescan_files` every indexed
    /// file is looked at again.
    pub fn check_enrichment_input(&mut self, key: &str, stamp: &str, rescan_files: bool) -> Result<()> {
        // Almost always, and without waiting for other writers
        if self.get_meta(key)?.unwrap_or_default() == stamp {
            return Ok(());
        }
        self.transact(|tx| {
            set_meta_in(tx, key, stamp)?;
            flag_enrichment(tx)?;
            if rescan_files {
                tx.execute("UPDATE files SET enriched_hash = ''", [])?;
            }
            Ok(())
        })
    }

    pub fn is_enrichment_pending(&self) -> Result<bool> {
        let has_files = self
            .conn
            .prepare_cached("SELECT 1 FROM files WHERE enriched_hash != content_hash LIMIT 1")?
            .exists([])?;
        Ok(has_files || self.get_meta(ENRICHMENT_PENDING)?.is_some())
    }

    /// Makes an older database parse its files again when `rules` is newer than the rules it was built
    /// with. Files count as changed one by one, so an interrupted upgrade continues where it stopped.
    pub fn apply_extraction_rules(&mut self, rules: u32) -> Result<()> {
        let is_current = |conn: &Connection| -> Result<bool> {
            let stored = get_meta_in(conn, BUILT_WITH_RULES)?;
            Ok(stored.and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) >= rules)
        };
        // Almost always, and without waiting for other writers
        if is_current(&self.conn)? {
            return Ok(());
        }
        self.transact(|tx| {
            if is_current(tx)? {
                return Ok(());
            }
            tx.execute("UPDATE files SET content_hash = '', mtime_ns = 0, disk_stamp = '', enriched_hash = ''", [])?;
            // Older versions left rows of replaced nodes in the search index
            tx.execute_batch(
                r#"
                DELETE FROM nodes_fts;
                INSERT INTO nodes_fts(rowid, id, name, qualified_name, signature, docstring, summary, file_path)
                SELECT rowid, id, name, qualified_name, signature, docstring, summary, file_path FROM nodes;
                "#,
            )?;
            set_meta_in(tx, BUILT_WITH_RULES, &rules.to_string())
        })
    }

    /// Tells other processes that the graph changed. They compare [`Self::last_change`].
    pub fn mark_changed(&self) -> Result<()> {
        flag_change(&self.conn)
    }

    pub fn last_change(&self) -> Result<Option<String>> {
        self.get_meta(LAST_CHANGE)
    }
}

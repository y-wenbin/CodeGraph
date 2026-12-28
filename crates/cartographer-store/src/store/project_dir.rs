//! What happens to a database when the project folder gets its new name. See [`crate::names`].

use super::{pending, GraphStore};
use crate::names::{moved_path, other_dir};
use anyhow::{Context, Result};
use rusqlite::{params, Connection, ErrorCode};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Longer than the Explorer server of 0.2.0 waits before it opens its database again. Newer ones keep it open.
const REOPEN_WAIT: Duration = Duration::from_millis(2_000);

impl GraphStore {
    /// Brings the stored paths of project files to `dir`, the folder in use, after a rename. All of them or none.
    /// Returns how many changed. The enrichment that this makes pending then renames the clusters.
    pub fn follow_project_dir(&mut self, dir: &str) -> Result<usize> {
        // `0` comes right after `/`, so this is every path in the folder, by index
        let old = other_dir(dir);
        let (first, end) = (format!("{old}/"), format!("{old}0"));
        // Almost always, and without waiting for other writers
        let is_moved = self
            .conn
            .prepare_cached("SELECT 1 FROM nodes WHERE file_path >= ?1 AND file_path < ?2 LIMIT 1")?
            .exists([&first, &end])?;
        if !is_moved {
            return Ok(0);
        }
        let notes = self.list_annotations(None)?;
        self.transact(|tx| {
            let mut changed = tx.execute(
                "UPDATE nodes SET file_path = ?1 || substr(file_path, ?2) WHERE file_path >= ?3 AND file_path < ?4",
                params![dir, old.len() + 1, first, end],
            )?;
            for note in &notes {
                if let Some(target) = moved_path(&note.target_id, dir) {
                    changed += tx.execute("UPDATE annotations SET target_id = ?1 WHERE id = ?2", [&target, &note.id])?;
                }
            }
            pending::flag_enrichment(tx)?;
            pending::flag_change(tx)?;
            Ok(changed)
        })
    }

    /// The first of these databases that another program has open, or keeps opening. Takes two seconds.
    pub fn find_in_use(databases: &[PathBuf]) -> Result<Option<&PathBuf>> {
        for database in databases {
            if !leave_wal(database)? {
                return Ok(Some(database));
            }
        }
        std::thread::sleep(REOPEN_WAIT);
        for database in databases {
            let mode: String = Connection::open(database)?.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
            if mode == "wal" {
                return Ok(Some(database));
            }
        }
        Ok(None)
    }
}

/// Every program here switches a database to the write-ahead log when it opens it, and SQLite only switches back for
/// a program that is alone. This also removes the files beside the database.
fn leave_wal(database: &Path) -> Result<bool> {
    let conn = Connection::open(database)?;
    conn.busy_timeout(Duration::ZERO)?;
    match conn.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(())) {
        Err(e) if e.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) => Ok(false),
        left => left.map(|()| true).with_context(|| format!("could not check {}", database.display())),
    }
}

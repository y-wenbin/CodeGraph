//! The graph of one repository in SQLite.
//!
//! Each module adds the methods of one job to [`GraphStore`]: `files` replaces what is derived from a source file,
//! `pending` keeps what is still to be done, `write` and `read` move whole records, `search` finds nodes by text,
//! `walk` follows links, `snapshots` and `annotations` keep what people save,
//! `project_dir` follows the project folder to its new name.

mod annotations;
mod files;
mod pending;
mod project_dir;
mod read;
mod search;
mod snapshots;
mod walk;
mod write;

use crate::models::GraphStats;
use crate::schema::{configure_connection, initialize_schema};
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Params, Row, Transaction};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub use snapshots::UnknownSnapshot;

pub struct GraphStore {
    conn: Connection,
}

impl GraphStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut conn = Connection::open(path)
            .with_context(|| format!("failed to open SQLite DB at {}", path.display()))?;
        configure_connection(&mut conn, false)?;
        initialize_schema(&mut conn)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory()?;
        configure_connection(&mut conn, true)?;
        initialize_schema(&mut conn)?;
        Ok(Self { conn })
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// Runs `write` in one transaction, which an error undoes.
    fn transact<T>(&mut self, write: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let tx = self.conn.transaction()?;
        let result = write(&tx)?;
        tx.commit()?;
        Ok(result)
    }

    /// The statement is kept for the next call, so `sql` should be one of a few texts.
    fn query<T>(&self, sql: &str, params: impl Params, row: impl FnMut(&Row<'_>) -> rusqlite::Result<T>) -> Result<Vec<T>> {
        let mut stmt = self.conn.prepare_cached(sql)?;
        let rows = stmt.query_map(params, row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        set_meta_in(&self.conn, key, value)
    }

    pub fn delete_meta(&self, key: &str) -> Result<()> {
        self.conn.execute("DELETE FROM meta WHERE key = ?1", [key])?;
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>> {
        get_meta_in(&self.conn, key)
    }

    pub fn stats(&self) -> Result<GraphStats> {
        let count = |table: &str| self.conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0));
        Ok(GraphStats {
            files: count("files")?,
            nodes: count("nodes")?,
            edges: count("edges")?,
            communities: count("communities")?,
            annotations: count("annotations")?,
            by_node_kind: self.count_by("nodes", "kind")?,
            by_edge_kind: self.count_by("edges", "kind")?,
            by_provenance: self.count_by("edges", "provenance")?,
            journal_mode: self.conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?,
        })
    }

    fn count_by(&self, table: &str, column: &str) -> Result<BTreeMap<String, usize>> {
        let sql = format!("SELECT {column}, COUNT(*) FROM {table} GROUP BY {column}");
        Ok(self.query(&sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
    }
}

fn set_meta_in(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.prepare_cached("INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)")?.execute(params![key, value])?;
    Ok(())
}

fn get_meta_in(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional()?)
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

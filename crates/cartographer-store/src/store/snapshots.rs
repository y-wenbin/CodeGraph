//! Saved sets of links, to compare the graph with later.

use super::{unix_now, GraphStore};
use crate::models::{SnapshotDiff, SnapshotEdgeRecord};
use anyhow::Result;
use rusqlite::{params, Row};
use std::fmt;

/// There is no snapshot to compare with.
#[derive(Debug, Clone)]
pub struct UnknownSnapshot {
    pub name: String,
    pub saved: Vec<String>,
}

impl fmt::Display for UnknownSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "no snapshot named `{}`", self.name)?;
        match self.saved.is_empty() {
            true => write!(f, "; none is saved yet, `the-cartographer snapshot <name>` saves one"),
            false => write!(f, "; saved are `{}`", self.saved.join("`, `")),
        }
    }
}

impl std::error::Error for UnknownSnapshot {}

impl GraphStore {
    /// Replaces a snapshot of the same name. Returns the number of links in it.
    pub fn save_snapshot(&mut self, name: &str, git_head: &str) -> Result<usize> {
        self.transact(|tx| {
            tx.execute("DELETE FROM snapshots WHERE name = ?1", [name])?;
            tx.execute(
                "INSERT INTO snapshots(name, git_head, created_at) VALUES (?1, ?2, ?3)",
                params![name, git_head, unix_now()],
            )?;
            let count = tx.execute(
                r#"
                INSERT OR IGNORE INTO snapshot_edges(snapshot_name, src_id, dst_id, kind, provenance)
                SELECT ?1, src_id, dst_id, kind, provenance FROM edges
                "#,
                [name],
            )?;
            Ok(count)
        })
    }

    /// Lists saved snapshots as `(name, git_head, created_at)`, newest first.
    pub fn list_snapshots(&self) -> Result<Vec<(String, String, i64)>> {
        let sql = "SELECT name, git_head, created_at FROM snapshots ORDER BY created_at DESC, name";
        self.query(sql, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
    }

    /// Without the check, a misspelled name would read as an empty graph, to which everything was added.
    pub fn diff_snapshot_against_current(&self, base_name: &str) -> Result<SnapshotDiff> {
        let saved: Vec<String> = self.list_snapshots()?.into_iter().map(|(saved, ..)| saved).collect();
        if !saved.iter().any(|known| known == base_name) {
            return Err(UnknownSnapshot { name: base_name.to_string(), saved }.into());
        }
        let added = r#"
            SELECT DISTINCT e.src_id, e.dst_id, e.kind, e.provenance
            FROM edges e
            LEFT JOIN snapshot_edges s
              ON s.snapshot_name = ?1 AND s.src_id = e.src_id AND s.dst_id = e.dst_id AND s.kind = e.kind
            WHERE s.src_id IS NULL
            ORDER BY e.src_id, e.dst_id, e.kind
            "#;
        let removed = r#"
            SELECT s.src_id, s.dst_id, s.kind, s.provenance
            FROM snapshot_edges s
            LEFT JOIN edges e
              ON e.src_id = s.src_id AND e.dst_id = s.dst_id AND e.kind = s.kind
            WHERE s.snapshot_name = ?1 AND e.src_id IS NULL
            ORDER BY s.src_id, s.dst_id, s.kind
            "#;
        Ok(SnapshotDiff {
            base: base_name.to_string(),
            head: "CURRENT".to_string(),
            added_edges: self.query(added, [base_name], row_to_snapshot_edge)?,
            removed_edges: self.query(removed, [base_name], row_to_snapshot_edge)?,
        })
    }
}

fn row_to_snapshot_edge(r: &Row<'_>) -> rusqlite::Result<SnapshotEdgeRecord> {
    Ok(SnapshotEdgeRecord { src_id: r.get(0)?, dst_id: r.get(1)?, kind: r.get(2)?, provenance: r.get(3)? })
}

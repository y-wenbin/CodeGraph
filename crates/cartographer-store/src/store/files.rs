//! What is derived from the text of one source file, and is replaced as a whole when the file changes.

use super::{pending, GraphStore};
use crate::models::{
    Edge, FileRecord, FileRefRecord, IndexedFile, Node, NodeKind, UnresolvedCall, UnresolvedReason,
};
use anyhow::Result;
use rusqlite::{params, OptionalExtension, Row, Transaction};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const FILE_COLUMNS: &str = "path, lang, content_hash, mtime_ns, loc, git_churn, last_modified_ts";

fn row_to_file(r: &Row<'_>) -> rusqlite::Result<FileRecord> {
    Ok(FileRecord {
        path: r.get(0)?,
        lang: r.get(1)?,
        content_hash: r.get(2)?,
        mtime_ns: r.get(3)?,
        loc: r.get(4)?,
        git_churn: r.get(5)?,
        last_modified_ts: r.get(6)?,
    })
}

impl GraphStore {
    pub fn list_files(&self) -> Result<Vec<FileRecord>> {
        self.query(&format!("SELECT {FILE_COLUMNS} FROM files ORDER BY path"), [], row_to_file)
    }

    pub fn update_file_git_metrics(&self, path: &str, git_churn: i64, last_modified_ts: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE files SET git_churn = ?2, last_modified_ts = ?3 WHERE path = ?1",
            params![path, git_churn, last_modified_ts],
        )?;
        Ok(())
    }

    /// By path, what each file looked like on disk when it was last read, and the hash of its text then.
    pub fn list_disk_stamps(&self) -> Result<HashMap<String, (String, String)>> {
        let sql = "SELECT path, disk_stamp, content_hash FROM files";
        Ok(self.query(sql, [], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.into_iter().collect())
    }

    /// For files that look different on disk but have the same text, so that they aren't read every time.
    pub fn set_disk_stamps<'a>(&mut self, stamps: impl IntoIterator<Item = (&'a str, &'a str)>) -> Result<()> {
        self.transact(|tx| stamps.into_iter().try_for_each(|(path, stamp)| set_disk_stamp(tx, path, stamp)))
    }

    pub fn list_file_refs(&self) -> Result<Vec<FileRefRecord>> {
        let sql = "SELECT file_path, ref_kind, src_id, target_name, extra, line, flags FROM file_refs ORDER BY file_path, line";
        self.query(sql, [], |r| {
            Ok(FileRefRecord {
                file_path: r.get(0)?,
                ref_kind: r.get(1)?,
                src_id: r.get(2)?,
                target_name: r.get(3)?,
                extra: r.get(4)?,
                line: r.get(5)?,
                flags: r.get(6)?,
            })
        })
    }

    /// Keeps what the `go.mod` files say, as rows of the kind `module`. They decide which imports of any file
    /// are the project's own.
    pub fn replace_modules(&mut self, modules: &[FileRefRecord]) -> Result<()> {
        let sql = "SELECT file_path, target_name FROM file_refs WHERE ref_kind = 'module' ORDER BY file_path";
        let known: Vec<(String, String)> = self.query(sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let is_same = known.len() == modules.len()
            && known.iter().zip(modules).all(|((path, name), m)| *path == m.file_path && *name == m.target_name);
        if is_same {
            return Ok(());
        }
        self.transact(|tx| {
            for (path, _) in &known {
                replace_file_refs(tx, path, &[])?;
            }
            for module in modules {
                replace_file_refs(tx, &module.file_path, std::slice::from_ref(module))?;
            }
            pending::flag_cross_file_edges(tx)
        })
    }

    /// Replaces everything derived from these files. One transaction covers the files, their symbols
    /// and their references, so an interrupted index never leaves a file marked as done without them.
    pub fn replace_files(&mut self, files: &[IndexedFile]) -> Result<()> {
        self.transact(|tx| {
            let mut has_new_symbols = false;
            for f in files {
                has_new_symbols |= replace_file_graph(tx, &f.file, &f.nodes, &f.edges)?;
                replace_file_refs(tx, &f.file.path, &f.refs)?;
                set_disk_stamp(tx, &f.file.path, &f.disk_stamp)?;
            }
            if has_new_symbols { requeue_ui_files(tx) } else { Ok(()) }
        })
    }

    /// Replaces a file's nodes and outgoing edges, and leaves its references as they are.
    pub fn replace_file_graph(&mut self, file: &FileRecord, nodes: &[Node], edges: &[Edge]) -> Result<()> {
        self.transact(|tx| {
            let has_new_symbols = replace_file_graph(tx, file, nodes, edges)?;
            if has_new_symbols { requeue_ui_files(tx) } else { Ok(()) }
        })
    }

    /// Removes a file with its nodes, refs, external links and incident edges.
    pub fn delete_file(&mut self, file_path: &str) -> Result<()> {
        self.transact(|tx| {
            pending::flag_cross_file_edges(tx)?;
            pending::flag_enrichment(tx)?;
            requeue_files_sharing_nodes(tx, file_path)?;
            requeue_ui_files(tx)?;
            for sql in [
                "DELETE FROM edges WHERE src_id IN (SELECT id FROM nodes WHERE file_path = ?1)
                                      OR dst_id IN (SELECT id FROM nodes WHERE file_path = ?1)",
                "DELETE FROM external_links WHERE node_id IN (SELECT id FROM nodes WHERE file_path = ?1)",
                "DELETE FROM file_refs WHERE file_path = ?1",
                "DELETE FROM unresolved_calls WHERE file_path = ?1",
                "DELETE FROM nodes WHERE file_path = ?1",
                "DELETE FROM files WHERE path = ?1",
            ] {
                tx.execute(sql, [file_path])?;
            }
            Ok(())
        })
    }

    /// Replaces the edges that are resolved between files and the calls that could not be, in one step for
    /// concurrent readers. Changes nothing and returns false if files changed after `token` was read.
    pub fn replace_cross_file_edges(
        &mut self,
        token: &str,
        edges: &[Edge],
        unresolved: &[UnresolvedCall],
    ) -> Result<bool> {
        self.transact(|tx| {
            if !pending::clear_cross_file_edges(tx, token)? {
                return Ok(false);
            }
            tx.execute(
                r#"
                DELETE FROM edges
                WHERE provenance IN ('AST_EXTRACTED', 'INFERRED', 'AMBIGUOUS')
                  -- What a file says about its own containers has 1.0
                  AND (kind IN ('IMPORTS', 'CALLS', 'EXTENDS', 'IMPLEMENTS', 'TESTS')
                       OR (kind = 'CONTAINS' AND confidence < 1.0))
                "#,
                [],
            )?;
            Self::upsert_edges_in_tx(tx, edges)?;
            tx.execute("DELETE FROM unresolved_calls", [])?;
            let mut insert = tx.prepare(
                r#"
                INSERT INTO unresolved_calls(file_path, caller_id, target_name, declared_as, line, reason)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                "#,
            )?;
            // One line can hold the same call twice
            for u in unresolved.iter().collect::<BTreeSet<_>>() {
                insert.execute(params![u.file_path, u.caller_id, u.target_name, u.declared_as, u.line, u.reason.as_str()])?;
            }
            pending::flag_change(tx)?;
            Ok(true)
        })
    }

    /// Calls without a link to something that is called `name` where it is declared.
    pub fn unresolved_calls_to(&self, name: &str) -> Result<Vec<UnresolvedCall>> {
        let sql = "SELECT file_path, caller_id, target_name, declared_as, line, reason FROM unresolved_calls
                   WHERE COALESCE(declared_as, target_name) = ?1 ORDER BY file_path, line, caller_id, target_name, reason";
        self.query(sql, [name], |r| {
            Ok(UnresolvedCall {
                file_path: r.get(0)?,
                caller_id: r.get(1)?,
                target_name: r.get(2)?,
                declared_as: r.get(3)?,
                line: r.get(4)?,
                reason: UnresolvedReason::parse(&r.get::<_, String>(5)?),
            })
        })
    }

    pub fn count_unresolved_calls_by_reason(&self) -> Result<BTreeMap<String, usize>> {
        self.count_by("unresolved_calls", "reason")
    }
}

fn set_disk_stamp(tx: &Transaction<'_>, path: &str, stamp: &str) -> Result<()> {
    tx.prepare_cached("UPDATE files SET disk_stamp = ?2 WHERE path = ?1")?.execute([path, stamp])?;
    Ok(())
}

fn upsert_file(tx: &Transaction<'_>, file: &FileRecord) -> Result<()> {
    // Git numbers come from another pass, so a new parse keeps them
    tx.prepare_cached(
        r#"
        INSERT INTO files(path, lang, content_hash, mtime_ns, loc, git_churn, last_modified_ts)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ON CONFLICT(path) DO UPDATE SET
            lang = excluded.lang,
            content_hash = excluded.content_hash,
            mtime_ns = excluded.mtime_ns,
            loc = excluded.loc,
            git_churn = iif(excluded.git_churn > 0, excluded.git_churn, git_churn),
            last_modified_ts = iif(excluded.last_modified_ts > 0, excluded.last_modified_ts, last_modified_ts),
            enriched_hash = ''
        "#,
    )?
    .execute(params![
        file.path,
        file.lang,
        file.content_hash,
        file.mtime_ns,
        file.loc,
        file.git_churn,
        file.last_modified_ts
    ])?;
    Ok(())
}

/// Routes, tables, events, flags, designs and tickets are shared: many files link to one node, but
/// the node is stored under a single file. Before that file's nodes are dropped, queue the other
/// files that link to them, so their links are rebuilt and not silently lost.
fn requeue_files_sharing_nodes(tx: &Transaction<'_>, file_path: &str) -> Result<()> {
    tx.prepare_cached(
        r#"
        UPDATE files SET enriched_hash = ''
        WHERE path != ?1 AND path IN (
            SELECT src.file_path
            FROM nodes shared
            JOIN edges e ON e.dst_id = shared.id
            JOIN nodes src ON src.id = e.src_id
            WHERE shared.file_path = ?1
              AND shared.kind IN ('route', 'table', 'event', 'feature_flag',
                                  'prototype', 'design_component', 'ticket')
        )
        "#,
    )?
    .execute([file_path])?;
    Ok(())
}

fn replace_file_refs(tx: &Transaction<'_>, file_path: &str, refs: &[FileRefRecord]) -> Result<()> {
    tx.prepare_cached("DELETE FROM file_refs WHERE file_path = ?1")?.execute([file_path])?;
    tx.prepare_cached("DELETE FROM unresolved_calls WHERE file_path = ?1")?.execute([file_path])?;
    let mut insert = tx.prepare_cached(
        r#"
        INSERT INTO file_refs(file_path, ref_kind, src_id, target_name, extra, line, flags)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        "#,
    )?;
    for r in refs {
        insert.execute(params![
            r.file_path,
            r.ref_kind,
            r.src_id,
            r.target_name,
            r.extra,
            r.line,
            r.flags,
        ])?;
    }
    Ok(())
}

/// Returns whether the file now declares other symbols than before.
fn replace_file_graph(tx: &Transaction<'_>, file: &FileRecord, nodes: &[Node], edges: &[Edge]) -> Result<bool> {
    pending::flag_cross_file_edges(tx)?;
    requeue_files_sharing_nodes(tx, &file.path)?;

    let old_hash: Option<String> = tx
        .prepare_cached("SELECT content_hash FROM files WHERE path = ?1")?
        .query_row([&file.path], |r| r.get(0))
        .optional()?;
    let old_nodes = tx
        .prepare_cached("SELECT id, kind FROM nodes WHERE file_path = ?1")?
        .query_map([&file.path], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, String)>>>()?;

    // All of these come from the file's own text and return when it is parsed and enriched again
    tx.prepare_cached(
        r#"
        DELETE FROM edges
        WHERE src_id IN (SELECT id FROM nodes WHERE file_path = ?1)
          AND provenance IN ('AST_EXTRACTED', 'INFERRED', 'AMBIGUOUS', 'UI_EXTRACTED', 'FRAMEWORK_RULE')
        "#,
    )?
    .execute([&file.path])?;
    // What a compiler confirmed holds for the text it has read. An upgrade parses the same text again.
    if old_hash.is_some_and(|hash| !hash.is_empty() && hash != file.content_hash) {
        tx.prepare_cached(
            r#"
            DELETE FROM edges
            WHERE provenance = 'COMPILER_VERIFIED'
              AND src_id IN (SELECT id FROM nodes WHERE file_path = ?1)
            "#,
        )?
        .execute([&file.path])?;
    }
    tx.prepare_cached("DELETE FROM nodes WHERE file_path = ?1")?.execute([&file.path])?;
    upsert_file(tx, file)?;
    GraphStore::upsert_nodes_in_tx(tx, nodes)?;
    GraphStore::upsert_edges_in_tx(tx, edges)?;

    let new_ids: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    let removed = old_nodes.iter().filter(|(id, _)| !new_ids.contains(id.as_str()));
    let mut delete_links = tx.prepare_cached(
        r#"
        DELETE FROM edges
        WHERE (src_id = ?1 AND provenance IN ('COMPILER_VERIFIED', 'TICKET_SYNC'))
           OR (dst_id = ?1 AND provenance = 'COMPILER_VERIFIED')
        "#,
    )?;
    for (id, _) in removed {
        delete_links.execute([id])?;
    }

    let old_symbols: HashSet<&str> = old_nodes
        .iter()
        .filter(|(_, kind)| NodeKind::parse(kind).is_code_symbol())
        .map(|(id, _)| id.as_str())
        .collect();
    let new_symbols: HashSet<&str> =
        nodes.iter().filter(|n| n.kind.is_code_symbol()).map(|n| n.id.as_str()).collect();
    Ok(old_symbols != new_symbols)
}

/// Buttons link to their handlers by name, in any file.
fn requeue_ui_files(tx: &Transaction<'_>) -> Result<()> {
    tx.prepare_cached(
        "UPDATE files SET enriched_hash = '' WHERE path LIKE '%.tsx' OR path LIKE '%.jsx'",
    )?
    .execute([])?;
    Ok(())
}

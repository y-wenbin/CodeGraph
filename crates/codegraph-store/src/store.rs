use crate::models::{
    Annotation, Community, Edge, EdgeKind, ExternalLink, FileRecord, FileRefRecord, GraphStats,
    IndexedFile, LocateHit, Node, NodeKind, PendingEnrichment, Provenance, SnapshotDiff, SnapshotEdgeRecord, TraversalNode,
};
use crate::schema::{configure_connection, initialize_schema};
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const CROSS_FILE_EDGES_STALE: &str = "cross_file_edges_stale";
const ENRICHMENT_PENDING: &str = "enrichment_pending";
const EXTRACTION_RULES: &str = "extraction_rules";
const LAST_CHANGE: &str = "last_change";

/// Where nodes are that only the product manifest mentions
pub const PRODUCT_MANIFEST_PATH: &str = ".codegraph/product.yaml";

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

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn delete_meta(&self, key: &str) -> Result<()> {
        self.conn.execute("DELETE FROM meta WHERE key = ?1", [key])?;
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>> {
        let val = self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?;
        Ok(val)
    }

    pub fn upsert_file(&self, file: &FileRecord) -> Result<()> {
        Self::upsert_file_in(&self.conn, file)
    }

    fn upsert_file_in(conn: &Connection, file: &FileRecord) -> Result<()> {
        // Git numbers come from another pass, so a new parse keeps them
        conn.prepare_cached(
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

    pub fn get_file(&self, path: &str) -> Result<Option<FileRecord>> {
        let rec = self
            .conn
            .query_row(
                "SELECT path, lang, content_hash, mtime_ns, loc, git_churn, last_modified_ts FROM files WHERE path = ?1",
                [path],
                |r| {
                    Ok(FileRecord {
                        path: r.get(0)?,
                        lang: r.get(1)?,
                        content_hash: r.get(2)?,
                        mtime_ns: r.get(3)?,
                        loc: r.get(4)?,
                        git_churn: r.get(5)?,
                        last_modified_ts: r.get(6)?,
                    })
                },
            )
            .optional()?;
        Ok(rec)
    }

    pub fn list_files(&self) -> Result<Vec<FileRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, lang, content_hash, mtime_ns, loc, git_churn, last_modified_ts FROM files ORDER BY path",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(FileRecord {
                    path: r.get(0)?,
                    lang: r.get(1)?,
                    content_hash: r.get(2)?,
                    mtime_ns: r.get(3)?,
                    loc: r.get(4)?,
                    git_churn: r.get(5)?,
                    last_modified_ts: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn update_file_git_metrics(&self, path: &str, git_churn: i64, last_modified_ts: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE files SET git_churn = ?2, last_modified_ts = ?3 WHERE path = ?1",
            params![path, git_churn, last_modified_ts],
        )?;
        Ok(())
    }

    pub fn list_file_enriched_hashes(&self) -> Result<HashMap<String, String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, enriched_hash FROM files")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().collect())
    }

    /// What the enrichment has to do now. Read it before the enrichment starts, and pass it to
    /// [`Self::finish_enrichment`].
    pub fn pending_enrichment(&self) -> Result<PendingEnrichment> {
        let token = self.get_meta(ENRICHMENT_PENDING)?;
        let mut stmt = self
            .conn
            .prepare("SELECT path, content_hash FROM files WHERE enriched_hash != content_hash")?;
        let files = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(PendingEnrichment { files, token })
    }

    /// Files that another process changed since stay pending.
    pub fn finish_enrichment(&mut self, done: &PendingEnrichment) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "UPDATE files SET enriched_hash = ?2 WHERE path = ?1 AND content_hash = ?2",
            )?;
            for (path, hash) in &done.files {
                stmt.execute([path, hash])?;
            }
            tx.execute(
                "DELETE FROM meta WHERE key = ?1 AND value = ?2",
                params![ENRICHMENT_PENDING, done.token],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Makes the enrichment pending if `stamp` is another one than at the last call. It stands for files
    /// that the enrichment reads and that are not indexed themselves. With `rescan_files` every indexed
    /// file is looked at again.
    pub fn check_enrichment_input(&mut self, key: &str, stamp: &str, rescan_files: bool) -> Result<()> {
        // Almost always, and without waiting for other writers
        if self.get_meta(key)?.unwrap_or_default() == stamp {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        tx.execute("INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)", [key, stamp])?;
        Self::set_token(&tx, ENRICHMENT_PENDING)?;
        if rescan_files {
            tx.execute("UPDATE files SET enriched_hash = ''", [])?;
        }
        tx.commit()?;
        Ok(())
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
            let stored: Option<String> = conn
                .query_row("SELECT value FROM meta WHERE key = ?1", [EXTRACTION_RULES], |r| r.get(0))
                .optional()?;
            Ok(stored.and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) >= rules)
        };
        // Almost always, and without waiting for other writers
        if is_current(&self.conn)? {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        if is_current(&tx)? {
            return Ok(());
        }
        tx.execute("UPDATE files SET content_hash = '', mtime_ns = 0, enriched_hash = ''", [])?;
        // Older versions left rows of replaced nodes in the search index
        tx.execute_batch(
            r#"
            DELETE FROM nodes_fts;
            INSERT INTO nodes_fts(rowid, id, name, qualified_name, signature, docstring, summary, file_path)
            SELECT rowid, id, name, qualified_name, signature, docstring, summary, file_path FROM nodes;
            "#,
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)",
            params![EXTRACTION_RULES, rules.to_string()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Routes, tables, events, flags, designs and tickets are shared: many files link to one node, but
    /// the node is stored under a single file. Before that file's nodes are dropped, queue the other
    /// files that link to them, so their links are rebuilt and not silently lost.
    fn requeue_files_sharing_nodes(tx: &rusqlite::Transaction<'_>, file_path: &str) -> Result<()> {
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

    /// Points each route, table, event and flag at one stable place: the route's handler, otherwise its
    /// first use by path. Without this the location depends on which file was edited last.
    pub fn settle_shared_node_locations_in_tx(
        tx: &rusqlite::Transaction<'_>,
        provenance: &str,
    ) -> Result<()> {
        tx.prepare_cached(
            r#"
            WITH ranked AS (
                SELECT e.dst_id AS id, src.file_path AS path, e.line AS line,
                       COALESCE(json_extract(e.metadata_json, '$.signature'), shared.signature) AS signature,
                       ROW_NUMBER() OVER (
                           PARTITION BY e.dst_id
                           ORDER BY e.kind != 'EXPOSES_ROUTE', src.file_path, e.line
                       ) AS pos
                FROM edges e
                JOIN nodes shared ON shared.id = e.dst_id
                JOIN nodes src ON src.id = e.src_id
                WHERE e.provenance = ?1
                  AND shared.kind IN ('route', 'table', 'event', 'feature_flag')
            )
            UPDATE nodes
            SET file_path = ranked.path, start_line = ranked.line, end_line = ranked.line,
                signature = ranked.signature
            FROM ranked
            WHERE ranked.pos = 1 AND nodes.id = ranked.id
              AND (nodes.file_path, nodes.start_line, nodes.signature)
                  != (ranked.path, ranked.line, ranked.signature)
            "#,
        )?
        .execute([provenance])?;
        Ok(())
    }

    fn replace_file_refs_in_tx(
        tx: &rusqlite::Transaction<'_>,
        file_path: &str,
        refs: &[FileRefRecord],
    ) -> Result<()> {
        tx.prepare_cached("DELETE FROM file_refs WHERE file_path = ?1")?.execute([file_path])?;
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

    pub fn list_file_refs(&self) -> Result<Vec<FileRefRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT file_path, ref_kind, src_id, target_name, extra, line, flags FROM file_refs ORDER BY file_path, line",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(FileRefRecord {
                    file_path: r.get(0)?,
                    ref_kind: r.get(1)?,
                    src_id: r.get(2)?,
                    target_name: r.get(3)?,
                    extra: r.get(4)?,
                    line: r.get(5)?,
                    flags: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn count_file_refs(&self) -> Result<usize> {
        let n: usize = self
            .conn
            .query_row("SELECT COUNT(*) FROM file_refs", [], |r| r.get(0))?;
        Ok(n)
    }

    /// Replaces everything derived from these files. One transaction covers the files, their symbols
    /// and their references, so an interrupted index never leaves a file marked as done without them.
    pub fn replace_files(&mut self, files: &[IndexedFile]) -> Result<()> {
        let tx = self.conn.transaction()?;
        let mut has_new_symbols = false;
        for f in files {
            has_new_symbols |= Self::replace_file_graph_in_tx(&tx, &f.file, &f.nodes, &f.edges)?;
            Self::replace_file_refs_in_tx(&tx, &f.file.path, &f.refs)?;
        }
        if has_new_symbols {
            Self::requeue_ui_files(&tx)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Replaces a file's nodes and outgoing edges, and leaves its references as they are.
    pub fn replace_file_graph(
        &mut self,
        file: &FileRecord,
        nodes: &[Node],
        edges: &[Edge],
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        if Self::replace_file_graph_in_tx(&tx, file, nodes, edges)? {
            Self::requeue_ui_files(&tx)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Returns whether the file now declares other symbols than before.
    fn replace_file_graph_in_tx(
        tx: &rusqlite::Transaction<'_>,
        file: &FileRecord,
        nodes: &[Node],
        edges: &[Edge],
    ) -> Result<bool> {
        Self::set_token(tx, CROSS_FILE_EDGES_STALE)?;
        Self::requeue_files_sharing_nodes(tx, &file.path)?;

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
        Self::upsert_file_in(tx, file)?;
        Self::upsert_nodes_in_tx(tx, nodes)?;
        Self::upsert_edges_in_tx(tx, edges)?;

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
    fn requeue_ui_files(tx: &rusqlite::Transaction<'_>) -> Result<()> {
        tx.prepare_cached(
            "UPDATE files SET enriched_hash = '' WHERE path LIKE '%.tsx' OR path LIKE '%.jsx'",
        )?
        .execute([])?;
        Ok(())
    }

    /// Flags work to do. Each value is unique, so that whoever did the work can tell whether more came
    /// in meanwhile.
    fn set_token(tx: &rusqlite::Transaction<'_>, key: &str) -> Result<()> {
        tx.prepare_cached("INSERT OR REPLACE INTO meta(key, value) VALUES (?1, hex(randomblob(8)))")?
            .execute([key])?;
        Ok(())
    }

    /// Set from the first changed or deleted file until [`Self::replace_cross_file_edges`] has run, also
    /// when the process stopped in between.
    pub fn stale_cross_file_edges(&self) -> Result<Option<String>> {
        self.get_meta(CROSS_FILE_EDGES_STALE)
    }

    /// Replaces the edges that are resolved between files, in one step for concurrent readers. Changes
    /// nothing and returns false if files changed after `token` was read.
    pub fn replace_cross_file_edges(&mut self, token: &str, edges: &[Edge]) -> Result<bool> {
        let tx = self.conn.transaction()?;
        let is_current = tx.execute(
            "DELETE FROM meta WHERE key = ?1 AND value = ?2",
            [CROSS_FILE_EDGES_STALE, token],
        )? == 1;
        if !is_current {
            return Ok(false);
        }
        tx.execute(
            r#"
            DELETE FROM edges
            WHERE kind IN ('IMPORTS', 'CALLS', 'EXTENDS', 'IMPLEMENTS', 'TESTS')
              AND provenance IN ('AST_EXTRACTED', 'INFERRED', 'AMBIGUOUS')
            "#,
            [],
        )?;
        Self::upsert_edges_in_tx(&tx, edges)?;
        tx.commit()?;
        self.mark_changed()?;
        Ok(true)
    }

    /// Tells other processes that the graph changed. They compare [`Self::last_change`].
    pub fn mark_changed(&self) -> Result<()> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        self.set_meta(LAST_CHANGE, &now.as_nanos().to_string())
    }

    pub fn last_change(&self) -> Result<Option<String>> {
        self.get_meta(LAST_CHANGE)
    }

    /// Removes a file with its nodes, refs, external links and incident edges.
    pub fn delete_file(&mut self, file_path: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        Self::set_token(&tx, CROSS_FILE_EDGES_STALE)?;
        Self::set_token(&tx, ENRICHMENT_PENDING)?;
        Self::requeue_files_sharing_nodes(&tx, file_path)?;
        Self::requeue_ui_files(&tx)?;
        tx.execute(
            r#"
            DELETE FROM edges
            WHERE src_id IN (SELECT id FROM nodes WHERE file_path = ?1)
               OR dst_id IN (SELECT id FROM nodes WHERE file_path = ?1)
            "#,
            [file_path],
        )?;
        tx.execute(
            r#"
            DELETE FROM external_links
            WHERE node_id IN (SELECT id FROM nodes WHERE file_path = ?1)
            "#,
            [file_path],
        )?;
        tx.execute("DELETE FROM file_refs WHERE file_path = ?1", [file_path])?;
        tx.execute("DELETE FROM nodes WHERE file_path = ?1", [file_path])?;
        tx.execute("DELETE FROM files WHERE path = ?1", [file_path])?;
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_nodes(&mut self, nodes: &[Node]) -> Result<()> {
        let tx = self.conn.transaction()?;
        Self::upsert_nodes_in_tx(&tx, nodes)?;
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_nodes_in_tx(tx: &rusqlite::Transaction<'_>, nodes: &[Node]) -> Result<()> {
        let mut stmt = tx.prepare_cached(
            r#"
            INSERT INTO nodes(
                id, kind, name, qualified_name, file_path, start_line, end_line,
                signature, docstring, summary, content_hash, community_id, metrics_json
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
            ON CONFLICT(id) DO UPDATE SET
                kind = excluded.kind,
                name = excluded.name,
                qualified_name = excluded.qualified_name,
                file_path = excluded.file_path,
                start_line = excluded.start_line,
                end_line = excluded.end_line,
                signature = excluded.signature,
                docstring = excluded.docstring,
                summary = excluded.summary,
                content_hash = excluded.content_hash,
                community_id = excluded.community_id,
                metrics_json = excluded.metrics_json
            "#,
        )?;
        for n in nodes {
            stmt.execute(params![
                n.id,
                n.kind.as_str(),
                n.name,
                n.qualified_name,
                n.file_path,
                n.start_line,
                n.end_line,
                n.signature,
                n.docstring,
                n.summary,
                n.content_hash,
                n.community_id,
                n.metrics_json,
            ])?;
        }
        Ok(())
    }

    /// Writes nodes that describe the first use of something, such as a ticket in a comment. A node that
    /// is known from an earlier place, or that `is_from_elsewhere`, stays as it is. One that only the
    /// product manifest mentions is replaced.
    pub fn upsert_first_uses_in_tx(
        tx: &rusqlite::Transaction<'_>,
        nodes: impl IntoIterator<Item = Node>,
        is_from_elsewhere: impl Fn(&Node) -> bool,
    ) -> Result<()> {
        let mut find = tx.prepare_cached(
            r#"
            SELECT id, kind, name, qualified_name, file_path, start_line, end_line,
                   signature, docstring, summary, content_hash, community_id, metrics_json
            FROM nodes WHERE id = ?1
            "#,
        )?;
        let mut to_write = Vec::new();
        for n in nodes {
            let known = find.query_row([&n.id], row_to_node).optional()?;
            let is_kept = known.is_some_and(|known| {
                known.file_path != PRODUCT_MANIFEST_PATH
                    && (is_from_elsewhere(&known)
                        || (&known.file_path, known.start_line) < (&n.file_path, n.start_line))
            });
            if !is_kept {
                to_write.push(n);
            }
        }
        Self::upsert_nodes_in_tx(tx, &to_write)
    }

    pub fn upsert_edges(&mut self, edges: &[Edge]) -> Result<()> {
        let tx = self.conn.transaction()?;
        Self::upsert_edges_in_tx(&tx, edges)?;
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_edges_in_tx(tx: &rusqlite::Transaction<'_>, edges: &[Edge]) -> Result<()> {
        // A guess never replaces what a compiler confirmed
        let mut stmt = tx.prepare_cached(
            r#"
            INSERT INTO edges(
                src_id, dst_id, kind, provenance, confidence, line, metadata_json
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(src_id, dst_id, kind, line) DO UPDATE SET
                provenance = excluded.provenance,
                confidence = excluded.confidence,
                metadata_json = excluded.metadata_json
            WHERE provenance != 'COMPILER_VERIFIED' OR excluded.provenance = 'COMPILER_VERIFIED'
            "#,
        )?;
        for e in edges {
            stmt.execute(params![
                e.src_id,
                e.dst_id,
                e.kind.as_str(),
                e.provenance.as_str(),
                e.confidence,
                e.line,
                e.metadata_json,
            ])?;
        }
        Ok(())
    }

    pub fn upsert_external_links_in_tx(
        tx: &rusqlite::Transaction<'_>,
        links: &[ExternalLink],
    ) -> Result<()> {
        let mut stmt = tx.prepare_cached(
            r#"
            INSERT OR REPLACE INTO external_links(
                id, node_id, provider, external_id, title, status, priority, epic, url, metadata_json, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            "#,
        )?;
        for link in links {
            stmt.execute(params![
                link.id,
                link.node_id,
                link.provider,
                link.external_id,
                link.title,
                link.status,
                link.priority,
                link.epic,
                link.url,
                link.metadata_json,
                link.updated_at,
            ])?;
        }
        Ok(())
    }

    pub fn replace_edges_by_provenance(&mut self, provenance: &Provenance, edges: &[Edge]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM edges WHERE provenance = ?1",
            [provenance.as_str()],
        )?;
        Self::upsert_edges_in_tx(&tx, edges)?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_edges_by_provenance_and_kind(
        &mut self,
        provenance: &Provenance,
        kind: &EdgeKind,
    ) -> Result<()> {
        self.conn.execute(
            "DELETE FROM edges WHERE provenance = ?1 AND kind = ?2",
            params![provenance.as_str(), kind.as_str()],
        )?;
        Ok(())
    }

    pub fn replace_communities(&mut self, communities: &[Community]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM communities", [])?;
        {
            let mut stmt = tx.prepare_cached(
                r#"
                INSERT INTO communities(id, parent_id, level, name, summary, cohesion, node_count)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                "#,
            )?;
            for c in communities {
                stmt.execute(params![
                    c.id,
                    c.parent_id,
                    c.level,
                    c.name,
                    c.summary,
                    c.cohesion,
                    c.node_count
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn assign_node_communities(&mut self, assignments: &[(String, String)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached("UPDATE nodes SET community_id = ?2 WHERE id = ?1")?;
            for (node_id, comm_id) in assignments {
                stmt.execute(params![node_id, comm_id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn update_node_summaries(&mut self, updates: &[(String, String, String)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "UPDATE nodes SET summary = ?2, metrics_json = ?3 WHERE id = ?1",
            )?;
            for (node_id, summary, metrics_json) in updates {
                stmt.execute(params![node_id, summary, metrics_json])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn update_node_metrics(&mut self, updates: &[(String, String)]) -> Result<()> {
        if updates.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut stmt =
                tx.prepare_cached("UPDATE nodes SET metrics_json = ?2 WHERE id = ?1")?;
            for (node_id, metrics_json) in updates {
                stmt.execute(params![node_id, metrics_json])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_nodes_by_ids(&self, ids: &[String]) -> Result<Vec<Node>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(500) {
            let placeholders = vec!["?"; chunk.len()].join(",");
            let sql = format!(
                "SELECT id, kind, name, qualified_name, file_path, start_line, end_line, \
                        signature, docstring, summary, content_hash, community_id, metrics_json \
                 FROM nodes WHERE id IN ({placeholders})"
            );
            let mut stmt = self.conn.prepare(&sql)?;
            let params_iter = rusqlite::params_from_iter(chunk.iter().map(|s| s.as_str()));
            let rows = stmt
                .query_map(params_iter, row_to_node)?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            out.extend(rows);
        }
        Ok(out)
    }

    pub fn get_edges_between(&self, ids: &[String]) -> Result<Vec<Edge>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let id_set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let mut out = Vec::new();
        for chunk in ids.chunks(500) {
            let placeholders = vec!["?"; chunk.len()].join(",");
            let sql = format!(
                "SELECT src_id, dst_id, kind, provenance, confidence, line, metadata_json \
                 FROM edges WHERE src_id IN ({placeholders}) ORDER BY src_id, dst_id, kind, line"
            );
            let mut stmt = self.conn.prepare(&sql)?;
            let params_iter = rusqlite::params_from_iter(chunk.iter().map(|s| s.as_str()));
            for row in stmt.query_map(params_iter, row_to_edge)? {
                let edge = row?;
                if id_set.contains(edge.dst_id.as_str()) {
                    out.push(edge);
                }
            }
        }
        Ok(out)
    }

    pub fn list_edges_by_kind(&self, kind: &EdgeKind) -> Result<Vec<Edge>> {
        let mut stmt = self.conn.prepare(
            "SELECT src_id, dst_id, kind, provenance, confidence, line, metadata_json FROM edges WHERE kind = ?1 ORDER BY src_id, dst_id, kind, line",
        )?;
        let rows = stmt
            .query_map([kind.as_str()], row_to_edge)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn has_any_product_nodes(&self) -> Result<bool> {
        let exists: i64 = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM nodes WHERE kind IN ('feature','prototype','design_component','ui_surface','ui_element','ticket','feature_flag'))",
            [],
            |r| r.get(0),
        )?;
        Ok(exists != 0)
    }

    pub fn get_node(&self, id: &str) -> Result<Option<Node>> {
        let node = self
            .conn
            .query_row(
                r#"
                SELECT id, kind, name, qualified_name, file_path, start_line, end_line,
                       signature, docstring, summary, content_hash, community_id, metrics_json
                FROM nodes WHERE id = ?1
                "#,
                [id],
                row_to_node,
            )
            .optional()?;
        Ok(node)
    }

    pub fn list_nodes(&self) -> Result<Vec<Node>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, kind, name, qualified_name, file_path, start_line, end_line,
                   signature, docstring, summary, content_hash, community_id, metrics_json
            FROM nodes ORDER BY file_path, start_line, id
            "#,
        )?;
        let rows = stmt
            .query_map([], row_to_node)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_nodes_in_file(&self, file_path: &str) -> Result<Vec<Node>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, kind, name, qualified_name, file_path, start_line, end_line,
                   signature, docstring, summary, content_hash, community_id, metrics_json
            FROM nodes WHERE file_path = ?1 ORDER BY start_line, id
            "#,
        )?;
        let rows = stmt
            .query_map([file_path], row_to_node)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_nodes_by_kind(&self, kind: &NodeKind) -> Result<Vec<Node>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, kind, name, qualified_name, file_path, start_line, end_line,
                   signature, docstring, summary, content_hash, community_id, metrics_json
            FROM nodes WHERE kind = ?1 ORDER BY name, id
            "#,
        )?;
        let rows = stmt
            .query_map([kind.as_str()], row_to_node)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn delete_nodes_by_kind(&self, kind: &NodeKind) -> Result<usize> {
        let n = self
            .conn
            .execute("DELETE FROM nodes WHERE kind = ?1", [kind.as_str()])?;
        Ok(n)
    }

    pub fn upsert_external_link(&self, link: &ExternalLink) -> Result<()> {
        self.conn.execute(
            r#"
            INSERT OR REPLACE INTO external_links(
                id, node_id, provider, external_id, title, status, priority, epic, url, metadata_json, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            "#,
            params![
                link.id,
                link.node_id,
                link.provider,
                link.external_id,
                link.title,
                link.status,
                link.priority,
                link.epic,
                link.url,
                link.metadata_json,
                link.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn upsert_external_links(&mut self, links: &[ExternalLink]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                r#"
                INSERT OR REPLACE INTO external_links(
                    id, node_id, provider, external_id, title, status, priority, epic, url, metadata_json, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                "#,
            )?;
            for link in links {
                stmt.execute(params![
                    link.id,
                    link.node_id,
                    link.provider,
                    link.external_id,
                    link.title,
                    link.status,
                    link.priority,
                    link.epic,
                    link.url,
                    link.metadata_json,
                    link.updated_at,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_external_links(&self, node_id: Option<&str>) -> Result<Vec<ExternalLink>> {
        let mut out = Vec::new();
        if let Some(nid) = node_id {
            let mut stmt = self.conn.prepare(
                r#"
                SELECT id, node_id, provider, external_id, title, status, priority, epic, url, metadata_json, updated_at
                FROM external_links WHERE node_id = ?1 ORDER BY updated_at DESC, id
                "#,
            )?;
            for r in stmt.query_map([nid], row_to_external_link)? {
                out.push(r?);
            }
        } else {
            let mut stmt = self.conn.prepare(
                r#"
                SELECT id, node_id, provider, external_id, title, status, priority, epic, url, metadata_json, updated_at
                FROM external_links ORDER BY provider, external_id, id
                "#,
            )?;
            for r in stmt.query_map([], row_to_external_link)? {
                out.push(r?);
            }
        }
        Ok(out)
    }

    pub fn find_external_links_by_external_id(&self, external_id: &str) -> Result<Vec<ExternalLink>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, node_id, provider, external_id, title, status, priority, epic, url, metadata_json, updated_at
            FROM external_links WHERE lower(external_id) = lower(?1) ORDER BY updated_at DESC
            "#,
        )?;
        let rows = stmt
            .query_map([external_id], row_to_external_link)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_edges(&self) -> Result<Vec<Edge>> {
        let mut stmt = self.conn.prepare(
            "SELECT src_id, dst_id, kind, provenance, confidence, line, metadata_json FROM edges ORDER BY src_id, dst_id, kind, line",
        )?;
        let rows = stmt
            .query_map([], row_to_edge)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_communities(&self) -> Result<Vec<Community>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, parent_id, level, name, summary, cohesion, node_count FROM communities ORDER BY level, node_count DESC, id",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Community {
                    id: r.get(0)?,
                    parent_id: r.get(1)?,
                    level: r.get(2)?,
                    name: r.get(3)?,
                    summary: r.get(4)?,
                    cohesion: r.get(5)?,
                    node_count: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn neighbors_out(&self, src_id: &str) -> Result<Vec<Edge>> {
        let mut stmt = self.conn.prepare(
            "SELECT src_id, dst_id, kind, provenance, confidence, line, metadata_json FROM edges WHERE src_id = ?1 ORDER BY src_id, dst_id, kind, line",
        )?;
        let rows = stmt
            .query_map([src_id], row_to_edge)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn neighbors_in(&self, dst_id: &str) -> Result<Vec<Edge>> {
        let mut stmt = self.conn.prepare(
            "SELECT src_id, dst_id, kind, provenance, confidence, line, metadata_json FROM edges WHERE dst_id = ?1 ORDER BY src_id, dst_id, kind, line",
        )?;
        let rows = stmt
            .query_map([dst_id], row_to_edge)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Full-text search with exact names first. Punctuation in the query is safe.
    pub fn locate(
        &self,
        query: &str,
        kind_filter: Option<&NodeKind>,
        limit: usize,
    ) -> Result<Vec<LocateHit>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        let fts_expr = build_safe_fts_query(trimmed);
        let fetch_limit = (limit.max(1) * 4) as i64;
        let mut hits: Vec<LocateHit> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        {
            let mut stmt = self.conn.prepare(
                r#"
                SELECT id, kind, name, qualified_name, file_path, start_line, end_line,
                       signature, docstring, summary, content_hash, community_id, metrics_json
                FROM nodes
                WHERE id = ?1 OR lower(name) = lower(?1) OR lower(qualified_name) = lower(?1)
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![trimmed, fetch_limit], row_to_node)?;
            for row in rows {
                let node = row?;
                if kind_filter.map(|k| &node.kind == k).unwrap_or(true) && seen.insert(node.id.clone())
                {
                    let score = if node.id == trimmed || node.name.eq_ignore_ascii_case(trimmed) {
                        100.0
                    } else {
                        90.0
                    };
                    hits.push(LocateHit { node, score });
                }
            }
        }

        if !fts_expr.is_empty() {
            let sql = r#"
                SELECT n.id, n.kind, n.name, n.qualified_name, n.file_path, n.start_line, n.end_line,
                       n.signature, n.docstring, n.summary, n.content_hash, n.community_id, n.metrics_json,
                       bm25(nodes_fts, 10.0, 5.0, 3.0, 2.0, 2.0, 1.5) AS rank
                FROM nodes_fts
                JOIN nodes n ON n.rowid = nodes_fts.rowid
                WHERE nodes_fts MATCH ?1
                ORDER BY rank ASC
                LIMIT ?2
            "#;
            if let Ok(mut stmt) = self.conn.prepare(sql) {
                let rows = stmt.query_map(params![fts_expr, fetch_limit], |r| {
                    let node = row_to_node(r)?;
                    let bm25_rank: f64 = r.get(13)?;
                    Ok((node, bm25_rank))
                })?;
                for row in rows {
                    let (node, bm25_rank) = row?;
                    if kind_filter.map(|k| &node.kind == k).unwrap_or(true)
                        && seen.insert(node.id.clone())
                    {
                        // `bm25()` is negative, and lower is better
                        let score = (50.0 - bm25_rank).max(1.0);
                        hits.push(LocateHit { node, score });
                    }
                }
            }
        }

        // Substring match, for what the tokenizer splits differently
        if hits.len() < limit && trimmed.chars().any(|c| c.is_alphanumeric()) {
            let escaped = trimmed
                .to_lowercase()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            let pattern = format!("%{escaped}%");
            let mut stmt = self.conn.prepare(
                r#"
                SELECT id, kind, name, qualified_name, file_path, start_line, end_line,
                       signature, docstring, summary, content_hash, community_id, metrics_json
                FROM nodes
                WHERE lower(name) LIKE ?1 ESCAPE '\'
                   OR lower(qualified_name) LIKE ?1 ESCAPE '\'
                   OR lower(file_path) LIKE ?1 ESCAPE '\'
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![pattern, fetch_limit], row_to_node)?;
            for row in rows {
                let node = row?;
                if kind_filter.map(|k| &node.kind == k).unwrap_or(true) && seen.insert(node.id.clone())
                {
                    hits.push(LocateHit { node, score: 10.0 });
                }
            }
        }

        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.node.id.cmp(&b.node.id))
        });
        hits.truncate(limit);
        Ok(hits)
    }

    /// Everything reachable from `src` within k hops.
    pub fn traverse_forward(
        &self,
        start_id: &str,
        max_depth: i64,
        allowed_kinds: Option<&[EdgeKind]>,
    ) -> Result<Vec<TraversalNode>> {
        let mut stmt = self.conn.prepare(
            r#"
            WITH RECURSIVE walk(node_id, depth, via_kind, from_id, path) AS (
                SELECT ?1, 0, 'ROOT', ?1, '|' || ?1 || '|'
                UNION ALL
                SELECT e.dst_id, w.depth + 1, e.kind, e.src_id, w.path || e.dst_id || '|'
                FROM walk w
                JOIN edges e ON e.src_id = w.node_id
                WHERE w.depth < ?2
                  AND instr(w.path, '|' || e.dst_id || '|') = 0
            )
            SELECT node_id, MIN(depth) as min_depth, via_kind, from_id
            FROM walk
            WHERE depth > 0
            GROUP BY node_id
            ORDER BY min_depth ASC, node_id ASC
            "#,
        )?;
        let rows = stmt
            .query_map(params![start_id, max_depth], |r| {
                Ok(TraversalNode {
                    node_id: r.get(0)?,
                    depth: r.get(1)?,
                    via_kind: r.get(2)?,
                    from_id: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(filter_traversal_by_kinds(rows, allowed_kinds))
    }

    /// Callers and dependents within k hops.
    pub fn traverse_reverse(
        &self,
        target_id: &str,
        max_depth: i64,
        allowed_kinds: Option<&[EdgeKind]>,
    ) -> Result<Vec<TraversalNode>> {
        let mut stmt = self.conn.prepare(
            r#"
            WITH RECURSIVE walk(node_id, depth, via_kind, from_id, path) AS (
                SELECT ?1, 0, 'ROOT', ?1, '|' || ?1 || '|'
                UNION ALL
                SELECT e.src_id, w.depth + 1, e.kind, e.dst_id, w.path || e.src_id || '|'
                FROM walk w
                JOIN edges e ON e.dst_id = w.node_id
                WHERE w.depth < ?2
                  AND instr(w.path, '|' || e.src_id || '|') = 0
            )
            SELECT node_id, MIN(depth) as min_depth, via_kind, from_id
            FROM walk
            WHERE depth > 0
            GROUP BY node_id
            ORDER BY min_depth ASC, node_id ASC
            "#,
        )?;
        let rows = stmt
            .query_map(params![target_id, max_depth], |r| {
                Ok(TraversalNode {
                    node_id: r.get(0)?,
                    depth: r.get(1)?,
                    via_kind: r.get(2)?,
                    from_id: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(filter_traversal_by_kinds(rows, allowed_kinds))
    }

    /// Dependency path search for `forbid_paths` in `.codegraph/policy.yaml`.
    pub fn find_bounded_dependency_paths(
        &self,
        start_id: &str,
        max_depth: i64,
        targets: &HashSet<&str>,
    ) -> Result<Vec<Vec<String>>> {
        let mut stmt = self.conn.prepare_cached(
            r#"
            WITH RECURSIVE walk(node_id, depth, path) AS (
                SELECT ?1, 0, '|' || ?1 || '|'
                UNION ALL
                SELECT e.dst_id, w.depth + 1, w.path || e.dst_id || '|'
                FROM walk w
                JOIN edges e ON e.src_id = w.node_id
                WHERE w.depth < ?2
                  AND e.kind IN (
                      'IMPORTS', 'CALLS', 'USES', 'EXTENDS', 'IMPLEMENTS',
                      'TRIGGERS', 'CALLS_ROUTE', 'EXPOSES_ROUTE',
                      'READS_TABLE', 'WRITES_TABLE', 'PUBLISHES_EVENT', 'SUBSCRIBES_EVENT'
                  )
                  AND instr(w.path, '|' || e.dst_id || '|') = 0
            )
            SELECT node_id, path
            FROM walk
            WHERE depth > 0
            ORDER BY depth ASC
            "#,
        )?;
        let mut out = Vec::new();
        let mut seen_targets: HashSet<String> = HashSet::new();
        let rows = stmt.query_map(params![start_id, max_depth], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (node_id, raw_path) = row?;
            if targets.contains(node_id.as_str()) && seen_targets.insert(node_id) {
                let steps: Vec<String> = raw_path
                    .split('|')
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .collect();
                out.push(steps);
                if out.len() >= 10 {
                    break;
                }
            }
        }
        Ok(out)
    }

    /// Shortest directed path.
    pub fn shortest_path(
        &self,
        from_id: &str,
        to_id: &str,
        max_depth: usize,
    ) -> Result<Option<Vec<String>>> {
        if from_id == to_id {
            return Ok(Some(vec![from_id.to_string()]));
        }
        let mut queue: VecDeque<(String, usize)> = VecDeque::new();
        let mut parent: HashMap<String, String> = HashMap::new();
        let mut visited: HashSet<String> = HashSet::new();

        queue.push_back((from_id.to_string(), 0));
        visited.insert(from_id.to_string());

        let mut stmt = self
            .conn
            .prepare_cached("SELECT DISTINCT dst_id FROM edges WHERE src_id = ?1")?;

        while let Some((curr, depth)) = queue.pop_front() {
            if depth >= max_depth {
                continue;
            }
            let nexts: Vec<String> = stmt
                .query_map([&curr], |r| r.get(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?;

            for next in nexts {
                if visited.insert(next.clone()) {
                    parent.insert(next.clone(), curr.clone());
                    if next == to_id {
                        let mut path = vec![next];
                        let mut cur = to_id.to_string();
                        while let Some(p) = parent.get(&cur) {
                            path.push(p.clone());
                            cur = p.clone();
                        }
                        path.reverse();
                        return Ok(Some(path));
                    }
                    queue.push_back((next, depth + 1));
                }
            }
        }
        Ok(None)
    }

    pub fn save_snapshot(&mut self, name: &str, git_head: &str) -> Result<usize> {
        let now = unix_now();
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM snapshots WHERE name = ?1", [name])?;
        tx.execute(
            "INSERT INTO snapshots(name, git_head, created_at) VALUES (?1, ?2, ?3)",
            params![name, git_head, now],
        )?;
        let count = tx.execute(
            r#"
            INSERT OR IGNORE INTO snapshot_edges(snapshot_name, src_id, dst_id, kind, provenance)
            SELECT ?1, src_id, dst_id, kind, provenance FROM edges
            "#,
            [name],
        )?;
        tx.commit()?;
        Ok(count)
    }

    /// Lists saved snapshots as `(name, git_head, created_at)`, newest first.
    pub fn list_snapshots(&self) -> Result<Vec<(String, String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT name, git_head, created_at FROM snapshots ORDER BY created_at DESC, name",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn diff_snapshots(&self, base_name: &str, head_name: &str) -> Result<SnapshotDiff> {
        let added = self.query_snapshot_edge_diff(head_name, base_name)?;
        let removed = self.query_snapshot_edge_diff(base_name, head_name)?;
        Ok(SnapshotDiff {
            base: base_name.to_string(),
            head: head_name.to_string(),
            added_edges: added,
            removed_edges: removed,
        })
    }

    pub fn diff_snapshot_against_current(&self, base_name: &str) -> Result<SnapshotDiff> {
        let mut added_stmt = self.conn.prepare(
            r#"
            SELECT DISTINCT e.src_id, e.dst_id, e.kind, e.provenance
            FROM edges e
            LEFT JOIN snapshot_edges s
              ON s.snapshot_name = ?1 AND s.src_id = e.src_id AND s.dst_id = e.dst_id AND s.kind = e.kind
            WHERE s.src_id IS NULL
            ORDER BY e.src_id, e.dst_id, e.kind
            "#,
        )?;
        let added_edges = added_stmt
            .query_map([base_name], |r| {
                Ok(SnapshotEdgeRecord {
                    src_id: r.get(0)?,
                    dst_id: r.get(1)?,
                    kind: r.get(2)?,
                    provenance: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut removed_stmt = self.conn.prepare(
            r#"
            SELECT s.src_id, s.dst_id, s.kind, s.provenance
            FROM snapshot_edges s
            LEFT JOIN edges e
              ON e.src_id = s.src_id AND e.dst_id = s.dst_id AND e.kind = s.kind
            WHERE s.snapshot_name = ?1 AND e.src_id IS NULL
            ORDER BY s.src_id, s.dst_id, s.kind
            "#,
        )?;
        let removed_edges = removed_stmt
            .query_map([base_name], |r| {
                Ok(SnapshotEdgeRecord {
                    src_id: r.get(0)?,
                    dst_id: r.get(1)?,
                    kind: r.get(2)?,
                    provenance: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(SnapshotDiff {
            base: base_name.to_string(),
            head: "CURRENT".to_string(),
            added_edges,
            removed_edges,
        })
    }

    fn query_snapshot_edge_diff(
        &self,
        lhs: &str,
        rhs: &str,
    ) -> Result<Vec<SnapshotEdgeRecord>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT a.src_id, a.dst_id, a.kind, a.provenance
            FROM snapshot_edges a
            LEFT JOIN snapshot_edges b
              ON b.snapshot_name = ?2 AND b.src_id = a.src_id AND b.dst_id = a.dst_id AND b.kind = a.kind
            WHERE a.snapshot_name = ?1 AND b.src_id IS NULL
            ORDER BY a.src_id, a.dst_id, a.kind
            "#,
        )?;
        let rows = stmt
            .query_map(params![lhs, rhs], |r| {
                Ok(SnapshotEdgeRecord {
                    src_id: r.get(0)?,
                    dst_id: r.get(1)?,
                    kind: r.get(2)?,
                    provenance: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn upsert_annotation(&self, ann: &Annotation) -> Result<()> {
        self.conn.execute(
            r#"
            INSERT OR REPLACE INTO annotations(id, target_id, author, kind, body, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            "#,
            params![
                ann.id,
                ann.target_id,
                ann.author,
                ann.kind,
                ann.body,
                ann.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn list_annotations(&self, target_id: Option<&str>) -> Result<Vec<Annotation>> {
        let mut rows_out = Vec::new();
        if let Some(tid) = target_id {
            let mut stmt = self.conn.prepare(
                "SELECT id, target_id, author, kind, body, updated_at FROM annotations WHERE target_id = ?1 ORDER BY updated_at DESC",
            )?;
            for r in stmt.query_map([tid], row_to_annotation)? {
                rows_out.push(r?);
            }
        } else {
            let mut stmt = self.conn.prepare(
                "SELECT id, target_id, author, kind, body, updated_at FROM annotations ORDER BY target_id, updated_at DESC",
            )?;
            for r in stmt.query_map([], row_to_annotation)? {
                rows_out.push(r?);
            }
        }
        Ok(rows_out)
    }

    pub fn export_annotations_yaml(&self, yaml_path: &Path) -> Result<usize> {
        let anns = self.list_annotations(None)?;
        if let Some(parent) = yaml_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = serde_yaml::to_string(&anns)?;
        std::fs::write(yaml_path, body)?;
        Ok(anns.len())
    }

    pub fn import_annotations_yaml(&self, yaml_path: &Path) -> Result<usize> {
        if !yaml_path.exists() {
            return Ok(0);
        }
        let raw = std::fs::read_to_string(yaml_path)?;
        let anns: Vec<Annotation> = serde_yaml::from_str(&raw)?;
        for ann in &anns {
            self.upsert_annotation(ann)?;
        }
        Ok(anns.len())
    }

    pub fn stats(&self) -> Result<GraphStats> {
        let files: usize = self
            .conn
            .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))?;
        let nodes: usize = self
            .conn
            .query_row("SELECT COUNT(*) FROM nodes", [], |r| r.get(0))?;
        let edges: usize = self
            .conn
            .query_row("SELECT COUNT(*) FROM edges", [], |r| r.get(0))?;
        let communities: usize = self
            .conn
            .query_row("SELECT COUNT(*) FROM communities", [], |r| r.get(0))?;
        let annotations: usize = self
            .conn
            .query_row("SELECT COUNT(*) FROM annotations", [], |r| r.get(0))?;
        let journal_mode: String = self
            .conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))?;

        let by_node_kind = count_grouped(&self.conn, "SELECT kind, COUNT(*) FROM nodes GROUP BY kind")?;
        let by_edge_kind = count_grouped(&self.conn, "SELECT kind, COUNT(*) FROM edges GROUP BY kind")?;
        let by_provenance =
            count_grouped(&self.conn, "SELECT provenance, COUNT(*) FROM edges GROUP BY provenance")?;

        Ok(GraphStats {
            files,
            nodes,
            edges,
            communities,
            annotations,
            by_node_kind,
            by_edge_kind,
            by_provenance,
            journal_mode,
        })
    }
}

fn count_grouped(conn: &Connection, sql: &str) -> Result<BTreeMap<String, usize>> {
    let mut map = BTreeMap::new();
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, usize>(1)?)))?;
    for row in rows {
        let (k, v) = row?;
        map.insert(k, v);
    }
    Ok(map)
}

fn row_to_node(r: &rusqlite::Row<'_>) -> rusqlite::Result<Node> {
    let kind_s: String = r.get(1)?;
    Ok(Node {
        id: r.get(0)?,
        kind: NodeKind::parse(&kind_s),
        name: r.get(2)?,
        qualified_name: r.get(3)?,
        file_path: r.get(4)?,
        start_line: r.get(5)?,
        end_line: r.get(6)?,
        signature: r.get(7)?,
        docstring: r.get(8)?,
        summary: r.get(9)?,
        content_hash: r.get(10)?,
        community_id: r.get(11)?,
        metrics_json: r.get(12)?,
    })
}

fn row_to_edge(r: &rusqlite::Row<'_>) -> rusqlite::Result<Edge> {
    let kind_s: String = r.get(2)?;
    let prov_s: String = r.get(3)?;
    Ok(Edge {
        src_id: r.get(0)?,
        dst_id: r.get(1)?,
        kind: EdgeKind::parse(&kind_s),
        provenance: Provenance::parse(&prov_s),
        confidence: r.get(4)?,
        line: r.get(5)?,
        metadata_json: r.get(6)?,
    })
}

fn row_to_annotation(r: &rusqlite::Row<'_>) -> rusqlite::Result<Annotation> {
    Ok(Annotation {
        id: r.get(0)?,
        target_id: r.get(1)?,
        author: r.get(2)?,
        kind: r.get(3)?,
        body: r.get(4)?,
        updated_at: r.get(5)?,
    })
}

fn row_to_external_link(r: &rusqlite::Row<'_>) -> rusqlite::Result<ExternalLink> {
    Ok(ExternalLink {
        id: r.get(0)?,
        node_id: r.get(1)?,
        provider: r.get(2)?,
        external_id: r.get(3)?,
        title: r.get(4)?,
        status: r.get(5)?,
        priority: r.get(6)?,
        epic: r.get(7)?,
        url: r.get(8)?,
        metadata_json: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

fn filter_traversal_by_kinds(
    rows: Vec<TraversalNode>,
    allowed: Option<&[EdgeKind]>,
) -> Vec<TraversalNode> {
    match allowed {
        None => rows,
        Some(kinds) => {
            let allowed_set: HashSet<&str> = kinds.iter().map(|k| k.as_str()).collect();
            rows.into_iter()
                .filter(|r| allowed_set.contains(r.via_kind.as_str()))
                .collect()
        }
    }
}

fn build_safe_fts_query(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '.')
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect();
    tokens.join(" OR ")
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

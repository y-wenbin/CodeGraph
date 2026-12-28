//! Writes records of the graph that do not belong to one source file. Functions with `_in_tx` leave the
//! transaction to the caller.

use super::{read::{row_to_node, NODE_COLUMNS}, GraphStore};
use crate::models::{Community, Edge, ExternalLink, Node, Provenance};
use crate::names::{is_project_file, PRODUCT_MANIFEST};
use anyhow::Result;
use rusqlite::{params, OptionalExtension, Transaction};

impl GraphStore {
    pub fn upsert_nodes(&mut self, nodes: &[Node]) -> Result<()> {
        self.transact(|tx| Self::upsert_nodes_in_tx(tx, nodes))
    }

    pub fn upsert_nodes_in_tx(tx: &Transaction<'_>, nodes: &[Node]) -> Result<()> {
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
        tx: &Transaction<'_>,
        nodes: impl IntoIterator<Item = Node>,
        is_from_elsewhere: impl Fn(&Node) -> bool,
    ) -> Result<()> {
        let mut find = tx.prepare_cached(&format!("SELECT {NODE_COLUMNS} FROM nodes n WHERE n.id = ?1"))?;
        let mut to_write = Vec::new();
        for n in nodes {
            let known = find.query_row([&n.id], row_to_node).optional()?;
            let is_kept = known.is_some_and(|known| {
                !is_project_file(&known.file_path, PRODUCT_MANIFEST)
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
        self.transact(|tx| Self::upsert_edges_in_tx(tx, edges))
    }

    pub fn upsert_edges_in_tx(tx: &Transaction<'_>, edges: &[Edge]) -> Result<()> {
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

    pub fn replace_edges_by_provenance(&mut self, provenance: &Provenance, edges: &[Edge]) -> Result<()> {
        self.transact(|tx| {
            tx.execute("DELETE FROM edges WHERE provenance = ?1", [provenance.as_str()])?;
            Self::upsert_edges_in_tx(tx, edges)
        })
    }

    pub fn upsert_external_links(&mut self, links: &[ExternalLink]) -> Result<()> {
        self.transact(|tx| Self::upsert_external_links_in_tx(tx, links))
    }

    pub fn upsert_external_links_in_tx(
        tx: &Transaction<'_>,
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

    /// Points each route, table, event and flag at one stable place: the route's handler, otherwise its
    /// first use by path. Without this the location depends on which file was edited last.
    pub fn settle_shared_node_locations_in_tx(
        tx: &Transaction<'_>,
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

    pub fn replace_communities(&mut self, communities: &[Community]) -> Result<()> {
        self.transact(|tx| {
            tx.execute("DELETE FROM communities", [])?;
            let mut insert = tx.prepare(
                r#"
                INSERT INTO communities(id, parent_id, level, name, summary, cohesion, node_count)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                "#,
            )?;
            for c in communities {
                insert.execute(params![c.id, c.parent_id, c.level, c.name, c.summary, c.cohesion, c.node_count])?;
            }
            Ok(())
        })
    }

    /// Each entry is the id of a node and of its community.
    pub fn assign_node_communities(&mut self, assignments: &[(String, String)]) -> Result<()> {
        self.transact(|tx| {
            let mut assign = tx.prepare("UPDATE nodes SET community_id = ?2 WHERE id = ?1")?;
            for (node_id, community_id) in assignments {
                assign.execute([node_id, community_id])?;
            }
            Ok(())
        })
    }

    /// Each entry is the id of a node, its summary and its `metrics_json`.
    pub fn update_node_summaries(&mut self, updates: &[(String, String, String)]) -> Result<()> {
        self.transact(|tx| {
            let mut update = tx.prepare("UPDATE nodes SET summary = ?2, metrics_json = ?3 WHERE id = ?1")?;
            for (node_id, summary, metrics_json) in updates {
                update.execute([node_id, summary, metrics_json])?;
            }
            Ok(())
        })
    }

    /// Each entry is the id of a node and its `metrics_json`.
    pub fn update_node_metrics(&mut self, updates: &[(String, String)]) -> Result<()> {
        self.transact(|tx| {
            let mut update = tx.prepare("UPDATE nodes SET metrics_json = ?2 WHERE id = ?1")?;
            for (node_id, metrics_json) in updates {
                update.execute([node_id, metrics_json])?;
            }
            Ok(())
        })
    }
}

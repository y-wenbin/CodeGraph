//! Reads nodes, edges, communities and external links, always in the same order.

use super::GraphStore;
use crate::models::{Community, Edge, EdgeKind, ExternalLink, Node, NodeKind, Provenance, UnreadLines};
use anyhow::Result;
use rusqlite::{params_from_iter, OptionalExtension, Params, Row};
use std::collections::{HashMap, HashSet};

/// Of a table with the alias `n`, for [`row_to_node`]
pub(super) const NODE_COLUMNS: &str = "n.id, n.kind, n.name, n.qualified_name, n.file_path, n.start_line, n.end_line, \
     n.signature, n.docstring, n.summary, n.content_hash, n.community_id, n.metrics_json";
const EXTERNAL_LINK_COLUMNS: &str =
    "id, node_id, provider, external_id, title, status, priority, epic, url, metadata_json, updated_at";
/// SQLite limits how many values a statement can have.
const MAX_IDS_PER_QUERY: usize = 500;

impl GraphStore {
    fn query_nodes(&self, rest: &str, params: impl Params) -> Result<Vec<Node>> {
        self.query(&format!("SELECT {NODE_COLUMNS} FROM nodes n {rest}"), params, row_to_node)
    }

    pub(super) fn query_edges(&self, condition: &str, params: impl Params) -> Result<Vec<Edge>> {
        let sql = format!(
            "SELECT src_id, dst_id, kind, provenance, confidence, line, metadata_json FROM edges \
             WHERE {condition} ORDER BY src_id, dst_id, kind, line"
        );
        self.query(&sql, params, row_to_edge)
    }

    pub fn get_node(&self, id: &str) -> Result<Option<Node>> {
        let mut stmt = self.conn.prepare_cached(&format!("SELECT {NODE_COLUMNS} FROM nodes n WHERE n.id = ?1"))?;
        Ok(stmt.query_row([id], row_to_node).optional()?)
    }

    /// Those that exist, by id.
    pub fn get_nodes_by_ids<'a>(&self, ids: impl IntoIterator<Item = &'a String>) -> Result<HashMap<String, Node>> {
        let ids: Vec<&String> = ids.into_iter().collect();
        let mut nodes = HashMap::with_capacity(ids.len());
        for chunk in ids.chunks(MAX_IDS_PER_QUERY) {
            let found = self.query_nodes(&format!("WHERE n.id IN ({})", placeholders(chunk.len())), params_from_iter(chunk))?;
            nodes.extend(found.into_iter().map(|n| (n.id.clone(), n)));
        }
        Ok(nodes)
    }

    pub fn list_nodes(&self) -> Result<Vec<Node>> {
        self.query_nodes("ORDER BY file_path, start_line, id", [])
    }

    pub fn list_nodes_in_file(&self, file_path: &str) -> Result<Vec<Node>> {
        self.query_nodes("WHERE file_path = ?1 ORDER BY start_line, id", [file_path])
    }

    pub fn list_nodes_by_kind(&self, kind: &NodeKind) -> Result<Vec<Node>> {
        self.query_nodes("WHERE kind = ?1 ORDER BY name, id", [kind.as_str()])
    }

    /// Path, number of lines and unread lines of every source file that has some.
    pub fn list_partly_read_files(&self) -> Result<Vec<(String, i64, UnreadLines)>> {
        let sql = "SELECT file_path, end_line, json_extract(metrics_json, '$.syntax_errors')
                   FROM nodes WHERE kind = 'file' AND metrics_json LIKE '%\"syntax_errors\"%' ORDER BY file_path";
        let files: Vec<(String, i64, String)> = self.query(sql, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        files.into_iter().map(|(path, loc, unread)| Ok((path, loc, serde_json::from_str(&unread)?))).collect()
    }

    pub fn list_edges(&self) -> Result<Vec<Edge>> {
        self.query_edges("TRUE", [])
    }

    pub fn list_edges_by_kind(&self, kind: &EdgeKind) -> Result<Vec<Edge>> {
        self.query_edges("kind = ?1", [kind.as_str()])
    }

    pub fn neighbors_out(&self, src_id: &str) -> Result<Vec<Edge>> {
        self.query_edges("src_id = ?1", [src_id])
    }

    pub fn neighbors_in(&self, dst_id: &str) -> Result<Vec<Edge>> {
        self.query_edges("dst_id = ?1", [dst_id])
    }

    pub fn get_edges_into(&self, ids: &[String]) -> Result<Vec<Edge>> {
        self.edges_at("dst_id", ids)
    }

    pub fn get_edges_between(&self, ids: &[String]) -> Result<Vec<Edge>> {
        let is_known: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let mut edges = self.edges_at("src_id", ids)?;
        edges.retain(|edge| is_known.contains(edge.dst_id.as_str()));
        Ok(edges)
    }

    fn edges_at(&self, end: &str, ids: &[String]) -> Result<Vec<Edge>> {
        let mut edges = Vec::new();
        for chunk in ids.chunks(MAX_IDS_PER_QUERY) {
            edges.extend(self.query_edges(&format!("{end} IN ({})", placeholders(chunk.len())), params_from_iter(chunk))?);
        }
        Ok(edges)
    }

    /// Source and target of the links of some kinds that start at one of `ids`. Reads the ids only, for walks over
    /// large parts of the graph.
    pub fn links_from(&self, ids: &[String], kinds: &[EdgeKind]) -> Result<Vec<(String, String)>> {
        self.links_at("src_id", ids, kinds)
    }

    /// The same for the links that end there.
    pub fn links_into(&self, ids: &[String], kinds: &[EdgeKind]) -> Result<Vec<(String, String)>> {
        self.links_at("dst_id", ids, kinds)
    }

    fn links_at(&self, end: &str, ids: &[String], kinds: &[EdgeKind]) -> Result<Vec<(String, String)>> {
        let kinds: Vec<&str> = kinds.iter().map(EdgeKind::as_str).collect();
        let mut links = Vec::new();
        for chunk in ids.chunks(MAX_IDS_PER_QUERY) {
            let sql = format!(
                "SELECT src_id, dst_id FROM edges WHERE {end} IN ({}) AND kind IN ('{}') ORDER BY src_id, dst_id",
                placeholders(chunk.len()),
                kinds.join("', '")
            );
            links.extend(self.query(&sql, params_from_iter(chunk), |r| Ok((r.get(0)?, r.get(1)?)))?);
        }
        Ok(links)
    }

    /// All of them, or those of one node.
    pub fn list_external_links(&self, node_id: Option<&str>) -> Result<Vec<ExternalLink>> {
        let select = format!("SELECT {EXTERNAL_LINK_COLUMNS} FROM external_links");
        match node_id {
            Some(id) => self.query(&format!("{select} WHERE node_id = ?1 ORDER BY updated_at DESC, id"), [id], row_to_external_link),
            None => self.query(&format!("{select} ORDER BY provider, external_id, id"), [], row_to_external_link),
        }
    }

    pub fn list_communities(&self) -> Result<Vec<Community>> {
        let sql = "SELECT id, parent_id, level, name, summary, cohesion, node_count FROM communities \
                   ORDER BY level, node_count DESC, id";
        self.query(sql, [], |r| {
            Ok(Community {
                id: r.get(0)?,
                parent_id: r.get(1)?,
                level: r.get(2)?,
                name: r.get(3)?,
                summary: r.get(4)?,
                cohesion: r.get(5)?,
                node_count: r.get(6)?,
            })
        })
    }
}

fn placeholders(count: usize) -> String {
    vec!["?"; count].join(",")
}

pub(super) fn row_to_node(r: &Row<'_>) -> rusqlite::Result<Node> {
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

fn row_to_edge(r: &Row<'_>) -> rusqlite::Result<Edge> {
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

fn row_to_external_link(r: &Row<'_>) -> rusqlite::Result<ExternalLink> {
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

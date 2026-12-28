//! Finds nodes by a name, by words or by a part of a name or path.

use super::{read::{row_to_node, NODE_COLUMNS}, GraphStore};
use crate::models::{LocateHit, Node, NodeKind};
use anyhow::Result;
use rusqlite::params;
use std::collections::HashSet;

/// What a node has to be to match a [`Search`], whose fields are `?1` to `?4`
const IS_NAMED: &str = "(n.id = ?1 OR lower(n.name) = lower(?1) OR lower(n.qualified_name) = lower(?1))";
const HAS_KIND: &str = "(?2 IS NULL OR n.kind = ?2)";
const HAS_SUBSTRING: &str = r"(?3 IS NOT NULL AND (lower(n.name) LIKE ?3 ESCAPE '\'
     OR lower(n.qualified_name) LIKE ?3 ESCAPE '\' OR lower(n.file_path) LIKE ?3 ESCAPE '\'))";

/// What [`GraphStore::locate`] looks for.
struct Search<'a> {
    text: &'a str,
    kind: Option<&'a str>,
    fts: String,
    /// For what the tokenizer of the full-text index splits differently
    pattern: Option<String>,
}

impl<'a> Search<'a> {
    /// `None` for an empty query.
    fn new(query: &'a str, kind: Option<&'a NodeKind>) -> Option<Self> {
        let text = query.trim();
        let pattern = text.chars().any(char::is_alphanumeric).then(|| {
            let escaped = text.to_lowercase().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            format!("%{escaped}%")
        });
        let search = Self { text, kind: kind.map(NodeKind::as_str), fts: build_safe_fts_query(text), pattern };
        (!text.is_empty()).then_some(search)
    }
}

/// SQLite counts with signed numbers.
fn sql_limit(limit: usize) -> i64 {
    i64::try_from(limit).unwrap_or(i64::MAX)
}

fn build_safe_fts_query(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '.')
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect();
    tokens.join(" OR ")
}

impl GraphStore {
    /// Full-text search with exact names first. Punctuation in the query is safe.
    pub fn locate(&self, query: &str, kind: Option<&NodeKind>, limit: usize) -> Result<Vec<LocateHit>> {
        let Some(search) = Search::new(query, kind) else {
            return Ok(Vec::new());
        };
        let limit = limit.max(1);
        let mut hits: Vec<LocateHit> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for node in self.nodes_matching(IS_NAMED, &search, limit)? {
            let is_name = node.id == search.text || node.name.eq_ignore_ascii_case(search.text);
            seen.insert(node.id.clone());
            hits.push(LocateHit { node, score: if is_name { 100.0 } else { 90.0 } });
        }

        // What was found already can be among the first that a query returns
        if !search.fts.is_empty() {
            let sql = format!(
                r#"
                SELECT {NODE_COLUMNS}, bm25(nodes_fts, 10.0, 5.0, 3.0, 2.0, 2.0, 1.5) AS rank
                FROM nodes_fts
                JOIN nodes n ON n.rowid = nodes_fts.rowid
                WHERE nodes_fts MATCH ?1 AND (?2 IS NULL OR n.kind = ?2)
                ORDER BY rank ASC
                LIMIT ?3
                "#
            );
            let bound = params![search.fts, search.kind, sql_limit(limit.saturating_add(hits.len()))];
            for (node, rank) in self.query(&sql, bound, |r| Ok((row_to_node(r)?, r.get::<_, f64>("rank")?)))? {
                if seen.insert(node.id.clone()) {
                    // `bm25()` is negative, and lower is better
                    hits.push(LocateHit { node, score: (50.0 - rank).max(1.0) });
                }
            }
        }

        if hits.len() < limit {
            for node in self.nodes_matching(HAS_SUBSTRING, &search, limit.saturating_add(hits.len()))? {
                if seen.insert(node.id.clone()) {
                    hits.push(LocateHit { node, score: 10.0 });
                }
            }
        }

        hits.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.node.id.cmp(&b.node.id)));
        hits.truncate(limit);
        Ok(hits)
    }

    /// How many nodes [`Self::locate`] finds without a limit.
    pub fn count_matches(&self, query: &str, kind: Option<&NodeKind>) -> Result<usize> {
        let Some(search) = Search::new(query, kind) else {
            return Ok(0);
        };
        let sql = format!(
            r#"
            SELECT count(*) FROM nodes n
            WHERE {HAS_KIND}
              AND ({IS_NAMED} OR {HAS_SUBSTRING}
                   OR (?4 != '' AND n.rowid IN (SELECT rowid FROM nodes_fts WHERE nodes_fts MATCH ?4)))
            "#
        );
        let bound = params![search.text, search.kind, search.pattern, search.fts];
        Ok(self.conn.query_row(&sql, bound, |r| r.get::<_, i64>(0))? as usize)
    }

    /// Every node with this name or qualified name, in any case.
    pub fn nodes_named(&self, name: &str) -> Result<Vec<Node>> {
        Search::new(name, None).map_or(Ok(Vec::new()), |search| self.nodes_matching(IS_NAMED, &search, usize::MAX))
    }

    fn nodes_matching(&self, condition: &str, search: &Search, limit: usize) -> Result<Vec<Node>> {
        let sql = format!("SELECT {NODE_COLUMNS} FROM nodes n WHERE {condition} AND {HAS_KIND} ORDER BY n.id LIMIT ?5");
        let bound = params![search.text, search.kind, search.pattern, search.fts, sql_limit(limit)];
        self.query(&sql, bound, row_to_node)
    }
}

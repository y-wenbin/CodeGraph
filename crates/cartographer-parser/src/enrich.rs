//! What the passes share that add tickets, UI and designs to an index.

use crate::extract::file_node_id;
use anyhow::Result;
use cartographer_store::{FileRecord, GraphStore, Node};
use std::collections::HashMap;

/// The files that changed since these passes last ran.
pub(crate) fn changed_files<'a>(store: &GraphStore, files: &'a [FileRecord]) -> Result<Vec<&'a FileRecord>> {
    let enriched = store.list_file_enriched_hashes()?;
    Ok(files.iter().filter(|f| enriched.get(&f.path) != Some(&f.content_hash)).collect())
}

pub(crate) fn by_file<'a>(symbols: impl Iterator<Item = &'a Node>) -> HashMap<&'a str, Vec<&'a Node>> {
    let mut by_file: HashMap<&str, Vec<&Node>> = HashMap::new();
    for symbol in symbols {
        by_file.entry(&symbol.file_path).or_default().push(symbol);
    }
    by_file
}

/// The shortest of the symbols of a file that `fits`, which is the innermost where it means a line.
pub(crate) fn innermost<'a>(symbols: &[&'a Node], fits: impl Fn(&Node) -> bool) -> Option<&'a Node> {
    symbols.iter().copied().filter(|n| fits(n)).min_by_key(|n| (n.end_line - n.start_line).max(0))
}

/// The id of the innermost symbol around a line, or else of the file.
pub(crate) fn owner_of_line(symbols: &[&Node], file_path: &str, line: i64) -> String {
    let around = innermost(symbols, |n| n.start_line <= line && n.end_line >= line);
    around.map_or_else(|| file_node_id(file_path), |n| n.id.clone())
}

/// The text `key` in the details of a node.
pub(crate) fn metric(node: &Node, key: &str) -> Option<String> {
    let details: serde_json::Value = serde_json::from_str(&node.metrics_json).ok()?;
    Some(details.get(key)?.as_str()?.to_string())
}

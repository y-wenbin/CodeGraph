//! Confirms and adds links with the index of a compiler, in the SCIP format.

use anyhow::Result;
use cartographer_parser::{extract::file_node_id, read_source};
use cartographer_store::{Edge, EdgeKind, GraphStore, Node, NodeKind, Provenance};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::process::Command;

/// SCIP symbol role bitmask per Sourcegraph SCIP specification.
const SCIP_ROLE_DEFINITION: u32 = 0x1;
const SCIP_ROLE_IMPORT: u32 = 0x2;

#[derive(Debug, Clone, Deserialize)]
pub struct ScipIndexJson {
    #[serde(default)]
    pub documents: Vec<ScipDocument>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScipDocument {
    pub relative_path: String,
    /// What the indexer read. Few indexers write it.
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub occurrences: Vec<ScipOccurrence>,
    #[serde(default)]
    pub symbols: Vec<ScipSymbolInfo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScipOccurrence {
    /// SCIP range: `[start_line, start_col, end_col]` or `[start_line, start_col, end_line, end_col]` (0-based)
    #[serde(default)]
    pub range: Vec<i64>,
    pub symbol: String,
    #[serde(default)]
    pub symbol_roles: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScipSymbolInfo {
    pub symbol: String,
    #[serde(default)]
    pub relationships: Vec<ScipRelationship>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScipRelationship {
    pub symbol: String,
    #[serde(default)]
    pub is_implementation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScipUpgradeReport {
    pub status: String,
    pub available_indexers: Vec<String>,
    pub documents_processed: usize,
    /// Documents of files that changed since the index was made, or that the graph doesn't have
    #[serde(default)]
    pub documents_skipped: usize,
    pub edges_upgraded: usize,
    pub compiler_verified_edges_added: usize,
}

/// The SCIP and language server indexers on the PATH.
pub fn detect_available_scip_indexers() -> Vec<String> {
    [
        "scip-typescript",
        "scip-python",
        "scip-java",
        "scip-go",
        "scip-clang",
        "scip-dotnet",
        "rust-analyzer",
        "gopls",
    ]
    .into_iter()
    .filter(|program| is_installed(program))
    .map(str::to_string)
    .collect()
}

pub(crate) fn is_installed(program: &str) -> bool {
    let finder = if cfg!(windows) { "where" } else { "which" };
    Command::new(finder).arg(program).output().is_ok_and(|found| found.status.success())
}

impl ScipUpgradeReport {
    fn skipped(reason: &str) -> Self {
        Self {
            status: reason.into(),
            available_indexers: detect_available_scip_indexers(),
            documents_processed: 0,
            documents_skipped: 0,
            edges_upgraded: 0,
            compiler_verified_edges_added: 0,
        }
    }
}

/// The files as they were when an index was first applied, because most indexes don't say what they read.
#[derive(Serialize, Deserialize)]
struct FilesAtImport {
    index_hash: String,
    files: BTreeMap<String, String>,
}

/// A place where a symbol is used.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Reference<'a> {
    src: String,
    dst: &'a str,
    line: i64,
    kind: EdgeUse,
    symbol: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EdgeUse {
    Call,
    Import,
    Other,
}

/// Marks the links that a SCIP index in JSON has too as verified, and adds those that only it has.
/// Files that changed since the index was made are left out, because its line numbers are wrong for them.
pub fn upgrade_with_scip_json(
    repo_root: &Path,
    store: &mut GraphStore,
    scip_json_path: Option<&Path>,
) -> Result<ScipUpgradeReport> {
    let Some(path) = scip_json_path else {
        return Ok(ScipUpgradeReport::skipped("skipped_no_scip_index"));
    };
    if !path.exists() {
        return Ok(ScipUpgradeReport::skipped("skipped_missing_file"));
    }

    let raw = std::fs::read_to_string(path)?;
    let index: ScipIndexJson = serde_json::from_str(&raw)?;
    let sources = unchanged_sources(repo_root, store, path, &raw, &index)?;
    let documents: Vec<(&ScipDocument, &str, Vec<&str>)> = index
        .documents
        .iter()
        .filter_map(|doc| {
            let (rel, text) = sources.get_key_value(&slashed(&doc.relative_path))?;
            Some((doc, rel.as_str(), text.lines().collect()))
        })
        .collect();

    let nodes = store.list_nodes()?;
    let mut symbols_by_file: HashMap<&str, Vec<&Node>> = HashMap::new();
    for n in nodes.iter().filter(|n| n.kind != NodeKind::File) {
        symbols_by_file.entry(&n.file_path).or_default().push(n);
    }
    let symbols_in = |rel: &str| symbols_by_file.get(rel).map_or(&[][..], Vec::as_slice);

    // SCIP symbol -> our node, matched where it is defined
    let mut scip_sym_to_node: HashMap<&str, &str> = HashMap::new();
    for (doc, rel, _) in &documents {
        for occ in doc.occurrences.iter().filter(|occ| occ.symbol_roles & SCIP_ROLE_DEFINITION != 0) {
            // A field or a parameter has no node, and must not stand for the class or function around it
            let Some(name) = written_name(&occ.symbol) else { continue };
            let named = symbols_in(rel).iter().filter(|n| n.name == name);
            if let Some(node) = innermost(named, line_of(occ)) {
                scip_sym_to_node.insert(&occ.symbol, &node.id);
            }
        }
    }

    let mut references = BTreeSet::new();
    let mut verified_edges: Vec<Edge> = Vec::new();
    for (doc, rel, lines) in &documents {
        // Every other relationship, such as to the type of a symbol, is a use
        for sym_info in &doc.symbols {
            let Some(src_id) = scip_sym_to_node.get(sym_info.symbol.as_str()) else {
                continue;
            };
            for r in &sym_info.relationships {
                let Some(dst_id) = scip_sym_to_node.get(r.symbol.as_str()) else {
                    continue;
                };
                if src_id != dst_id {
                    let kind = if r.is_implementation { EdgeKind::Implements } else { EdgeKind::Uses };
                    verified_edges.push(verified_edge(src_id, dst_id, kind, 0, &r.symbol));
                }
            }
        }

        for occ in doc.occurrences.iter().filter(|occ| occ.symbol_roles & SCIP_ROLE_DEFINITION == 0) {
            let Some(&dst) = scip_sym_to_node.get(occ.symbol.as_str()) else {
                continue;
            };
            let line = line_of(occ);
            let text = lines.get(line as usize - 1).copied().unwrap_or_default();
            // An index that was out of date when it was first applied names the wrong lines
            let Some(is_call) = written_name(&occ.symbol).and_then(|name| uses_name(text, name)) else {
                continue;
            };
            let src = innermost(symbols_in(rel).iter(), line)
                .map_or_else(|| file_node_id(rel), |n| n.id.clone());
            if src != dst {
                let kind = match occ.symbol_roles & SCIP_ROLE_IMPORT {
                    0 if is_call => EdgeUse::Call,
                    0 => EdgeUse::Other,
                    _ => EdgeUse::Import,
                };
                references.insert(Reference { src, dst, line, kind, symbol: &occ.symbol });
            }
        }
    }

    let (edges_upgraded, added) = confirm(store, &verified_edges, &references)?;
    Ok(ScipUpgradeReport {
        status: "upgraded".into(),
        available_indexers: detect_available_scip_indexers(),
        documents_processed: documents.len(),
        documents_skipped: index.documents.len() - documents.len(),
        edges_upgraded,
        compiler_verified_edges_added: added,
    })
}

/// The files of the index that are as the indexer read them, with their texts.
fn unchanged_sources(
    repo_root: &Path,
    store: &GraphStore,
    index_path: &Path,
    raw_index: &str,
    index: &ScipIndexJson,
) -> Result<HashMap<String, String>> {
    let hash = |text: &str| blake3::hash(text.as_bytes()).to_hex().to_string();
    let indexed: HashMap<String, String> =
        store.list_files()?.into_iter().map(|f| (f.path, f.content_hash)).collect();

    let key = format!("scip_files:{}", index_path.display());
    let known: Option<FilesAtImport> = store.get_meta(&key)?.and_then(|json| serde_json::from_str(&json).ok());
    let index_hash = hash(raw_index);
    let at_import = match known {
        Some(known) if known.index_hash == index_hash => known,
        _ => {
            let paths = index.documents.iter().map(|doc| slashed(&doc.relative_path));
            let files = paths.filter_map(|path| indexed.get_key_value(&path)).map(|(p, h)| (p.clone(), h.clone()));
            let new = FilesAtImport { index_hash, files: files.collect() };
            store.set_meta(&key, &serde_json::to_string(&new)?)?;
            new
        }
    };

    let mut unchanged = HashMap::new();
    for doc in &index.documents {
        let path = slashed(&doc.relative_path);
        let read_by_indexer =
            if doc.text.is_empty() { at_import.files.get(&path).cloned() } else { Some(hash(&doc.text)) };
        // The graph and the disk have to agree too: an edit can come between them
        if read_by_indexer.is_some() && read_by_indexer.as_ref() == indexed.get(&path) {
            if let Some(text) = read_source(&repo_root.join(&path)).filter(|text| Some(hash(text)) == read_by_indexer) {
                unchanged.insert(path, text);
            }
        }
    }
    Ok(unchanged)
}

/// Marks what the AST already found as verified, and adds what it didn't. Returns the number of both.
fn confirm(store: &mut GraphStore, edges: &[Edge], references: &BTreeSet<Reference>) -> Result<(usize, usize)> {
    let tx = store.conn_mut().transaction()?;
    let (mut upgraded, mut added) = (0, 0);
    {
        // Any use of a class confirms that it is extended, but only a call confirms a call
        let mut upgrade = tx.prepare(
            r#"
            UPDATE edges
            SET provenance = 'COMPILER_VERIFIED', confidence = 1.0
            WHERE src_id = ?1 AND dst_id = ?2
              AND kind != 'CONTAINS' AND (kind != 'CALLS' OR ?3 OR line = ?4)
              AND provenance IN ('AST_EXTRACTED', 'INFERRED', 'AMBIGUOUS')
            "#,
        )?;
        let mut is_linked = tx.prepare("SELECT 1 FROM edges WHERE src_id = ?1 AND dst_id = ?2 AND kind != 'CONTAINS'")?;
        let mut add = tx.prepare(
            r#"
            INSERT OR IGNORE INTO edges(src_id, dst_id, kind, provenance, confidence, line, metadata_json)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            "#,
        )?;
        let mut insert = |e: &Edge| {
            add.execute(params![
                e.src_id, e.dst_id, e.kind.as_str(), e.provenance.as_str(), e.confidence, e.line, e.metadata_json
            ])
        };
        for e in edges {
            upgraded += upgrade.execute(params![e.src_id, e.dst_id, true, e.line])?;
            added += insert(e)?;
        }
        for r in references {
            let is_call = r.kind == EdgeUse::Call;
            upgraded += upgrade.execute(params![r.src, r.dst, is_call, r.line])?;
            if is_call || !is_linked.exists([r.src.as_str(), r.dst])? {
                let kind = match r.kind {
                    EdgeUse::Call => EdgeKind::Calls,
                    EdgeUse::Import => EdgeKind::Imports,
                    EdgeUse::Other => EdgeKind::Uses,
                };
                added += insert(&verified_edge(&r.src, r.dst, kind, r.line, r.symbol))?;
            }
        }
    }
    tx.commit()?;
    Ok((upgraded, added))
}

fn verified_edge(src: &str, dst: &str, kind: EdgeKind, line: i64, symbol: &str) -> Edge {
    let mut edge = Edge::new(src, dst, kind, Provenance::CompilerVerified, 1.0, line);
    edge.metadata_json = serde_json::json!({ "scip_symbol": symbol }).to_string();
    edge
}

fn slashed(path: &str) -> String {
    path.replace('\\', "/")
}

/// Counted from 1, as in the graph
fn line_of(occ: &ScipOccurrence) -> i64 {
    occ.range.first().map_or(1, |line| line.max(&0) + 1)
}

fn innermost<'a>(nodes: impl Iterator<Item = &'a &'a Node>, line: i64) -> Option<&'a Node> {
    nodes
        .filter(|n| (n.start_line..=n.end_line).contains(&line))
        .min_by_key(|n| n.end_line - n.start_line)
        .copied()
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '$')
}

/// How a symbol is written in the source, such as `charge` for `src/`models.ts`/StripeGateway#charge().`.
/// `None` for the local ones, which only have a number.
fn written_name(symbol: &str) -> Option<&str> {
    if symbol.starts_with("local ") {
        return None;
    }
    // `charge(+1).` is the second method of that name
    let symbol = if symbol.ends_with(").") { &symbol[..symbol.rfind('(')?] } else { symbol };
    symbol.rsplit(|c| !is_name_char(c)).find(|part| !part.is_empty())
}

/// Whether `line` calls `name`, or `None` when it doesn't mention it.
fn uses_name(line: &str, name: &str) -> Option<bool> {
    let after = line
        .match_indices(name)
        .filter(|(at, _)| !line[..*at].ends_with(is_name_char))
        .map(|(at, _)| &line[at + name.len()..])
        .filter(|rest| !rest.starts_with(is_name_char));
    after.map(|rest| rest.starts_with('(')).max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_symbol_is_looked_up_by_the_name_in_the_source() {
        for (symbol, name) in [
            ("run", Some("run")),
            ("scip-typescript npm demo 1.0 src/`models.ts`/StripeGateway#", Some("StripeGateway")),
            ("scip-typescript npm demo 1.0 src/`models.ts`/StripeGateway#charge().", Some("charge")),
            ("scip-java maven . . a/B#put(+1).", Some("put")),
            ("local 3", None),
        ] {
            assert_eq!(written_name(symbol), name, "{symbol}");
        }
        assert_eq!(uses_name("  return this.gateway.charge(total);", "charge"), Some(true));
        assert_eq!(uses_name("const handler = charge;", "charge"), Some(false));
        assert_eq!(uses_name("recharge(total); charged();", "charge"), None);
    }
}

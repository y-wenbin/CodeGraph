use anyhow::Result;
use codegraph_store::{Edge, EdgeKind, GraphStore, Node, Provenance};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

/// SCIP symbol role bitmask per Sourcegraph SCIP specification.
const SCIP_ROLE_DEFINITION: u32 = 0x1;

#[derive(Debug, Clone, Deserialize)]
pub struct ScipIndexJson {
    #[serde(default)]
    pub documents: Vec<ScipDocument>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScipDocument {
    pub relative_path: String,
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
    #[serde(default)]
    pub is_reference: bool,
    #[serde(default)]
    pub is_type_definition: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScipUpgradeReport {
    pub status: String,
    pub available_indexers: Vec<String>,
    pub documents_processed: usize,
    pub edges_upgraded: usize,
    pub compiler_verified_edges_added: usize,
}

/// Detects locally installed SCIP / LSP indexers on PATH without failing if absent.
pub fn detect_available_scip_indexers() -> Vec<String> {
    let candidates = [
        "scip-typescript",
        "scip-python",
        "scip-java",
        "scip-go",
        "scip-clang",
        "scip-dotnet",
        "rust-analyzer",
        "gopls",
    ];
    let mut found = Vec::new();
    let probe = if cfg!(windows) { "where" } else { "which" };
    for bin in candidates {
        if Command::new(probe)
            .arg(bin)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            found.push(bin.to_string());
        }
    }
    found
}

/// Upgrades AST edges to `Provenance::CompilerVerified` and adds compiler-verified
/// cross-file references / interface implementations from a SCIP JSON index.
/// Gracefully returns `skipped_no_scip_index` when no SCIP file is present.
pub fn upgrade_with_scip_json(
    store: &mut GraphStore,
    scip_json_path: Option<&Path>,
) -> Result<ScipUpgradeReport> {
    let available = detect_available_scip_indexers();
    let Some(path) = scip_json_path else {
        return Ok(ScipUpgradeReport {
            status: "skipped_no_scip_index".into(),
            available_indexers: available,
            documents_processed: 0,
            edges_upgraded: 0,
            compiler_verified_edges_added: 0,
        });
    };
    if !path.exists() {
        return Ok(ScipUpgradeReport {
            status: "skipped_missing_file".into(),
            available_indexers: available,
            documents_processed: 0,
            edges_upgraded: 0,
            compiler_verified_edges_added: 0,
        });
    }

    let raw = std::fs::read_to_string(path)?;
    let index: ScipIndexJson = serde_json::from_str(&raw)?;
    let nodes = store.list_nodes()?;

    let mut symbols_by_file: HashMap<String, Vec<&Node>> = HashMap::new();
    for n in &nodes {
        symbols_by_file.entry(n.file_path.clone()).or_default().push(n);
    }

    // Pass 1: Map every SCIP symbol string to our canonical SQLite node_id via its Definition occurrence
    let mut scip_sym_to_node: HashMap<String, String> = HashMap::new();
    for doc in &index.documents {
        let rel = doc.relative_path.replace('\\', "/");
        let file_nodes = symbols_by_file.get(&rel).map(|v| v.as_slice()).unwrap_or(&[]);
        for occ in &doc.occurrences {
            if (occ.symbol_roles & SCIP_ROLE_DEFINITION) != 0 {
                let line_1based = occ.range.first().copied().unwrap_or(0) + 1;
                if let Some(nid) = match_node_at_line(file_nodes, line_1based) {
                    scip_sym_to_node.insert(occ.symbol.clone(), nid);
                }
            }
        }
    }

    let mut verified_edges: Vec<Edge> = Vec::new();
    let mut upgraded_pairs: Vec<(String, String)> = Vec::new();

    // Pass 2: Emit COMPILER_VERIFIED reference & relationship edges
    for doc in &index.documents {
        let rel = doc.relative_path.replace('\\', "/");
        let file_nodes = symbols_by_file.get(&rel).map(|v| v.as_slice()).unwrap_or(&[]);

        // Symbol-level compiler relationships (`is_implementation` -> IMPLEMENTS, `is_type_definition` -> USES)
        for sym_info in &doc.symbols {
            let Some(src_id) = scip_sym_to_node.get(&sym_info.symbol) else {
                continue;
            };
            for r in &sym_info.relationships {
                let Some(dst_id) = scip_sym_to_node.get(&r.symbol) else {
                    continue;
                };
                if src_id == dst_id {
                    continue;
                }
                let kind = if r.is_implementation {
                    EdgeKind::Implements
                } else {
                    EdgeKind::Uses
                };
                upgraded_pairs.push((src_id.clone(), dst_id.clone()));
                let mut e = Edge::new(
                    src_id.clone(),
                    dst_id.clone(),
                    kind,
                    Provenance::CompilerVerified,
                    1.0,
                    0,
                );
                e.metadata_json = serde_json::json!({ "scip_symbol": r.symbol }).to_string();
                verified_edges.push(e);
            }
        }

        // Occurrence-level references -> exact enclosing caller -> target definition
        for occ in &doc.occurrences {
            if (occ.symbol_roles & SCIP_ROLE_DEFINITION) != 0 {
                continue;
            }
            let Some(dst_id) = scip_sym_to_node.get(&occ.symbol) else {
                continue;
            };
            let line_1based = occ.range.first().copied().unwrap_or(0) + 1;
            let src_id = find_enclosing_node(file_nodes, &rel, line_1based);
            if src_id == *dst_id {
                continue;
            }
            upgraded_pairs.push((src_id.clone(), dst_id.clone()));
            let mut e = Edge::new(
                src_id,
                dst_id.clone(),
                EdgeKind::Calls,
                Provenance::CompilerVerified,
                1.0,
                line_1based,
            );
            e.metadata_json = serde_json::json!({ "scip_symbol": occ.symbol }).to_string();
            verified_edges.push(e);
        }
    }

    // Upgrade existing AST/INFERRED edges matching verified (src, dst) pairs to COMPILER_VERIFIED
    let mut edges_upgraded = 0usize;
    for (src, dst) in &upgraded_pairs {
        let changed = store.conn().execute(
            r#"
            UPDATE edges
            SET provenance = 'COMPILER_VERIFIED', confidence = 1.0
            WHERE src_id = ?1 AND dst_id = ?2
              AND provenance IN ('AST_EXTRACTED', 'INFERRED', 'AMBIGUOUS')
            "#,
            [src.as_str(), dst.as_str()],
        )?;
        edges_upgraded += changed;
    }

    let added = verified_edges.len();
    store.upsert_edges(&verified_edges)?;

    Ok(ScipUpgradeReport {
        status: "upgraded".into(),
        available_indexers: available,
        documents_processed: index.documents.len(),
        edges_upgraded,
        compiler_verified_edges_added: added,
    })
}

fn match_node_at_line(file_nodes: &[&Node], line_1based: i64) -> Option<String> {
    // Exact start_line match preferred; otherwise tightest enclosing non-file symbol
    if let Some(exact) = file_nodes
        .iter()
        .find(|n| n.start_line == line_1based && n.kind != codegraph_store::NodeKind::File)
    {
        return Some(exact.id.clone());
    }
    file_nodes
        .iter()
        .filter(|n| {
            n.kind != codegraph_store::NodeKind::File
                && n.start_line <= line_1based
                && n.end_line >= line_1based
        })
        .min_by_key(|n| (n.end_line - n.start_line).max(0))
        .map(|n| n.id.clone())
}

fn find_enclosing_node(file_nodes: &[&Node], rel_path: &str, line_1based: i64) -> String {
    file_nodes
        .iter()
        .filter(|n| {
            n.kind != codegraph_store::NodeKind::File
                && n.start_line <= line_1based
                && n.end_line >= line_1based
        })
        .min_by_key(|n| (n.end_line - n.start_line).max(0))
        .map(|n| n.id.clone())
        .unwrap_or_else(|| format!("file::{rel_path}"))
}

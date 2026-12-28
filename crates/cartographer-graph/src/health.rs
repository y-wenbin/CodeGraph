//! What about the structure of a repository deserves attention, now or since a snapshot.

use crate::answer::{Caps, LeftOut};
use crate::cluster::{detect_utility_hubs, names_with_files};
use crate::cycles::{detect_file_cycles, file_cycles};
use anyhow::Result;
use cartographer_store::{EdgeKind, GraphStore, Node, NodeKind, SnapshotDiff};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphDiffHealth {
    pub diff: SnapshotDiff,
    pub circular_dependencies: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChurnHotspot {
    pub file_path: String,
    pub lang: String,
    pub loc: i64,
    pub git_churn: i64,
    pub symbol_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchitectureHealth {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_out: Option<LeftOut>,
    pub circular_dependencies: Vec<Vec<String>>,
    pub utility_hubs: Vec<String>,
    pub untested_symbols: Vec<Node>,
    pub churn_hotspots: Vec<ChurnHotspot>,
}

pub fn graph_diff_with_health(store: &GraphStore, base_snapshot: &str) -> Result<GraphDiffHealth> {
    Ok(GraphDiffHealth {
        diff: store.diff_snapshot_against_current(base_snapshot)?,
        circular_dependencies: detect_file_cycles(store)?,
    })
}

const MAX_UNTESTED: usize = 50;
const MAX_HOTSPOTS: usize = 25;

/// Import cycles, utility hubs, symbols that no test links to, and the files that change most.
pub fn architecture_health(store: &GraphStore) -> Result<ArchitectureHealth> {
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let files = store.list_files()?;

    let hub_ids = detect_utility_hubs(&nodes, &edges);

    let tested_targets: HashSet<&str> = edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Tests)
        .map(|e| e.dst_id.as_str())
        .collect();

    let mut untested_symbols: Vec<Node> = nodes
        .iter()
        .filter(|n| {
            matches!(
                n.kind,
                NodeKind::Function | NodeKind::Method | NodeKind::Class | NodeKind::Struct
            ) && !tested_targets.contains(n.id.as_str())
                && !hub_ids.contains(&n.id)
        })
        .cloned()
        .collect();
    let mut caps = Caps::default();
    caps.cap("untested_symbols", &mut untested_symbols, MAX_UNTESTED);

    let mut symbols_by_file: HashMap<&str, usize> = HashMap::new();
    for n in &nodes {
        *symbols_by_file.entry(&n.file_path).or_default() += 1;
    }
    let mut churn_hotspots: Vec<ChurnHotspot> = files
        .into_iter()
        .map(|f| ChurnHotspot {
            symbol_count: symbols_by_file.get(f.path.as_str()).copied().unwrap_or(0),
            file_path: f.path,
            lang: f.lang,
            loc: f.loc,
            git_churn: f.git_churn,
        })
        .collect();
    churn_hotspots.sort_by(|a, b| b.git_churn.cmp(&a.git_churn).then_with(|| b.loc.cmp(&a.loc)));
    caps.cap("churn_hotspots", &mut churn_hotspots, MAX_HOTSPOTS);

    Ok(ArchitectureHealth {
        left_out: caps.left_out("`/api/graph` has every symbol, test link and file."),
        circular_dependencies: file_cycles(&edges),
        utility_hubs: names_with_files(nodes.iter().filter(|n| hub_ids.contains(&n.id))),
        untested_symbols,
        churn_hotspots,
    })
}

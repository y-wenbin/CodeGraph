//! Imports designs, and finds those that the code no longer follows.

use crate::cluster::metrics_of;
use anyhow::Result;
use cartographer_store::names::{project_file, SYNCED_DESIGNS};
use cartographer_store::{
    unix_now, Edge, EdgeKind, ExternalLink, FileRecord, GraphStore, Node, NodeKind, Provenance,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
pub struct DesignSnapshotFile {
    #[serde(default)]
    pub prototypes: Vec<DesignSnapshotEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DesignSnapshotEntry {
    pub id: String,
    pub provider: String, // figma | framer | claude_artifact | penpot | custom
    pub name: String,
    #[serde(default)]
    pub kind: String, // prototype | design_component
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub last_modified_ts: i64,
    #[serde(default)]
    pub linked_symbols: Vec<String>,
    #[serde(default)]
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignSyncReport {
    pub prototypes_synced: usize,
    pub links_added: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaleImplementation {
    pub prototype_id: String,
    pub prototype_name: String,
    pub provider: String,
    pub prototype_updated_ts: i64,
    pub code_node_id: String,
    pub code_file: String,
    pub code_last_modified_ts: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignDriftReport {
    pub status: String,
    /// Links from code to a design where both sides have a date to compare
    pub compared_links: usize,
    pub stale_implementations: Vec<StaleImplementation>,
    pub unlinked_ui_surfaces: Vec<String>,
    pub unimplemented_prototypes: Vec<String>,
}

/// Adds the designs of `.cartographer/design.json`, which any tool can write, to the graph.
pub fn sync_design_from_file(repo_root: &Path, store: &mut GraphStore, path: &Path) -> Result<DesignSyncReport> {
    if !path.is_file() {
        return Ok(DesignSyncReport {
            prototypes_synced: 0,
            links_added: 0,
        });
    }
    let raw = std::fs::read_to_string(path)?;
    let snap: DesignSnapshotFile = serde_json::from_str(&raw)?;
    let now = unix_now();
    let location = project_file(repo_root, SYNCED_DESIGNS);

    let all_nodes = store.list_nodes()?;
    let mut by_name: HashMap<String, String> = HashMap::new();
    for n in &all_nodes {
        by_name.entry(n.name.clone()).or_insert_with(|| n.id.clone());
    }

    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let mut ext_links = Vec::new();

    for entry in &snap.prototypes {
        let is_comp = entry.kind.eq_ignore_ascii_case("design_component");
        let nk = if is_comp {
            NodeKind::DesignComponent
        } else {
            NodeKind::Prototype
        };
        let nid = if is_comp {
            format!("design_comp::{}::{}", entry.provider, entry.id)
        } else {
            format!("proto::{}::{}", entry.provider, entry.id)
        };
        let mut n = Node::new(
            nid.clone(),
            nk,
            entry.name.clone(),
            format!("design::{}::{}", entry.provider, entry.id),
            &location,
            0,
            0,
        );
        n.signature = entry.url.clone();
        n.metrics_json = serde_json::json!({
            "provider": entry.provider,
            "external_id": entry.id,
            "url": entry.url,
            "last_modified_ts": entry.last_modified_ts,
            "extra": entry.metadata
        })
        .to_string();
        nodes.push(n);

        ext_links.push(ExternalLink {
            id: format!("ext::design::{}::{}", entry.provider, entry.id),
            node_id: nid.clone(),
            provider: entry.provider.clone(),
            external_id: entry.id.clone(),
            title: entry.name.clone(),
            status: "synced".into(),
            priority: String::new(),
            epic: String::new(),
            url: entry.url.clone(),
            metadata_json: serde_json::json!({
                "last_modified_ts": entry.last_modified_ts
            })
            .to_string(),
            updated_at: now,
        });

        for sym in &entry.linked_symbols {
            if let Some(src_id) = by_name.get(sym).cloned().or_else(|| {
                all_nodes
                    .iter()
                    .find(|n| n.id == *sym || n.file_path == *sym)
                    .map(|n| n.id.clone())
            }) {
                edges.push(Edge::new(
                    src_id,
                    nid.clone(),
                    EdgeKind::DesignedIn,
                    Provenance::DesignSync,
                    1.0,
                    0,
                ));
            }
        }
    }

    let prototypes_synced = nodes.len();
    let links_added = edges.len();
    store.upsert_nodes(&nodes)?;
    store.upsert_external_links(&ext_links)?;
    if !edges.is_empty() {
        store.upsert_edges(&edges)?;
    }

    Ok(DesignSyncReport {
        prototypes_synced,
        links_added,
    })
}

/// The designs that changed after the code that implements them, and what lacks a design or an implementation.
pub fn compute_design_drift(store: &GraphStore) -> Result<DesignDriftReport> {
    Ok(drift_of(&store.list_nodes()?, &store.list_edges()?, &store.list_files()?))
}

pub(crate) fn drift_of(nodes: &[Node], edges: &[Edge], files: &[FileRecord]) -> DesignDriftReport {
    let designs = || nodes.iter().filter(|n| matches!(n.kind, NodeKind::Prototype | NodeKind::DesignComponent));
    let screens = || nodes.iter().filter(|n| n.kind == NodeKind::UiSurface);
    if designs().chain(screens()).next().is_none() {
        return DesignDriftReport {
            status: "layer_not_present".into(),
            compared_links: 0,
            stale_implementations: Vec::new(),
            unlinked_ui_surfaces: Vec::new(),
            unimplemented_prototypes: Vec::new(),
        };
    }

    let node_by_id: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    // A file that git does not know has only its time on the disk
    let changed_at: HashMap<&str, i64> = files
        .iter()
        .map(|f| (f.path.as_str(), if f.last_modified_ts > 0 { f.last_modified_ts } else { f.mtime_ns / 1_000_000_000 }))
        .collect();

    let mut implemented: HashSet<&str> = HashSet::new();
    let mut linked_files: HashSet<&str> = HashSet::new();
    let mut compared_links = 0;
    let mut stale_implementations = Vec::new();
    for e in edges.iter().filter(|e| e.kind == EdgeKind::DesignedIn) {
        implemented.insert(&e.dst_id);
        let Some(code) = node_by_id.get(e.src_id.as_str()) else { continue };
        linked_files.insert(&code.file_path);
        let Some(design) = node_by_id.get(e.dst_id.as_str()) else { continue };
        let metrics = metrics_of(design);
        let design_ts = metrics.get("last_modified_ts").and_then(Value::as_i64).unwrap_or(0);
        let code_ts = changed_at.get(code.file_path.as_str()).copied().unwrap_or(0);
        if design_ts <= 0 || code_ts <= 0 {
            continue;
        }
        compared_links += 1;
        if design_ts > code_ts {
            stale_implementations.push(StaleImplementation {
                prototype_id: design.id.clone(),
                prototype_name: design.name.clone(),
                provider: metrics.get("provider").and_then(Value::as_str).unwrap_or("design").to_string(),
                prototype_updated_ts: design_ts,
                code_node_id: code.id.clone(),
                code_file: code.file_path.clone(),
                code_last_modified_ts: code_ts,
            });
        }
    }

    DesignDriftReport {
        status: "ok".into(),
        compared_links,
        stale_implementations,
        unlinked_ui_surfaces: screens()
            .filter(|n| !linked_files.contains(n.file_path.as_str()))
            .map(|n| format!("{} ({})", n.name, n.file_path))
            .collect(),
        unimplemented_prototypes: designs()
            .filter(|n| !implemented.contains(n.id.as_str()))
            .map(|n| format!("{} [{}]", n.name, n.id))
            .collect(),
    }
}

use anyhow::Result;
use codegraph_parser::design_extract::SYNCED_DESIGNS_PATH;
use codegraph_store::{
    unix_now, Edge, EdgeKind, ExternalLink, GraphStore, Node, NodeKind, Provenance,
};
use serde::{Deserialize, Serialize};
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
    pub metadata: serde_json::Value,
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
    pub stale_implementations: Vec<StaleImplementation>,
    pub unlinked_ui_surfaces: Vec<String>,
    pub unimplemented_prototypes: Vec<String>,
}

/// Syncs a normalized, tool-agnostic `.codegraph/design.json` snapshot into SQLite.
pub fn sync_design_from_file(store: &mut GraphStore, path: &Path) -> Result<DesignSyncReport> {
    if !path.is_file() {
        return Ok(DesignSyncReport {
            prototypes_synced: 0,
            links_added: 0,
        });
    }
    let raw = std::fs::read_to_string(path)?;
    let snap: DesignSnapshotFile = serde_json::from_str(&raw)?;
    let now = unix_now();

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
            SYNCED_DESIGNS_PATH,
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

/// Computes design-to-code drift dynamically from available prototypes, UI surfaces, and git timestamps.
pub fn compute_design_drift(store: &GraphStore) -> Result<DesignDriftReport> {
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let files = store.list_files()?;

    let proto_nodes: Vec<&Node> = nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Prototype | NodeKind::DesignComponent))
        .collect();
    let ui_surfaces: Vec<&Node> = nodes
        .iter()
        .filter(|n| n.kind == NodeKind::UiSurface)
        .collect();

    if proto_nodes.is_empty() && ui_surfaces.is_empty() {
        return Ok(DesignDriftReport {
            status: "layer_not_present".into(),
            stale_implementations: Vec::new(),
            unlinked_ui_surfaces: Vec::new(),
            unimplemented_prototypes: Vec::new(),
        });
    }

    let node_by_id: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let file_ts: HashMap<&str, i64> = files
        .iter()
        .map(|f| {
            let ts = if f.last_modified_ts > 0 {
                f.last_modified_ts
            } else {
                f.mtime_ns / 1_000_000_000
            };
            (f.path.as_str(), ts)
        })
        .collect();

    let mut linked_protos: HashSet<&str> = HashSet::new();
    let mut linked_code_files: HashSet<&str> = HashSet::new();
    let mut stale = Vec::new();

    for e in &edges {
        if e.kind != EdgeKind::DesignedIn {
            continue;
        }
        linked_protos.insert(e.dst_id.as_str());
        if let Some(src_node) = node_by_id.get(e.src_id.as_str()) {
            linked_code_files.insert(src_node.file_path.as_str());
            if let Some(proto_node) = node_by_id.get(e.dst_id.as_str()) {
                if let Ok(m) = serde_json::from_str::<serde_json::Value>(&proto_node.metrics_json) {
                    let proto_ts = m
                        .get("last_modified_ts")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);
                    let provider = m
                        .get("provider")
                        .and_then(|v| v.as_str())
                        .unwrap_or("design")
                        .to_string();
                    let code_ts = file_ts.get(src_node.file_path.as_str()).copied().unwrap_or(0);
                    if proto_ts > 0 && code_ts > 0 && proto_ts > code_ts {
                        stale.push(StaleImplementation {
                            prototype_id: proto_node.id.clone(),
                            prototype_name: proto_node.name.clone(),
                            provider,
                            prototype_updated_ts: proto_ts,
                            code_node_id: src_node.id.clone(),
                            code_file: src_node.file_path.clone(),
                            code_last_modified_ts: code_ts,
                        });
                    }
                }
            }
        }
    }

    let unlinked_ui_surfaces: Vec<String> = ui_surfaces
        .iter()
        .filter(|s| !linked_code_files.contains(s.file_path.as_str()))
        .map(|s| format!("{} ({})", s.name, s.file_path))
        .collect();

    let unimplemented_prototypes: Vec<String> = proto_nodes
        .iter()
        .filter(|p| !linked_protos.contains(p.id.as_str()))
        .map(|p| format!("{} [{}]", p.name, p.id))
        .collect();

    Ok(DesignDriftReport {
        status: "ok".into(),
        stale_implementations: stale,
        unlinked_ui_surfaces,
        unimplemented_prototypes,
    })
}

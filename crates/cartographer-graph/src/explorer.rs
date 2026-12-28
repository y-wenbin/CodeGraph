//! The parts of the graph that the Explorer draws: all of it, one module, or the surroundings of a symbol.

use crate::answer::{Caps, LeftOut};
use crate::cluster::detect_utility_hubs;
use crate::knowledge::notes_about;
use crate::targets::{code_first, resolve_target};
use anyhow::{anyhow, Result};
use cartographer_store::{Annotation, Community, Edge, GraphStore, Node};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// One symbol in the whole-repository chart: only what the canvas needs to place and label it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartNode {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub file: String,
    pub line: i64,
    pub end: i64,
    pub module: Option<String>,
    pub hub: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartFile {
    pub path: String,
    pub lang: String,
    pub loc: i64,
    pub churn: i64,
}

/// The complete graph in one compact payload. Each edge is
/// `(source index, target index, kind, provenance)` into `nodes`, which keeps large
/// repositories several times smaller than repeating full node ids per edge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullGraph {
    pub communities: Vec<Community>,
    pub nodes: Vec<ChartNode>,
    pub edges: Vec<(usize, usize, String, String)>,
    pub files: Vec<ChartFile>,
}

pub fn full_graph(store: &GraphStore) -> Result<FullGraph> {
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let hubs = detect_utility_hubs(&nodes, &edges);
    let index: HashMap<&str, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let position = |id: &str| index.get(id).copied();
    let edges = edges
        .iter()
        .filter_map(|e| {
            let (kind, provenance) = (e.kind.as_str().to_string(), e.provenance.as_str().to_string());
            Some((position(&e.src_id)?, position(&e.dst_id)?, kind, provenance))
        })
        .collect();
    let chart_nodes = nodes
        .iter()
        .map(|n| ChartNode {
            id: n.id.clone(),
            kind: n.kind.as_str().to_string(),
            name: n.name.clone(),
            file: n.file_path.clone(),
            line: n.start_line,
            end: n.end_line,
            module: n.community_id.clone(),
            hub: hubs.contains(&n.id),
        })
        .collect();
    let files = store
        .list_files()?
        .into_iter()
        .map(|f| ChartFile {
            path: f.path,
            lang: f.lang,
            loc: f.loc,
            churn: f.git_churn,
        })
        .collect();
    Ok(FullGraph {
        communities: store.list_communities()?,
        nodes: chart_nodes,
        edges,
        files,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleDetail {
    pub community: Community,
    pub child_modules: Vec<Community>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// Every node and link inside of a domain or a module.
pub fn module_detail(store: &GraphStore, community_id: &str) -> Result<ModuleDetail> {
    let comms = store.list_communities()?;
    let comm = comms
        .iter()
        .find(|c| c.id == community_id || c.name == community_id)
        .cloned()
        .ok_or_else(|| anyhow!("community not found: `{community_id}`"))?;

    let child_modules: Vec<Community> =
        comms.iter().filter(|c| comm.level == 0 && c.parent_id.as_ref() == Some(&comm.id)).cloned().collect();
    let shown: HashSet<&str> = child_modules.iter().chain([&comm]).map(|c| c.id.as_str()).collect();
    let mut nodes = store.list_nodes()?;
    nodes.retain(|n| n.community_id.as_deref().is_some_and(|id| shown.contains(id)));
    let members: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    let mut edges = store.list_edges()?;
    edges.retain(|e| members.contains(e.src_id.as_str()) && members.contains(e.dst_id.as_str()));

    Ok(ModuleDetail {
        community: comm,
        child_modules,
        nodes,
        edges,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EgoGraph {
    pub center: Node,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_out: Option<LeftOut>,
    pub annotations: Vec<Annotation>,
}

/// The most nodes of an ego graph after what the center uses, and after what uses it
const MAX_EGO_OUT: usize = 45;
const MAX_EGO_NODES: usize = 80;
/// How far around a symbol its neighbourhood reaches at most.
pub const MAX_EGO_DEPTH: i64 = 2;

/// What is within one or two links of a symbol, as much as a drawing can show.
pub fn ego_graph(store: &GraphStore, target_query: &str, depth: i64) -> Result<EgoGraph> {
    let center = resolve_target(store, target_query, code_first)?.node;
    let depth_clamped = depth.clamp(1, MAX_EGO_DEPTH);

    let mut seen: HashSet<String> = HashSet::from([center.id.clone()]);
    let mut id_vec = vec![center.id.clone()];
    let mut caps = Caps::default();
    let (after, before) = (
        store.traverse_forward(&center.id, depth_clamped)?,
        store.traverse_reverse(&center.id, depth_clamped)?,
    );
    for (links, max) in [(after, MAX_EGO_OUT), (before, MAX_EGO_NODES)] {
        let mut ids: Vec<String> = links.into_iter().map(|t| t.node_id).filter(|id| seen.insert(id.clone())).collect();
        caps.cap("nodes", &mut ids, max - id_vec.len());
        id_vec.append(&mut ids);
    }

    let mut nodes: Vec<Node> = store.get_nodes_by_ids(&id_vec)?.into_values().collect();
    nodes.sort_by(|a, b| a.file_path.cmp(&b.file_path).then_with(|| a.start_line.cmp(&b.start_line)).then_with(|| a.id.cmp(&b.id)));
    let edges = store.get_edges_between(&id_vec)?;

    Ok(EgoGraph {
        annotations: notes_about(store, &center)?,
        center,
        nodes,
        edges,
        left_out: caps.left_out("`/api/impact` lists everything that uses the symbol, and `/api/trace` what it uses."),
    })
}

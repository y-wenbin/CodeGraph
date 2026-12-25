use crate::cluster::detect_utility_hubs;
use crate::product_queries::{collect_product_context_for_node, NodeProductContext, ProductRef};
use anyhow::{anyhow, Result};
use codegraph_store::{
    Annotation, Community, Edge, EdgeKind, GraphStore, Node, NodeKind, Provenance, SnapshotDiff,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextIntent {
    Edit,
    Debug,
    Refactor,
}

impl ContextIntent {
    pub fn parse(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "debug" => Self::Debug,
            "refactor" => Self::Refactor,
            _ => Self::Edit,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchMapResult {
    pub level: String,
    pub total_files: usize,
    pub total_nodes: usize,
    pub total_edges: usize,
    pub domains: Vec<ArchDomainEntry>,
    pub inter_domain_edges: Vec<InterDomainEdge>,
    pub utility_hubs: Vec<String>,
    pub circular_dependencies: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchDomainEntry {
    pub id: String,
    pub name: String,
    pub level: i64,
    pub node_count: i64,
    pub cohesion: f64,
    pub summary: String,
    pub entry_points: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterDomainEdge {
    pub from: String,
    pub to: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextItem {
    pub relation: String,
    pub node_id: String,
    pub name: String,
    pub kind: String,
    pub location: String,
    pub signature: String,
    pub summary: String,
    pub provenance: String,
    pub confidence: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextPack {
    pub target: Node,
    pub intent: ContextIntent,
    pub token_budget: usize,
    pub estimated_tokens: usize,
    pub truncated_items: usize,
    pub annotations: Vec<Annotation>,
    pub contracts: Vec<ContextItem>,
    pub tests: Vec<ContextItem>,
    pub callers: Vec<ContextItem>,
    pub callees: Vec<ContextItem>,
    pub framework_links: Vec<ContextItem>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub agent_knowledge: Vec<ContextItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_context: Option<NodeProductContext>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactReport {
    pub targets: Vec<String>,
    pub max_depth: i64,
    pub affected_symbols: Vec<ImpactEntry>,
    pub affected_files: Vec<String>,
    pub tests_to_run: Vec<ImpactEntry>,
    pub git_co_change_warnings: Vec<CoChangeWarning>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub affected_ui_elements: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub affected_prototypes: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub affected_features: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub related_tickets: Vec<ProductRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactEntry {
    pub node_id: String,
    pub name: String,
    pub kind: String,
    pub location: String,
    pub depth: i64,
    pub via_kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoChangeWarning {
    pub source_file: String,
    pub coupled_file: String,
    pub confidence: f64,
    pub metadata_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowStep {
    pub depth: usize,
    pub from_id: String,
    pub to_id: String,
    pub to_name: String,
    pub to_kind: String,
    pub to_location: String,
    pub edge_kind: String,
    pub provenance: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceFlowResult {
    pub entry_id: String,
    pub entry_name: String,
    pub entry_location: String,
    pub steps: Vec<FlowStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphDiffHealth {
    pub diff: SnapshotDiff,
    pub circular_dependencies: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleDetail {
    pub community: Community,
    pub child_modules: Vec<Community>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EgoGraph {
    pub center: Node,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub annotations: Vec<Annotation>,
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
    pub circular_dependencies: Vec<Vec<String>>,
    pub utility_hubs: Vec<String>,
    pub untested_symbols: Vec<Node>,
    pub churn_hotspots: Vec<ChurnHotspot>,
}

/// Compact architectural overview (~300-600 tokens) designed for agent orientation.
pub fn arch_map(
    store: &GraphStore,
    level: &str,
    scope: Option<&str>,
) -> Result<ArchMapResult> {
    let stats = store.stats()?;
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let communities = store.list_communities()?;

    let target_level: i64 = if level.eq_ignore_ascii_case("modules") { 1 } else { 0 };
    let node_by_id: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let comm_by_id: HashMap<&str, &Community> = communities.iter().map(|c| (c.id.as_str(), c)).collect();

    // Map each node to its target-level community ID
    let mut node_bucket: HashMap<&str, String> = HashMap::new();
    for n in &nodes {
        if let Some(cid) = &n.community_id {
            if target_level == 1 {
                node_bucket.insert(n.id.as_str(), cid.clone());
            } else if let Some(c) = comm_by_id.get(cid.as_str()) {
                let dom = c.parent_id.clone().unwrap_or_else(|| cid.clone());
                node_bucket.insert(n.id.as_str(), dom);
            }
        }
    }

    // Find top entry points (routes, functions/classes with low in-degree & positive out-degree) per bucket
    let mut in_deg: HashMap<&str, usize> = HashMap::new();
    let mut out_deg: HashMap<&str, usize> = HashMap::new();
    for e in &edges {
        if e.kind != EdgeKind::Contains {
            *in_deg.entry(e.dst_id.as_str()).or_insert(0) += 1;
            *out_deg.entry(e.src_id.as_str()).or_insert(0) += 1;
        }
    }

    let mut entry_points_by_bucket: HashMap<String, Vec<String>> = HashMap::new();
    for n in &nodes {
        if !matches!(
            n.kind,
            NodeKind::Route | NodeKind::Class | NodeKind::Function | NodeKind::Interface | NodeKind::Trait
        ) {
            continue;
        }
        let Some(bucket) = node_bucket.get(n.id.as_str()) else { continue };
        let ind = in_deg.get(n.id.as_str()).copied().unwrap_or(0);
        let outd = out_deg.get(n.id.as_str()).copied().unwrap_or(0);
        if n.kind == NodeKind::Route || (outd > 0 && ind <= 2) {
            let list = entry_points_by_bucket.entry(bucket.clone()).or_default();
            if list.len() < 4 {
                list.push(format!("{} ({}:{})", n.name, n.file_path, n.start_line));
            }
        }
    }

    let mut domain_entries: Vec<ArchDomainEntry> = communities
        .iter()
        .filter(|c| c.level == target_level)
        .filter(|c| {
            scope
                .map(|s| c.name.contains(s) || c.id.contains(s))
                .unwrap_or(true)
        })
        .map(|c| ArchDomainEntry {
            id: c.id.clone(),
            name: c.name.clone(),
            level: c.level,
            node_count: c.node_count,
            cohesion: c.cohesion,
            summary: c.summary.clone(),
            entry_points: entry_points_by_bucket.remove(&c.id).unwrap_or_default(),
        })
        .collect();
    domain_entries.truncate(20);

    // Inter-domain edge aggregation
    let mut inter_counts: BTreeMap<(String, String), usize> = BTreeMap::new();
    for e in &edges {
        if e.kind == EdgeKind::Contains {
            continue;
        }
        if let (Some(ba), Some(bb)) = (
            node_bucket.get(e.src_id.as_str()),
            node_bucket.get(e.dst_id.as_str()),
        ) {
            if ba != bb {
                *inter_counts.entry((ba.clone(), bb.clone())).or_insert(0) += 1;
            }
        }
    }
    let mut inter_domain_edges: Vec<InterDomainEdge> = inter_counts
        .into_iter()
        .map(|((from, to), count)| InterDomainEdge { from, to, count })
        .collect();
    inter_domain_edges.sort_by_key(|a| std::cmp::Reverse(a.count));
    inter_domain_edges.truncate(25);

    let hubs = detect_utility_hubs(&nodes, &edges);
    let mut utility_hubs: Vec<String> = hubs
        .into_iter()
        .filter_map(|id| node_by_id.get(id.as_str()).map(|n| format!("{} ({})", n.name, n.file_path)))
        .collect();
    utility_hubs.sort();
    utility_hubs.truncate(10);

    let circular_dependencies = detect_file_cycles(store)?;

    Ok(ArchMapResult {
        level: if target_level == 1 { "modules" } else { "domains" }.into(),
        total_files: stats.files,
        total_nodes: stats.nodes,
        total_edges: stats.edges,
        domains: domain_entries,
        inter_domain_edges,
        utility_hubs,
        circular_dependencies,
    })
}

/// Resolves a target string (exact ID or search query) to a canonical Node.
pub fn resolve_target_node(store: &GraphStore, target: &str) -> Result<Node> {
    if let Some(exact) = store.get_node(target)? {
        return Ok(exact);
    }
    let hits = store.locate(target, None, 1)?;
    hits.into_iter()
        .next()
        .map(|h| h.node)
        .ok_or_else(|| anyhow!("target symbol not found: `{target}`"))
}

/// Resolves an annotation target (canonical node ID, community ID, or short symbol name)
/// into the canonical ID stored in SQLite so `context_pack` always finds it.
pub fn resolve_annotation_target(store: &GraphStore, raw_target: &str) -> String {
    let trimmed = raw_target.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(Some(node)) = store.get_node(trimmed) {
        return node.id;
    }
    if let Ok(comms) = store.list_communities() {
        if let Some(c) = comms
            .iter()
            .find(|c| c.id == trimmed || c.name.eq_ignore_ascii_case(trimmed))
        {
            return c.id.clone();
        }
    }
    if let Ok(node) = resolve_target_node(store, trimmed) {
        return node.id;
    }
    trimmed.to_string()
}

/// Reads persisted hub classification (`is_hub` / `is_utility_hub`) from `node.metrics_json`.
pub fn node_is_hub(node: &Node) -> bool {
    serde_json::from_str::<serde_json::Value>(&node.metrics_json)
        .ok()
        .map(|v| {
            v.get("is_hub").and_then(|b| b.as_bool()).unwrap_or(false)
                || v.get("is_utility_hub")
                    .and_then(|b| b.as_bool())
                    .unwrap_or(false)
        })
        .unwrap_or(false)
}

/// Deterministic, token-budgeted subgraph packer for coding agents.
/// Uses indexed neighbor queries + batched node fetch (zero full-DB scans).
pub fn context_pack(
    store: &GraphStore,
    target_query: &str,
    intent: ContextIntent,
    token_budget: usize,
) -> Result<ContextPack> {
    let budget = token_budget.max(150);
    let target = resolve_target_node(store, target_query)?;

    // Collect annotations on target (canonical ID, file, community, or legacy short name)
    let mut seen_ann = HashSet::new();
    let mut annotations = Vec::new();
    let mut add_anns = |key: &str| -> Result<()> {
        for a in store.list_annotations(Some(key))? {
            if seen_ann.insert(a.id.clone()) {
                annotations.push(a);
            }
        }
        Ok(())
    };
    add_anns(&target.id)?;
    let file_node = format!("file::{}", target.file_path);
    add_anns(&file_node)?;
    if let Some(cid) = &target.community_id {
        add_anns(cid)?;
    }
    if target.name != target.id {
        add_anns(&target.name)?;
    }

    let out_edges = store.neighbors_out(&target.id)?;
    let in_edges = store.neighbors_in(&target.id)?;

    let mut neighbor_ids: HashSet<String> = HashSet::new();
    for e in &out_edges {
        neighbor_ids.insert(e.dst_id.clone());
    }
    for e in &in_edges {
        neighbor_ids.insert(e.src_id.clone());
    }
    let neighbor_id_vec: Vec<String> = neighbor_ids.into_iter().collect();
    let node_map: HashMap<String, Node> = store
        .get_nodes_by_ids(&neighbor_id_vec)?
        .into_iter()
        .map(|n| (n.id.clone(), n))
        .collect();

    let mut contracts_cand = Vec::new();
    let mut tests_cand = Vec::new();
    let mut callers_cand = Vec::new();
    let mut callees_cand = Vec::new();
    let mut framework_cand = Vec::new();
    let mut knowledge_cand = Vec::new();

    for e in &out_edges {
        let Some(dst) = node_map.get(&e.dst_id) else { continue };
        let item = make_context_item(e.kind.as_str(), dst, e);
        match e.kind {
            EdgeKind::Extends | EdgeKind::Implements => contracts_cand.push(item),
            EdgeKind::ExposesRoute | EdgeKind::CallsRoute | EdgeKind::ReadsTable | EdgeKind::WritesTable | EdgeKind::PublishesEvent | EdgeKind::SubscribesEvent => {
                framework_cand.push(item);
            }
            EdgeKind::RationaleFor | EdgeKind::Related | EdgeKind::SpecifiedBy => {
                knowledge_cand.push(item);
            }
            EdgeKind::Calls | EdgeKind::Uses | EdgeKind::Imports => {
                // Deprioritize noisy utility hubs using persisted `is_hub`
                let priority = if node_is_hub(dst) { 0.2 } else { e.confidence };
                callees_cand.push((priority, item));
            }
            _ => {}
        }
    }

    for e in &in_edges {
        let Some(src) = node_map.get(&e.src_id) else { continue };
        let item = make_context_item(e.kind.as_str(), src, e);
        match e.kind {
            EdgeKind::Tests => tests_cand.push(item),
            EdgeKind::Extends | EdgeKind::Implements => contracts_cand.push(item),
            EdgeKind::ExposesRoute | EdgeKind::CallsRoute | EdgeKind::ReadsTable | EdgeKind::WritesTable | EdgeKind::PublishesEvent | EdgeKind::SubscribesEvent => {
                framework_cand.push(item);
            }
            EdgeKind::RationaleFor | EdgeKind::Related | EdgeKind::SpecifiedBy => {
                knowledge_cand.push(item);
            }
            EdgeKind::Calls | EdgeKind::Uses | EdgeKind::Imports => {
                let priority = if src.kind == NodeKind::Test { 1.5 } else { e.confidence };
                callers_cand.push((priority, item));
            }
            _ => {}
        }
    }

    callers_cand.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    callees_cand.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    let callers_sorted: Vec<ContextItem> = callers_cand.into_iter().map(|(_, i)| i).collect();
    let callees_sorted: Vec<ContextItem> = callees_cand.into_iter().map(|(_, i)| i).collect();

    // Base token cost of target + annotations
    let mut used_tokens = estimate_tokens(&target.signature)
        + estimate_tokens(&target.docstring)
        + estimate_tokens(&target.summary)
        + estimate_tokens(&target.qualified_name)
        + 40;
    for a in &annotations {
        used_tokens += estimate_tokens(&a.body) + 12;
    }

    let mut contracts = Vec::new();
    let mut tests = Vec::new();
    let mut callers = Vec::new();
    let mut callees = Vec::new();
    let mut framework_links = Vec::new();
    let mut agent_knowledge = Vec::new();
    let mut truncated_items = 0usize;

    // Intent-driven priority order
    enum Bucket {
        Contracts,
        Knowledge,
        Tests,
        Callers,
        Callees,
        Framework,
    }
    let order = match intent {
        ContextIntent::Edit => [Bucket::Contracts, Bucket::Knowledge, Bucket::Tests, Bucket::Callers, Bucket::Callees, Bucket::Framework],
        ContextIntent::Debug => [Bucket::Framework, Bucket::Knowledge, Bucket::Callees, Bucket::Callers, Bucket::Tests, Bucket::Contracts],
        ContextIntent::Refactor => [Bucket::Callers, Bucket::Tests, Bucket::Contracts, Bucket::Knowledge, Bucket::Framework, Bucket::Callees],
    };

    for b in order {
        let (src_vec, dst_vec) = match b {
            Bucket::Contracts => (&contracts_cand, &mut contracts),
            Bucket::Knowledge => (&knowledge_cand, &mut agent_knowledge),
            Bucket::Tests => (&tests_cand, &mut tests),
            Bucket::Callers => (&callers_sorted, &mut callers),
            Bucket::Callees => (&callees_sorted, &mut callees),
            Bucket::Framework => (&framework_cand, &mut framework_links),
        };
        for item in src_vec {
            let cost = estimate_item_tokens(item);
            if used_tokens + cost <= budget {
                used_tokens += cost;
                dst_vec.push(item.clone());
            } else {
                truncated_items += 1;
            }
        }
    }

    let product_context = collect_product_context_for_node(store, &target.id)?;

    Ok(ContextPack {
        target,
        intent,
        token_budget: budget,
        estimated_tokens: used_tokens,
        truncated_items,
        annotations,
        contracts,
        tests,
        callers,
        callees,
        framework_links,
        agent_knowledge,
        product_context,
    })
}

/// Blast radius analysis: static reverse dependencies + impacted TESTS + git CO_CHANGES_WITH warnings.
pub fn impact_analysis(
    store: &GraphStore,
    target_queries: &[String],
    max_depth: i64,
) -> Result<ImpactReport> {
    let mut resolved_ids = Vec::new();
    let mut target_files = HashSet::new();

    for q in target_queries {
        let node = resolve_target_node(store, q)?;
        target_files.insert(node.file_path.clone());
        resolved_ids.push(node.id);
    }

    let mut affected_map: BTreeMap<String, ImpactEntry> = BTreeMap::new();
    let mut tests_map: BTreeMap<String, ImpactEntry> = BTreeMap::new();
    let mut affected_files: HashSet<String> = target_files.clone();

    let mut all_traversals = Vec::new();
    let mut seen_node_ids = HashSet::new();
    for tid in &resolved_ids {
        let rev = store.traverse_reverse(tid, max_depth, None)?;
        for t in rev {
            seen_node_ids.insert(t.node_id.clone());
            all_traversals.push(t);
        }
    }
    let fetch_ids: Vec<String> = seen_node_ids.into_iter().collect();
    let fetched_nodes: HashMap<String, Node> = store
        .get_nodes_by_ids(&fetch_ids)?
        .into_iter()
        .map(|n| (n.id.clone(), n))
        .collect();

    for t in all_traversals {
        if let Some(node) = fetched_nodes.get(&t.node_id) {
            affected_files.insert(node.file_path.clone());
            let entry = ImpactEntry {
                node_id: node.id.clone(),
                name: node.name.clone(),
                kind: node.kind.as_str().to_string(),
                location: format!("{}:{}", node.file_path, node.start_line),
                depth: t.depth,
                via_kind: t.via_kind.clone(),
            };
            if node.kind == NodeKind::Test || t.via_kind == EdgeKind::Tests.as_str() {
                tests_map.entry(node.id.clone()).or_insert(entry.clone());
            }
            affected_map.entry(node.id.clone()).or_insert(entry);
        }
    }

    // Also inspect git CO_CHANGES_WITH on all impacted files
    let mut git_warnings = Vec::new();
    let mut seen_pairs = HashSet::new();
    for f in &target_files {
        let fid = format!("file::{f}");
        for e in store.neighbors_out(&fid)? {
            if e.kind == EdgeKind::CoChangesWith && e.provenance == Provenance::GitObserved {
                let coupled = e.dst_id.strip_prefix("file::").unwrap_or(&e.dst_id).to_string();
                if seen_pairs.insert((f.clone(), coupled.clone())) {
                    git_warnings.push(CoChangeWarning {
                        source_file: f.clone(),
                        coupled_file: coupled,
                        confidence: e.confidence,
                        metadata_json: e.metadata_json,
                    });
                }
            }
        }
    }
    git_warnings.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut affected_files_vec: Vec<String> = affected_files.into_iter().collect();
    affected_files_vec.sort();

    // Dynamically enrich blast radius with impacted UI elements, prototypes, features, and tickets (omitted if absent)
    let mut affected_ui_elements = Vec::new();
    let mut affected_prototypes = Vec::new();
    let mut affected_features = Vec::new();
    let mut related_tickets = Vec::new();
    let mut seen_prod = HashSet::new();

    for tid in &resolved_ids {
        if let Some(pctx) = collect_product_context_for_node(store, tid)? {
            for u in pctx.ui_elements {
                if seen_prod.insert(u.id.clone()) {
                    affected_ui_elements.push(u);
                }
            }
            for p in pctx.prototypes {
                if seen_prod.insert(p.id.clone()) {
                    affected_prototypes.push(p);
                }
            }
            for f in pctx.features {
                if seen_prod.insert(f.id.clone()) {
                    affected_features.push(f);
                }
            }
            for t in pctx.tickets {
                if seen_prod.insert(t.id.clone()) {
                    related_tickets.push(t);
                }
            }
        }
    }

    Ok(ImpactReport {
        targets: resolved_ids,
        max_depth,
        affected_symbols: affected_map.into_values().collect(),
        affected_files: affected_files_vec,
        tests_to_run: tests_map.into_values().collect(),
        git_co_change_warnings: git_warnings,
        affected_ui_elements,
        affected_prototypes,
        affected_features,
        related_tickets,
    })
}

/// Directed vertical execution trace starting from an entry symbol or HTTP route.
/// Uses indexed `neighbors_out` + batched `get_nodes_by_ids` (zero full-DB scans).
pub fn trace_flow(
    store: &GraphStore,
    entry_query: &str,
    max_depth: usize,
) -> Result<TraceFlowResult> {
    let entry = resolve_target_node(store, entry_query)?;
    let mut node_cache: HashMap<String, Node> = HashMap::from([(entry.id.clone(), entry.clone())]);

    let mut steps = Vec::new();
    let mut visited: HashSet<String> = HashSet::from([entry.id.clone()]);
    let mut frontier: Vec<String> = vec![entry.id.clone()];

    for depth in 0..max_depth {
        if frontier.is_empty() {
            break;
        }
        let mut level_edges: Vec<(String, Edge)> = Vec::new();
        let mut missing_ids: HashSet<String> = HashSet::new();

        for cur in &frontier {
            for e in store.neighbors_out(cur)? {
                if !matches!(
                    e.kind,
                    EdgeKind::Calls
                        | EdgeKind::ExposesRoute
                        | EdgeKind::CallsRoute
                        | EdgeKind::ReadsTable
                        | EdgeKind::WritesTable
                        | EdgeKind::PublishesEvent
                        | EdgeKind::SubscribesEvent
                ) {
                    continue;
                }
                if !node_cache.contains_key(&e.dst_id) {
                    missing_ids.insert(e.dst_id.clone());
                }
                level_edges.push((cur.clone(), e));
            }
        }

        if !missing_ids.is_empty() {
            let fetch_vec: Vec<String> = missing_ids.into_iter().collect();
            for n in store.get_nodes_by_ids(&fetch_vec)? {
                node_cache.insert(n.id.clone(), n);
            }
        }

        let mut next_frontier = Vec::new();
        for (cur, e) in level_edges {
            if let Some(dst) = node_cache.get(&e.dst_id) {
                if node_is_hub(dst) {
                    continue;
                }
                steps.push(FlowStep {
                    depth: depth + 1,
                    from_id: cur,
                    to_id: dst.id.clone(),
                    to_name: dst.name.clone(),
                    to_kind: dst.kind.as_str().to_string(),
                    to_location: format!("{}:{}", dst.file_path, dst.start_line),
                    edge_kind: e.kind.as_str().to_string(),
                    provenance: e.provenance.as_str().to_string(),
                });
                if visited.insert(dst.id.clone()) {
                    next_frontier.push(dst.id.clone());
                }
            }
        }
        frontier = next_frontier;
    }

    Ok(TraceFlowResult {
        entry_id: entry.id,
        entry_name: entry.name,
        entry_location: format!("{}:{}", entry.file_path, entry.start_line),
        steps,
    })
}

/// Iterative Tarjan's Strongly Connected Components algorithm on the file-level IMPORTS graph
/// to detect circular dependencies without stack overflow on deep import chains.
pub fn detect_file_cycles(store: &GraphStore) -> Result<Vec<Vec<String>>> {
    let edges = store.list_edges_by_kind(&EdgeKind::Imports)?;
    let mut verts_set: HashSet<String> = HashSet::new();
    let mut raw_edges: Vec<(String, String)> = Vec::new();

    for e in edges {
        if e.src_id != e.dst_id {
            verts_set.insert(e.src_id.clone());
            verts_set.insert(e.dst_id.clone());
            raw_edges.push((e.src_id, e.dst_id));
        }
    }

    let mut sorted_verts: Vec<String> = verts_set.into_iter().collect();
    sorted_verts.sort();
    let n = sorted_verts.len();
    if n == 0 {
        return Ok(Vec::new());
    }

    let id_to_idx: HashMap<&str, usize> = sorted_verts
        .iter()
        .enumerate()
        .map(|(i, s)| (s.as_str(), i))
        .collect();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (src, dst) in &raw_edges {
        if let (Some(&u), Some(&v)) = (id_to_idx.get(src.as_str()), id_to_idx.get(dst.as_str())) {
            adj[u].push(v);
        }
    }
    for nbrs in &mut adj {
        nbrs.sort_unstable();
        nbrs.dedup();
    }

    let mut next_index = 0usize;
    let mut index: Vec<Option<usize>> = vec![None; n];
    let mut lowlink: Vec<usize> = vec![0; n];
    let mut on_stack: Vec<bool> = vec![false; n];
    let mut tarjan_stack: Vec<usize> = Vec::new();
    let mut call_stack: Vec<(usize, usize)> = Vec::new();
    let mut sccs: Vec<Vec<String>> = Vec::new();

    for start in 0..n {
        if index[start].is_some() {
            continue;
        }
        index[start] = Some(next_index);
        lowlink[start] = next_index;
        next_index += 1;
        tarjan_stack.push(start);
        on_stack[start] = true;
        call_stack.push((start, 0));

        while let Some((v, pos)) = call_stack.last_mut() {
            let v_idx = *v;
            if *pos < adj[v_idx].len() {
                let w = adj[v_idx][*pos];
                *pos += 1;
                if index[w].is_none() {
                    index[w] = Some(next_index);
                    lowlink[w] = next_index;
                    next_index += 1;
                    tarjan_stack.push(w);
                    on_stack[w] = true;
                    call_stack.push((w, 0));
                } else if on_stack[w] {
                    if let Some(iw) = index[w] {
                        lowlink[v_idx] = lowlink[v_idx].min(iw);
                    }
                }
            } else {
                call_stack.pop();
                if let Some(&(parent, _)) = call_stack.last() {
                    lowlink[parent] = lowlink[parent].min(lowlink[v_idx]);
                }
                if Some(lowlink[v_idx]) == index[v_idx] {
                    let mut comp = Vec::new();
                    while let Some(w) = tarjan_stack.pop() {
                        on_stack[w] = false;
                        comp.push(sorted_verts[w].clone());
                        if w == v_idx {
                            break;
                        }
                    }
                    if comp.len() >= 2 {
                        comp.sort();
                        sccs.push(comp);
                    }
                }
            }
        }
    }

    sccs.sort();
    Ok(sccs)
}

pub fn graph_diff_with_health(store: &GraphStore, base_snapshot: &str) -> Result<GraphDiffHealth> {
    let diff = store.diff_snapshot_against_current(base_snapshot)?;
    let circular_dependencies = detect_file_cycles(store)?;
    Ok(GraphDiffHealth {
        diff,
        circular_dependencies,
    })
}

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
    let index: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let edges = edges
        .iter()
        .filter_map(|e| {
            let src = *index.get(e.src_id.as_str())?;
            let dst = *index.get(e.dst_id.as_str())?;
            Some((
                src,
                dst,
                e.kind.as_str().to_string(),
                e.provenance.as_str().to_string(),
            ))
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

/// Zoom Level 2: returns all nodes & edges inside a Domain (level 0) or Module (level 1).
pub fn module_detail(store: &GraphStore, community_id: &str) -> Result<ModuleDetail> {
    let comms = store.list_communities()?;
    let comm = comms
        .iter()
        .find(|c| c.id == community_id || c.name == community_id)
        .cloned()
        .ok_or_else(|| anyhow!("community not found: `{community_id}`"))?;

    let mut matching_comm_ids: HashSet<String> = HashSet::from([comm.id.clone()]);
    let mut child_modules = Vec::new();
    if comm.level == 0 {
        for c in &comms {
            if c.parent_id.as_deref() == Some(comm.id.as_str()) {
                matching_comm_ids.insert(c.id.clone());
                child_modules.push(c.clone());
            }
        }
    }

    let all_nodes = store.list_nodes()?;
    let nodes: Vec<Node> = all_nodes
        .into_iter()
        .filter(|n| {
            n.community_id
                .as_ref()
                .map(|cid| matching_comm_ids.contains(cid))
                .unwrap_or(false)
        })
        .collect();

    let member_ids: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    let edges: Vec<Edge> = store
        .list_edges()?
        .into_iter()
        .filter(|e| member_ids.contains(e.src_id.as_str()) && member_ids.contains(e.dst_id.as_str()))
        .collect();

    Ok(ModuleDetail {
        community: comm,
        child_modules,
        nodes,
        edges,
    })
}

/// Zoom Level 3: focused 1-2 hop Ego-Graph around a symbol, capped for clean ELK rendering.
pub fn ego_graph(store: &GraphStore, target_query: &str, depth: i64) -> Result<EgoGraph> {
    let center = resolve_target_node(store, target_query)?;
    let depth_clamped = depth.clamp(1, 2);

    let mut id_set: HashSet<String> = HashSet::from([center.id.clone()]);
    for t in store.traverse_forward(&center.id, depth_clamped, None)? {
        if id_set.len() < 45 {
            id_set.insert(t.node_id);
        }
    }
    for t in store.traverse_reverse(&center.id, depth_clamped, None)? {
        if id_set.len() < 80 {
            id_set.insert(t.node_id);
        }
    }

    let id_vec: Vec<String> = id_set.into_iter().collect();
    let mut nodes = store.get_nodes_by_ids(&id_vec)?;
    nodes.sort_by(|a, b| a.file_path.cmp(&b.file_path).then_with(|| a.start_line.cmp(&b.start_line)).then_with(|| a.id.cmp(&b.id)));
    let edges = store.get_edges_between(&id_vec)?;

    let mut annotations = store.list_annotations(Some(&center.id))?;
    let f_id = format!("file::{}", center.file_path);
    annotations.extend(store.list_annotations(Some(&f_id))?);
    if let Some(cid) = &center.community_id {
        annotations.extend(store.list_annotations(Some(cid))?);
    }

    Ok(EgoGraph {
        center,
        nodes,
        edges,
        annotations,
    })
}

/// Architecture Health lens: circular dependencies, utility hubs, untested non-test symbols, and git churn hotspots.
pub fn architecture_health(store: &GraphStore) -> Result<ArchitectureHealth> {
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let files = store.list_files()?;

    let circular_dependencies = detect_file_cycles(store)?;
    let hub_ids = detect_utility_hubs(&nodes, &edges);
    let mut utility_hubs: Vec<String> = nodes
        .iter()
        .filter(|n| hub_ids.contains(&n.id))
        .map(|n| format!("{} ({})", n.name, n.file_path))
        .collect();
    utility_hubs.sort();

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
    untested_symbols.truncate(50);

    let mut sym_count_by_file: HashMap<&str, usize> = HashMap::new();
    for n in &nodes {
        *sym_count_by_file.entry(n.file_path.as_str()).or_insert(0) += 1;
    }

    let mut churn_hotspots: Vec<ChurnHotspot> = files
        .into_iter()
        .map(|f| {
            let sc = sym_count_by_file.get(f.path.as_str()).copied().unwrap_or(0);
            ChurnHotspot {
                file_path: f.path,
                lang: f.lang,
                loc: f.loc,
                git_churn: f.git_churn,
                symbol_count: sc,
            }
        })
        .collect();
    churn_hotspots.sort_by(|a, b| b.git_churn.cmp(&a.git_churn).then_with(|| b.loc.cmp(&a.loc)));
    churn_hotspots.truncate(25);

    Ok(ArchitectureHealth {
        circular_dependencies,
        utility_hubs,
        untested_symbols,
        churn_hotspots,
    })
}

fn make_context_item(relation: &str, n: &Node, e: &Edge) -> ContextItem {
    ContextItem {
        relation: relation.to_string(),
        node_id: n.id.clone(),
        name: n.name.clone(),
        kind: n.kind.as_str().to_string(),
        location: format!("{}:{}", n.file_path, n.start_line),
        signature: n.signature.clone(),
        summary: n.summary.clone(),
        provenance: e.provenance.as_str().to_string(),
        confidence: e.confidence,
    }
}

fn estimate_tokens(s: &str) -> usize {
    s.len().div_ceil(4)
}

fn estimate_item_tokens(item: &ContextItem) -> usize {
    estimate_tokens(&item.name)
        + estimate_tokens(&item.location)
        + estimate_tokens(&item.signature)
        + estimate_tokens(&item.summary)
        + 16
}

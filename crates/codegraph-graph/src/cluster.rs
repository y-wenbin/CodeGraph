use anyhow::Result;
use codegraph_store::{Community, Edge, EdgeKind, GraphStore, Node, NodeKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterReport {
    pub domains: usize,
    pub modules: usize,
    pub utility_hubs_dampened: Vec<String>,
    pub mean_cohesion: f64,
}

/// Identifies cross-cutting utility hubs (loggers, error types, high-indegree pure leaves)
/// whose incoming edges should be IDF-dampened so they don't collapse unrelated business domains.
pub fn detect_utility_hubs(nodes: &[Node], edges: &[Edge]) -> HashSet<String> {
    let mut in_deg: HashMap<&str, usize> = HashMap::new();
    let mut out_deg: HashMap<&str, usize> = HashMap::new();
    for e in edges {
        if e.kind == EdgeKind::Contains {
            continue;
        }
        *in_deg.entry(e.dst_id.as_str()).or_insert(0) += 1;
        *out_deg.entry(e.src_id.as_str()).or_insert(0) += 1;
    }

    let mut hubs = HashSet::new();
    for n in nodes {
        let low = n.name.to_ascii_lowercase();
        let file_low = n.file_path.to_ascii_lowercase();
        let ind = in_deg.get(n.id.as_str()).copied().unwrap_or(0);
        let outd = out_deg.get(n.id.as_str()).copied().unwrap_or(0);

        let looks_like_util = low.contains("logger")
            || low == "log"
            || low.ends_with("error")
            || low.ends_with("exception")
            || file_low.contains("util")
            || file_low.contains("helper")
            || file_low.contains("logging")
            || file_low.contains("exceptions");

        // High fan-in, low fan-out leaf utility OR explicitly named cross-cutting helper with >=3 callers
        if (ind >= 6 && outd <= 1) || (looks_like_util && ind >= 3 && outd <= 2) {
            hubs.insert(n.id.clone());
        }
    }
    hubs
}

fn edge_base_weight(kind: &EdgeKind) -> f64 {
    match kind {
        EdgeKind::Contains => 3.0,
        EdgeKind::Implements | EdgeKind::Extends => 2.5,
        EdgeKind::Calls => 1.8,
        EdgeKind::Tests => 1.5,
        EdgeKind::CoChangesWith => 1.4,
        EdgeKind::ExposesRoute | EdgeKind::ReadsTable | EdgeKind::WritesTable => 2.0,
        EdgeKind::Imports => 0.8,
        _ => 0.6,
    }
}

/// Runs hub-penalized, edge-weighted hierarchical clustering:
/// - Level 0: Top-level Domains (aligned with top directory/package boundaries & weighted coupling)
/// - Level 1: Refined Modules/Communities via deterministic IDF-weighted label propagation
pub fn build_hierarchical_clusters(store: &mut GraphStore) -> Result<ClusterReport> {
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    if nodes.is_empty() {
        store.replace_communities(&[])?;
        return Ok(ClusterReport {
            domains: 0,
            modules: 0,
            utility_hubs_dampened: Vec::new(),
            mean_cohesion: 0.0,
        });
    }

    let utility_hubs = detect_utility_hubs(&nodes, &edges);

    let mut in_deg: HashMap<&str, usize> = HashMap::new();
    for e in &edges {
        *in_deg.entry(e.dst_id.as_str()).or_insert(0) += 1;
    }

    // Build weighted undirected adjacency with IDF hub dampening
    let mut adj: HashMap<String, Vec<(String, f64)>> = HashMap::new();
    let node_ids: HashSet<String> = nodes.iter().map(|n| n.id.clone()).collect();
    for e in &edges {
        if !node_ids.contains(&e.src_id) || !node_ids.contains(&e.dst_id) || e.src_id == e.dst_id {
            continue;
        }
        let mut w = edge_base_weight(&e.kind) * e.confidence.max(0.2);
        let dst_in = in_deg.get(e.dst_id.as_str()).copied().unwrap_or(1) as f64;
        // IDF dampening: heavily depended-upon utility hubs contribute minimal pull across domains
        if utility_hubs.contains(&e.dst_id) || utility_hubs.contains(&e.src_id) {
            w *= 0.12 / (1.0 + dst_in.ln());
        } else if dst_in > 4.0 {
            w *= 1.0 / (1.0 + (dst_in - 3.0).ln());
        }
        adj.entry(e.src_id.clone()).or_default().push((e.dst_id.clone(), w));
        adj.entry(e.dst_id.clone()).or_default().push((e.src_id.clone(), w));
    }

    // Seed each node's module label by its directory/file stem so structural boundaries are respected
    let mut labels: HashMap<String, String> = HashMap::new();
    let mut domain_by_node: HashMap<String, String> = HashMap::new();
    for n in &nodes {
        let dom = extract_domain_key(&n.file_path);
        let mod_seed = extract_module_seed(&n.file_path);
        domain_by_node.insert(n.id.clone(), dom);
        labels.insert(n.id.clone(), mod_seed);
    }

    // Deterministic weighted label propagation (6 iterations)
    let mut sorted_ids: Vec<String> = nodes.iter().map(|n| n.id.clone()).collect();
    sorted_ids.sort();

    for _ in 0..6 {
        let mut changed = 0usize;
        for nid in &sorted_ids {
            if utility_hubs.contains(nid) {
                // Keep utility hubs anchored in their own utility module instead of absorbing callers
                continue;
            }
            let Some(nbrs) = adj.get(nid) else { continue };
            if nbrs.is_empty() {
                continue;
            }
            let cur_label = labels.get(nid).cloned().unwrap_or_default();
            let mut scores: BTreeMap<String, f64> = BTreeMap::new();
            // Mild self-affinity prevents thrashing on weakly connected files
            *scores.entry(cur_label.clone()).or_insert(0.0) += 0.9;
            for (nb, w) in nbrs {
                if let Some(nb_label) = labels.get(nb) {
                    *scores.entry(nb_label.clone()).or_insert(0.0) += *w;
                }
            }
            if let Some((best_label, _)) = scores.into_iter().max_by(|a, b| {
                a.1.partial_cmp(&b.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.0.cmp(&a.0))
            }) {
                if best_label != cur_label {
                    labels.insert(nid.clone(), best_label);
                    changed += 1;
                }
            }
        }
        if changed == 0 {
            break;
        }
    }

    // Group nodes into Level-1 modules and Level-0 domains
    let mut module_members: BTreeMap<String, Vec<&Node>> = BTreeMap::new();
    for n in &nodes {
        let mkey = labels.get(&n.id).cloned().unwrap_or_else(|| "root".into());
        module_members.entry(mkey).or_default().push(n);
    }

    // Compute internal vs total incident edges for module cohesion.
    // Exclude cross-cutting TESTS edges and dampened utility-hub edges so well-tested
    // modules aren't penalized for test coverage or calling shared low-level helpers.
    let mut edge_by_mod_internal: HashMap<String, usize> = HashMap::new();
    let mut edge_by_mod_total: HashMap<String, usize> = HashMap::new();
    for e in &edges {
        if e.kind == EdgeKind::Tests {
            continue;
        }
        if let (Some(la), Some(lb)) = (labels.get(&e.src_id), labels.get(&e.dst_id)) {
            if la != lb && (utility_hubs.contains(&e.dst_id) || utility_hubs.contains(&e.src_id)) {
                continue;
            }
            *edge_by_mod_total.entry(la.clone()).or_insert(0) += 1;
            if la == lb {
                *edge_by_mod_internal.entry(la.clone()).or_insert(0) += 1;
            } else {
                *edge_by_mod_total.entry(lb.clone()).or_insert(0) += 1;
            }
        }
    }

    let mut domains_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut module_to_domain: HashMap<String, String> = HashMap::new();
    let mut communities: Vec<Community> = Vec::new();
    let mut assignments: Vec<(String, String)> = Vec::with_capacity(nodes.len());
    let mut cohesion_sum = 0.0f64;

    for (mkey, members) in &module_members {
        // Majority domain of this module's members
        let mut dom_votes: BTreeMap<String, usize> = BTreeMap::new();
        for m in members {
            let d = domain_by_node.get(&m.id).cloned().unwrap_or_else(|| "core".into());
            *dom_votes.entry(d).or_insert(0) += 1;
        }
        let domain_key = dom_votes
            .into_iter()
            .max_by_key(|(_, c)| *c)
            .map(|(d, _)| d)
            .unwrap_or_else(|| "core".into());

        let dom_id = format!("dom::{domain_key}");
        let mod_id = format!("mod::{mkey}");
        domains_map.entry(domain_key.clone()).or_default().push(mod_id.clone());
        module_to_domain.insert(mkey.clone(), domain_key);

        let internal = edge_by_mod_internal.get(mkey).copied().unwrap_or(0) as f64;
        let total = edge_by_mod_total.get(mkey).copied().unwrap_or(0) as f64;
        let cohesion = if total > 0.0 {
            ((internal / total) * 100.0).round() / 100.0
        } else {
            1.0
        };
        cohesion_sum += cohesion;

        let key_symbols: Vec<String> = members
            .iter()
            .filter(|n| matches!(n.kind, NodeKind::Class | NodeKind::Interface | NodeKind::Struct | NodeKind::Trait | NodeKind::Function))
            .take(4)
            .map(|n| n.name.clone())
            .collect();

        let summary = if key_symbols.is_empty() {
            format!("Module `{mkey}` ({} symbols)", members.len())
        } else {
            format!(
                "Module `{mkey}` ({} symbols): {}",
                members.len(),
                key_symbols.join(", ")
            )
        };

        communities.push(Community {
            id: mod_id.clone(),
            parent_id: Some(dom_id),
            level: 1,
            name: mkey.clone(),
            summary,
            cohesion,
            node_count: members.len() as i64,
        });

        for m in members {
            assignments.push((m.id.clone(), mod_id.clone()));
        }
    }

    // Create Level-0 Domain records with real domain-level cohesion
    let mut final_domain_by_node: HashMap<&str, &str> = HashMap::with_capacity(nodes.len());
    for n in &nodes {
        if let Some(mkey) = labels.get(&n.id) {
            if let Some(dkey) = module_to_domain.get(mkey) {
                final_domain_by_node.insert(n.id.as_str(), dkey.as_str());
            }
        }
    }

    let mut edge_by_dom_internal: HashMap<&str, usize> = HashMap::new();
    let mut edge_by_dom_total: HashMap<&str, usize> = HashMap::new();
    for e in &edges {
        if e.kind == EdgeKind::Tests {
            continue;
        }
        if let (Some(&da), Some(&db)) = (
            final_domain_by_node.get(e.src_id.as_str()),
            final_domain_by_node.get(e.dst_id.as_str()),
        ) {
            if da != db && (utility_hubs.contains(&e.dst_id) || utility_hubs.contains(&e.src_id)) {
                continue;
            }
            *edge_by_dom_total.entry(da).or_insert(0) += 1;
            if da == db {
                *edge_by_dom_internal.entry(da).or_insert(0) += 1;
            } else {
                *edge_by_dom_total.entry(db).or_insert(0) += 1;
            }
        }
    }

    let mut domain_nodes_count: HashMap<String, i64> = HashMap::new();
    for (mkey, members) in &module_members {
        if let Some(dkey) = module_to_domain.get(mkey) {
            *domain_nodes_count.entry(dkey.clone()).or_insert(0) += members.len() as i64;
        }
    }

    let mut domain_comms: Vec<Community> = Vec::new();
    for (dkey, mod_ids) in &domains_map {
        let ncount = domain_nodes_count.get(dkey).copied().unwrap_or(0);
        let internal = edge_by_dom_internal.get(dkey.as_str()).copied().unwrap_or(0) as f64;
        let total = edge_by_dom_total.get(dkey.as_str()).copied().unwrap_or(0) as f64;
        let cohesion = if total > 0.0 {
            ((internal / total) * 100.0).round() / 100.0
        } else {
            1.0
        };
        domain_comms.push(Community {
            id: format!("dom::{dkey}"),
            parent_id: None,
            level: 0,
            name: dkey.clone(),
            summary: format!(
                "Domain `{dkey}` containing {} module(s) and {} symbol(s)",
                mod_ids.len(),
                ncount
            ),
            cohesion,
            node_count: ncount,
        });
    }

    let domains_len = domain_comms.len();
    let modules_len = communities.len();
    let mean_cohesion = if modules_len > 0 {
        ((cohesion_sum / modules_len as f64) * 100.0).round() / 100.0
    } else {
        0.0
    };

    domain_comms.extend(communities);
    store.replace_communities(&domain_comms)?;
    store.assign_node_communities(&assignments)?;

    // Persist `is_hub` into each node's `metrics_json` so point queries (`context_pack`, `trace_flow`)
    // can check hub status without scanning the entire graph.
    let mut hub_metric_updates: Vec<(String, String)> = Vec::new();
    for n in &nodes {
        let is_hub = utility_hubs.contains(&n.id);
        let mut obj = serde_json::from_str::<serde_json::Value>(&n.metrics_json)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        let prev = obj.get("is_hub").and_then(|v| v.as_bool());
        if prev != Some(is_hub) {
            obj.insert("is_hub".to_string(), serde_json::Value::Bool(is_hub));
            hub_metric_updates.push((n.id.clone(), serde_json::Value::Object(obj).to_string()));
        }
    }
    store.update_node_metrics(&hub_metric_updates)?;

    let mut hub_names: Vec<String> = nodes
        .iter()
        .filter(|n| utility_hubs.contains(&n.id))
        .map(|n| format!("{} ({})", n.name, n.file_path))
        .collect();
    hub_names.sort();

    Ok(ClusterReport {
        domains: domains_len,
        modules: modules_len,
        utility_hubs_dampened: hub_names,
        mean_cohesion,
    })
}

fn extract_domain_key(file_path: &str) -> String {
    let parts: Vec<&str> = file_path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() >= 3 {
        // e.g., `crates/codegraph-store/src/lib.rs` -> `crates/codegraph-store`
        if matches!(parts[0], "crates" | "packages" | "services" | "apps" | "worked") {
            return format!("{}/{}", parts[0], parts[1]);
        }
        return parts[0].to_string();
    }
    if parts.len() == 2 {
        return parts[0].to_string();
    }
    "root".to_string()
}

fn extract_module_seed(file_path: &str) -> String {
    let no_ext = file_path.rsplit_once('.').map(|(s, _)| s).unwrap_or(file_path);
    let parts: Vec<&str> = no_ext.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() >= 3
        && matches!(
            parts[parts.len() - 2],
            "src" | "lib" | "app" | "tests" | "test" | "pkg" | "internal" | "cmd"
        )
    {
        // Prevent monorepo/multi-crate files like `crate-a/src/lib.rs` and `crate-b/src/lib.rs`
        // from colliding into a single shared `src/lib` module seed.
        format!("{}/{}", parts[parts.len() - 3], parts[parts.len() - 1])
    } else if parts.len() >= 2 {
        format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else {
        no_ext.to_string()
    }
}

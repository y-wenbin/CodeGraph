//! Finds modules and domains, and the utility hubs that would tie them all together.

use anyhow::Result;
use cartographer_store::{Community, Edge, EdgeKind, GraphStore, Node, NodeKind};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterReport {
    pub domains: usize,
    pub modules: usize,
    pub utility_hubs_dampened: Vec<String>,
    pub mean_cohesion: f64,
}

/// How many links lead to each node and away from it, apart from containment.
pub(crate) struct Degrees<'a> {
    fan_in: HashMap<&'a str, usize>,
    fan_out: HashMap<&'a str, usize>,
}

impl<'a> Degrees<'a> {
    pub fn new(edges: &'a [Edge]) -> Self {
        let mut degrees = Self { fan_in: HashMap::new(), fan_out: HashMap::new() };
        for e in edges.iter().filter(|e| e.kind != EdgeKind::Contains) {
            *degrees.fan_in.entry(&e.dst_id).or_default() += 1;
            *degrees.fan_out.entry(&e.src_id).or_default() += 1;
        }
        degrees
    }

    /// Fan-in and fan-out
    pub fn of(&self, id: &str) -> (usize, usize) {
        let count = |of: &HashMap<&str, usize>| of.get(id).copied().unwrap_or(0);
        (count(&self.fan_in), count(&self.fan_out))
    }
}

/// The ids of what is used everywhere and uses little itself, such as loggers and error types. Its links say nothing
/// about which parts of the code belong together.
pub fn detect_utility_hubs(nodes: &[Node], edges: &[Edge]) -> HashSet<String> {
    utility_hubs_by(nodes, &Degrees::new(edges))
}

pub(crate) fn utility_hubs_by(nodes: &[Node], degrees: &Degrees) -> HashSet<String> {
    let is_hub = |n: &&Node| {
        let (fan_in, fan_out) = degrees.of(&n.id);
        let (name, path) = (n.name.to_ascii_lowercase(), n.file_path.to_ascii_lowercase());
        let looks_like_util = name.contains("logger")
            || name == "log"
            || name.ends_with("error")
            || name.ends_with("exception")
            || ["util", "helper", "logging", "exceptions"].iter().any(|part| path.contains(part));
        (fan_in >= 6 && fan_out <= 1) || (looks_like_util && fan_in >= 3 && fan_out <= 2)
    };
    nodes.iter().filter(is_hub).map(|n| n.id.clone()).collect()
}

/// Whether the last clustering found that a node is a utility hub. It is stored, so that a query about one symbol
/// does not have to read the whole graph.
pub fn node_is_hub(node: &Node) -> bool {
    metrics_of(node).get("is_hub").and_then(Value::as_bool).unwrap_or(false)
}

/// `name (file)` for each node, sorted.
pub(crate) fn names_with_files<'a>(nodes: impl Iterator<Item = &'a Node>) -> Vec<String> {
    let mut names: Vec<String> = nodes.map(|n| format!("{} ({})", n.name, n.file_path)).collect();
    names.sort();
    names
}

/// What is known about a node besides its columns, or nothing if that can't be read.
pub(crate) fn metrics_of(node: &Node) -> Map<String, Value> {
    serde_json::from_str(&node.metrics_json).unwrap_or_default()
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

/// Groups the nodes into modules (level 1) and those into domains (level 0). Every node starts in the module of its
/// file and moves to the one that most of its links lead to; a domain is the folder that most of a module is in.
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

    // Calls to hubs count for less, or shared helpers would pull unrelated domains together
    let mut adj: HashMap<String, Vec<(String, f64)>> = HashMap::new();
    let node_ids: HashSet<String> = nodes.iter().map(|n| n.id.clone()).collect();
    for e in &edges {
        if !node_ids.contains(&e.src_id) || !node_ids.contains(&e.dst_id) || e.src_id == e.dst_id {
            continue;
        }
        let mut w = edge_base_weight(&e.kind) * e.confidence.max(0.2);
        let dst_in = in_deg.get(e.dst_id.as_str()).copied().unwrap_or(1) as f64;
        if utility_hubs.contains(&e.dst_id) || utility_hubs.contains(&e.src_id) {
            w *= 0.12 / (1.0 + dst_in.ln());
        } else if dst_in > 4.0 {
            w *= 1.0 / (1.0 + (dst_in - 3.0).ln());
        }
        adj.entry(e.src_id.clone()).or_default().push((e.dst_id.clone(), w));
        adj.entry(e.dst_id.clone()).or_default().push((e.src_id.clone(), w));
    }

    // Start from the file, so that modules follow the folder structure
    let mut labels: HashMap<String, String> = HashMap::new();
    for n in &nodes {
        labels.insert(n.id.clone(), extract_module_seed(&n.file_path));
    }

    let mut sorted_ids: Vec<String> = nodes.iter().map(|n| n.id.clone()).collect();
    sorted_ids.sort();

    for _ in 0..6 {
        let mut changed = 0usize;
        for nid in &sorted_ids {
            if utility_hubs.contains(nid) {
                // A hub stays in its own module instead of joining its callers
                continue;
            }
            let Some(nbrs) = adj.get(nid) else { continue };
            if nbrs.is_empty() {
                continue;
            }
            let cur_label = labels.get(nid).cloned().unwrap_or_default();
            let mut scores: BTreeMap<String, f64> = BTreeMap::new();
            // Keeps weakly connected files from switching back and forth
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

    let mut module_members: BTreeMap<String, Vec<&Node>> = BTreeMap::new();
    for n in &nodes {
        let mkey = labels.get(&n.id).cloned().unwrap_or_else(|| "root".into());
        module_members.entry(mkey).or_default().push(n);
    }

    let mut communities: Vec<Community> = Vec::new();
    let mut assignments: Vec<(String, String)> = Vec::with_capacity(nodes.len());
    let mut cohesion_sum = 0.0f64;
    let mut module_domains: HashMap<&str, String> = HashMap::new();
    let mut domain_sizes: BTreeMap<String, i64> = BTreeMap::new();
    let by_module: HashMap<&str, &str> = labels.iter().map(|(id, module)| (id.as_str(), module.as_str())).collect();
    let module_cohesion = Cohesion::new(&edges, &by_module, &utility_hubs);

    for (module, members) in &module_members {
        let mut votes: BTreeMap<String, usize> = BTreeMap::new();
        for m in members {
            *votes.entry(extract_domain_key(&m.file_path)).or_default() += 1;
        }
        let domain = votes.into_iter().max_by_key(|(_, count)| *count).map_or_else(|| "core".into(), |(domain, _)| domain);
        *domain_sizes.entry(domain.clone()).or_default() += members.len() as i64;

        let key_symbols: Vec<&str> = members
            .iter()
            .filter(|n| matches!(n.kind, NodeKind::Class | NodeKind::Interface | NodeKind::Struct | NodeKind::Trait | NodeKind::Function))
            .take(4)
            .map(|n| n.name.as_str())
            .collect();
        let summary =
            if key_symbols.is_empty() { String::new() } else { format!("Defines {}", key_symbols.join(", ")) };
        let cohesion = module_cohesion.of(module);
        cohesion_sum += cohesion;
        let id = format!("mod::{module}");
        assignments.extend(members.iter().map(|m| (m.id.clone(), id.clone())));
        communities.push(Community {
            id,
            parent_id: Some(format!("dom::{domain}")),
            level: 1,
            name: module.clone(),
            summary,
            cohesion,
            node_count: members.len() as i64,
        });
        module_domains.insert(module, domain);
    }

    let by_domain: HashMap<&str, &str> =
        by_module.iter().filter_map(|(id, module)| Some((*id, module_domains.get(module)?.as_str()))).collect();
    let domain_cohesion = Cohesion::new(&edges, &by_domain, &utility_hubs);
    let mut domain_comms: Vec<Community> = domain_sizes
        .into_iter()
        .map(|(domain, node_count)| Community {
            id: format!("dom::{domain}"),
            parent_id: None,
            level: 0,
            summary: String::new(),
            cohesion: domain_cohesion.of(&domain),
            node_count,
            name: domain,
        })
        .collect();

    let domains_len = domain_comms.len();
    let modules_len = communities.len();
    let mean_cohesion = round2(cohesion_sum / modules_len as f64);

    domain_comms.extend(communities);
    store.replace_communities(&domain_comms)?;
    store.assign_node_communities(&assignments)?;

    let mut metrics: Vec<(String, String)> = Vec::new();
    for n in &nodes {
        let is_hub = Value::Bool(utility_hubs.contains(&n.id));
        let mut known = metrics_of(n);
        if known.get("is_hub") != Some(&is_hub) {
            known.insert("is_hub".to_string(), is_hub);
            metrics.push((n.id.clone(), Value::Object(known).to_string()));
        }
    }
    store.update_node_metrics(&metrics)?;

    Ok(ClusterReport {
        domains: domains_len,
        modules: modules_len,
        utility_hubs_dampened: names_with_files(nodes.iter().filter(|n| utility_hubs.contains(&n.id))),
        mean_cohesion,
    })
}

/// For each group of nodes, how many links stay inside of it, and how many there are.
struct Cohesion<'a>(HashMap<&'a str, (usize, usize)>);

impl<'a> Cohesion<'a> {
    fn new(edges: &[Edge], group_of: &HashMap<&str, &'a str>, utility_hubs: &HashSet<String>) -> Self {
        let mut links: HashMap<&str, (usize, usize)> = HashMap::new();
        // Tests and shared helpers link to everything and say nothing about a group
        for e in edges.iter().filter(|e| e.kind != EdgeKind::Tests) {
            let (Some(&from), Some(&to)) = (group_of.get(e.src_id.as_str()), group_of.get(e.dst_id.as_str())) else {
                continue;
            };
            if from == to {
                let (inside, all) = links.entry(from).or_default();
                *inside += 1;
                *all += 1;
            } else if !utility_hubs.contains(&e.dst_id) && !utility_hubs.contains(&e.src_id) {
                links.entry(from).or_default().1 += 1;
                links.entry(to).or_default().1 += 1;
            }
        }
        Self(links)
    }

    /// From 0 to 1. A group without links is not divided.
    fn of(&self, group: &str) -> f64 {
        self.0.get(group).map_or(1.0, |(inside, all)| round2(*inside as f64 / *all as f64))
    }
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn extract_domain_key(file_path: &str) -> String {
    let parts: Vec<&str> = file_path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() >= 3 {
        // e.g., `crates/cartographer-store/src/lib.rs` -> `crates/cartographer-store`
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
        // `crate-a/src/lib.rs` and `crate-b/src/lib.rs` are different modules
        format!("{}/{}", parts[parts.len() - 3], parts[parts.len() - 1])
    } else if parts.len() >= 2 {
        format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else {
        no_ext.to_string()
    }
}

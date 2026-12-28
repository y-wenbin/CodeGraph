//! `arch_map`: the parts of a repository, by domain or by module.

use crate::answer::{AnswerReason, AnswerStatus, Caps, LeftOut};
use crate::cluster::{names_with_files, utility_hubs_by, Degrees};
use crate::cycles::file_cycles;
use crate::targets::{in_scope, scope_without_match};
use anyhow::{bail, Result};
use cartographer_store::{EdgeKind, GraphStore, NodeKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchMapResult {
    pub level: String,
    pub status: AnswerStatus,
    /// Why the status is not `complete`
    pub reasons: Vec<AnswerReason>,
    pub total_files: usize,
    pub total_nodes: usize,
    pub total_edges: usize,
    /// Size of each list that has a limit, before it was applied
    pub totals: BTreeMap<String, usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_out: Option<LeftOut>,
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
    /// What a module defines. A domain has none, its modules say it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    pub entry_points: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterDomainEdge {
    pub from: String,
    pub to: String,
    pub count: usize,
}

const MAX_MAP_DOMAINS: usize = 20;
const MAX_MAP_LINKS: usize = 25;
const MAX_MAP_HUBS: usize = 10;
const MAX_ENTRY_POINTS: usize = 4;
const MAP_NEXT_STEP: &str = "Pass a part of a domain's or module's name as `scope` to see only those, with their links and hubs.";

/// The domains or modules of a repository, how they are linked, and what an agent should know before reading code.
pub fn arch_map(store: &GraphStore, level: &str, scope: Option<&str>) -> Result<ArchMapResult> {
    let target_level: i64 = match level.to_ascii_lowercase().as_str() {
        "domains" => 0,
        "modules" => 1,
        _ => bail!("there is no level `{level}`; valid are `domains` and `modules`"),
    };
    let stats = store.stats()?;
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let communities = store.list_communities()?;

    let domain_of: HashMap<&str, &str> =
        communities.iter().filter_map(|c| Some((c.id.as_str(), c.parent_id.as_deref()?))).collect();
    // The entry of the map that a node belongs to
    let node_bucket: HashMap<&str, &str> = nodes
        .iter()
        .filter_map(|n| {
            let module = n.community_id.as_deref()?;
            let bucket = if target_level == 1 { module } else { domain_of.get(module).copied().unwrap_or(module) };
            Some((n.id.as_str(), bucket))
        })
        .collect();

    // Entry points: routes, and functions or classes that call more than they are called
    let degrees = Degrees::new(&edges);
    let mut entry_points_by_bucket: HashMap<&str, Vec<String>> = HashMap::new();
    for n in &nodes {
        let (fan_in, fan_out) = degrees.of(&n.id);
        let is_entry_point = match n.kind {
            NodeKind::Route => true,
            NodeKind::Class | NodeKind::Function | NodeKind::Interface | NodeKind::Trait => fan_out > 0 && fan_in <= 2,
            _ => false,
        };
        if let (true, Some(bucket)) = (is_entry_point, node_bucket.get(n.id.as_str())) {
            entry_points_by_bucket.entry(bucket).or_default().push(format!("{} ({})", n.name, n.location()));
        }
    }

    let level = if target_level == 1 { "modules" } else { "domains" };
    let mut caps = Caps::default();
    let mut domains: Vec<ArchDomainEntry> = communities
        .iter()
        .filter(|c| c.level == target_level && in_scope(scope, &[&c.name, &c.id]))
        .map(|c| ArchDomainEntry {
            id: c.id.clone(),
            name: c.name.clone(),
            level: c.level,
            node_count: c.node_count,
            cohesion: c.cohesion,
            summary: c.summary.clone(),
            entry_points: entry_points_by_bucket.remove(c.id.as_str()).unwrap_or_default(),
        })
        .collect();
    let in_map: HashSet<String> = domains.iter().map(|d| d.id.clone()).collect();
    let is_shown = |bucket: Option<&&str>| scope.is_none() || bucket.is_some_and(|b| in_map.contains(*b));
    caps.cap("domains", &mut domains, MAX_MAP_DOMAINS);
    for domain in &mut domains {
        caps.cap("domains[].entry_points", &mut domain.entry_points, MAX_ENTRY_POINTS);
    }

    let mut inter_counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for e in edges.iter().filter(|e| e.kind != EdgeKind::Contains) {
        let (from, to) = (node_bucket.get(e.src_id.as_str()), node_bucket.get(e.dst_id.as_str()));
        if let (Some(&src), Some(&dst)) = (from, to) {
            if src != dst && (is_shown(from) || is_shown(to)) {
                *inter_counts.entry((src, dst)).or_default() += 1;
            }
        }
    }
    let mut inter_domain_edges: Vec<InterDomainEdge> = inter_counts
        .into_iter()
        .map(|((from, to), count)| InterDomainEdge { from: from.to_string(), to: to.to_string(), count })
        .collect();
    inter_domain_edges.sort_by_key(|a| std::cmp::Reverse(a.count));
    caps.cap("inter_domain_edges", &mut inter_domain_edges, MAX_MAP_LINKS);

    let hubs = utility_hubs_by(&nodes, &degrees);
    let mut utility_hubs =
        names_with_files(nodes.iter().filter(|n| hubs.contains(&n.id) && is_shown(node_bucket.get(n.id.as_str()))));
    caps.cap("utility_hubs", &mut utility_hubs, MAX_MAP_HUBS);

    let circular_dependencies = file_cycles(&edges);

    let mut reasons: Vec<AnswerReason> = caps.reason().into_iter().collect();
    let mut status = AnswerStatus::from_reasons(&reasons);
    if let (Some(scope), true) = (scope, domains.is_empty()) {
        let known: Vec<&str> =
            communities.iter().filter(|c| c.level == target_level).map(|c| c.name.as_str()).collect();
        reasons.push(scope_without_match(scope, level.trim_end_matches('s'), &known));
        status = AnswerStatus::NotFound;
    }

    Ok(ArchMapResult {
        level: level.into(),
        status,
        reasons,
        totals: caps.totals.clone(),
        left_out: caps.left_out(MAP_NEXT_STEP),
        total_files: stats.files,
        total_nodes: stats.nodes,
        total_edges: stats.edges,
        domains,
        inter_domain_edges,
        utility_hubs,
        circular_dependencies,
    })
}

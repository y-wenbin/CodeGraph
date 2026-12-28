//! `full_graph_overview`: the domains, links and most connected symbols of a whole repository.

use crate::answer::{by_file, AnswerReason, AnswerStatus, Caps, LeftOut, ListedSymbol};
use crate::cluster::{names_with_files, utility_hubs_by, Degrees};
use crate::cycles::file_cycles;
use crate::targets::{in_scope, scope_without_match};
use anyhow::Result;
use cartographer_store::{EdgeKind, GraphStore, NodeKind};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverviewDomainSummary {
    pub id: String,
    pub name: String,
    pub node_count: i64,
    pub cohesion: f64,
    pub top_symbols: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverviewNode {
    #[serde(flatten)]
    pub symbol: ListedSymbol,
    pub domain: Option<String>,
    pub fan_in: usize,
    pub fan_out: usize,
    pub hub: bool,
}

impl AsRef<ListedSymbol> for OverviewNode {
    fn as_ref(&self) -> &ListedSymbol {
        &self.symbol
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverviewEdge {
    pub from: String,
    pub to: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct FullGraphOverview {
    pub status: AnswerStatus,
    /// Why the status is not `complete`
    pub reasons: Vec<AnswerReason>,
    pub total_files: usize,
    pub total_nodes: usize,
    pub total_edges: usize,
    pub cycles_count: usize,
    /// Size of each list that has a limit, before it was applied
    pub totals: BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_out: Option<LeftOut>,
    /// Whether `nodes` lacks some
    pub truncated: bool,
    pub domains: Vec<OverviewDomainSummary>,
    pub inter_domain_edges: Vec<OverviewEdge>,
    pub utility_hubs: Vec<String>,
    /// The files with the most connected symbols first
    #[serde(serialize_with = "by_file")]
    pub nodes: Vec<OverviewNode>,
}

pub const MIN_OVERVIEW_NODES: usize = 10;
pub const MAX_OVERVIEW_NODES: usize = 500;
const MAX_OVERVIEW_LINKS: usize = 30;
const MAX_OVERVIEW_HUBS: usize = 15;
const MAX_TOP_SYMBOLS: usize = 5;
const OVERVIEW_NEXT_STEP: &str = "Pass a part of a domain's name or of a path as `scope`, or raise `max_nodes` (at most 500).";
/// At most `max_nodes` symbols, those with the most links first.
pub fn full_graph_overview(store: &GraphStore, max_nodes: usize, scope: Option<&str>) -> Result<FullGraphOverview> {
    let stats = store.stats()?;
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let communities = store.list_communities()?;
    let degrees = Degrees::new(&edges);
    let hubs = utility_hubs_by(&nodes, &degrees);

    let parent_of: HashMap<&str, &str> =
        communities.iter().filter_map(|c| Some((c.id.as_str(), c.parent_id.as_deref()?))).collect();
    let domain_of: HashMap<&str, &str> = nodes
        .iter()
        .filter_map(|n| {
            let community = n.community_id.as_deref()?;
            Some((n.id.as_str(), parent_of.get(community).copied().unwrap_or(community)))
        })
        .collect();

    let mut links_between: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for e in edges.iter().filter(|e| e.kind != EdgeKind::Contains) {
        if let (Some(&from), Some(&to)) = (domain_of.get(e.src_id.as_str()), domain_of.get(e.dst_id.as_str())) {
            if from != to {
                *links_between.entry((from, to)).or_default() += 1;
            }
        }
    }

    let mut symbols: Vec<(usize, OverviewNode)> = Vec::new();
    let mut top_by_domain: HashMap<&str, Vec<(Reverse<usize>, &str)>> = HashMap::new();
    for n in nodes.iter().filter(|n| !matches!(n.kind, NodeKind::File | NodeKind::Module)) {
        let domain = domain_of.get(n.id.as_str()).copied();
        if !in_scope(scope, &[&n.file_path, &n.name, domain.unwrap_or_default()]) {
            continue;
        }
        let (fan_in, fan_out) = degrees.of(&n.id);
        if let Some(domain) = domain {
            top_by_domain.entry(domain).or_default().push((Reverse(fan_in + fan_out), &n.name));
        }
        symbols.push((
            fan_in + fan_out,
            OverviewNode {
                symbol: n.into(),
                domain: domain.map(str::to_string),
                fan_in,
                fan_out,
                hub: hubs.contains(&n.id),
            },
        ));
    }
    symbols.sort_by(|(a_links, a), (b_links, b)| b_links.cmp(a_links).then_with(|| a.symbol.node_id.cmp(&b.symbol.node_id)));
    let mut overview_nodes: Vec<OverviewNode> = symbols.into_iter().map(|(_, n)| n).collect();
    let mut shown: HashSet<String> = overview_nodes.iter().filter_map(|n| n.domain.clone()).collect();
    let mut caps = Caps::default();
    caps.cap("nodes", &mut overview_nodes, max_nodes.clamp(MIN_OVERVIEW_NODES, MAX_OVERVIEW_NODES));

    let domains: Vec<OverviewDomainSummary> = communities
        .iter()
        .filter(|c| c.level == 0 && in_scope(scope, &[&c.name, &c.id]))
        .map(|c| {
            let mut top = top_by_domain.remove(c.id.as_str()).unwrap_or_default();
            top.sort();
            caps.cap("domains[].top_symbols", &mut top, MAX_TOP_SYMBOLS);
            OverviewDomainSummary {
                id: c.id.clone(),
                name: c.name.clone(),
                node_count: c.node_count,
                cohesion: c.cohesion,
                top_symbols: top.into_iter().map(|(_, name)| name.to_string()).collect(),
            }
        })
        .collect();
    shown.extend(domains.iter().map(|d| d.id.clone()));
    let is_shown = |domain: Option<&&str>| scope.is_none() || domain.is_some_and(|d| shown.contains(*d));

    let mut inter_domain_edges: Vec<OverviewEdge> = links_between
        .into_iter()
        .filter(|((from, to), _)| is_shown(Some(from)) || is_shown(Some(to)))
        .map(|((from, to), count)| OverviewEdge { from: from.to_string(), to: to.to_string(), count })
        .collect();
    inter_domain_edges.sort_by_key(|link| Reverse(link.count));
    caps.cap("inter_domain_edges", &mut inter_domain_edges, MAX_OVERVIEW_LINKS);

    let mut utility_hubs =
        names_with_files(nodes.iter().filter(|n| hubs.contains(&n.id) && is_shown(domain_of.get(n.id.as_str()))));
    caps.cap("utility_hubs", &mut utility_hubs, MAX_OVERVIEW_HUBS);

    let mut reasons: Vec<AnswerReason> = caps.reason().into_iter().collect();
    let mut status = AnswerStatus::from_reasons(&reasons);
    if let (Some(scope), true) = (scope, domains.is_empty() && overview_nodes.is_empty()) {
        let known: Vec<&str> = communities.iter().filter(|c| c.level == 0).map(|c| c.name.as_str()).collect();
        reasons.push(scope_without_match(scope, "domain, path or symbol", &known));
        status = AnswerStatus::NotFound;
    }

    Ok(FullGraphOverview {
        status,
        reasons,
        total_files: stats.files,
        total_nodes: stats.nodes,
        total_edges: stats.edges,
        cycles_count: file_cycles(&edges).len(),
        truncated: caps.omitted.contains_key("nodes"),
        totals: caps.totals.clone(),
        left_out: caps.left_out(OVERVIEW_NEXT_STEP),
        domains,
        inter_domain_edges,
        utility_hubs,
        nodes: overview_nodes,
    })
}

use crate::cluster::detect_utility_hubs;
use crate::queries::{detect_file_cycles, resolve_target_node};
use anyhow::Result;
use codegraph_store::{EdgeKind, GraphStore, Node, NodeKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverviewDomainSummary {
    pub id: String,
    pub name: String,
    pub node_count: i64,
    pub cohesion: f64,
    pub top_symbols: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverviewNode {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub file: String,
    pub line: i64,
    pub domain: Option<String>,
    pub fan_in: usize,
    pub fan_out: usize,
    pub hub: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverviewEdge {
    pub from: String,
    pub to: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullGraphOverview {
    pub total_files: usize,
    pub total_nodes: usize,
    pub total_edges: usize,
    pub cycles_count: usize,
    pub truncated: bool,
    pub domains: Vec<OverviewDomainSummary>,
    pub inter_domain_edges: Vec<OverviewEdge>,
    pub utility_hubs: Vec<String>,
    pub nodes: Vec<OverviewNode>,
}

/// Token-bounded whole-repository topology overview for MCP agents.
pub fn full_graph_overview(
    store: &GraphStore,
    max_nodes: usize,
    scope: Option<&str>,
) -> Result<FullGraphOverview> {
    let cap = max_nodes.clamp(10, 500);
    let stats = store.stats()?;
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let comms = store.list_communities()?;
    let hubs = detect_utility_hubs(&nodes, &edges);
    let cycles = detect_file_cycles(store)?;

    let comm_parent: HashMap<&str, Option<&str>> = comms
        .iter()
        .map(|c| (c.id.as_str(), c.parent_id.as_deref()))
        .collect();
    let domain_of = |n: &Node| -> Option<String> {
        let cid = n.community_id.as_deref()?;
        if let Some(Some(parent)) = comm_parent.get(cid) {
            Some((*parent).to_string())
        } else {
            Some(cid.to_string())
        }
    };

    let mut in_deg: HashMap<&str, usize> = HashMap::new();
    let mut out_deg: HashMap<&str, usize> = HashMap::new();
    let mut inter_dom: BTreeMap<(String, String), usize> = BTreeMap::new();
    let node_dom: HashMap<&str, Option<String>> = nodes
        .iter()
        .map(|n| (n.id.as_str(), domain_of(n)))
        .collect();

    for e in &edges {
        if e.kind == EdgeKind::Contains {
            continue;
        }
        *in_deg.entry(e.dst_id.as_str()).or_insert(0) += 1;
        *out_deg.entry(e.src_id.as_str()).or_insert(0) += 1;
        if let (Some(Some(da)), Some(Some(db))) = (
            node_dom.get(e.src_id.as_str()),
            node_dom.get(e.dst_id.as_str()),
        ) {
            if da != db {
                *inter_dom.entry((da.clone(), db.clone())).or_insert(0) += 1;
            }
        }
    }

    let mut top_by_domain: HashMap<String, Vec<(usize, String)>> = HashMap::new();
    let mut overview_nodes: Vec<OverviewNode> = Vec::new();
    for n in &nodes {
        if matches!(n.kind, NodeKind::File | NodeKind::Module) {
            continue;
        }
        let dom = node_dom.get(n.id.as_str()).cloned().flatten();
        if let Some(sc) = scope {
            let matches_scope = n.file_path.contains(sc)
                || n.name.contains(sc)
                || dom.as_deref().map(|d| d.contains(sc)).unwrap_or(false);
            if !matches_scope {
                continue;
            }
        }
        let fi = in_deg.get(n.id.as_str()).copied().unwrap_or(0);
        let fo = out_deg.get(n.id.as_str()).copied().unwrap_or(0);
        if let Some(ref d) = dom {
            top_by_domain
                .entry(d.clone())
                .or_default()
                .push((fi + fo, n.name.clone()));
        }
        overview_nodes.push(OverviewNode {
            id: n.id.clone(),
            name: n.name.clone(),
            kind: n.kind.as_str().to_string(),
            file: n.file_path.clone(),
            line: n.start_line,
            domain: dom,
            fan_in: fi,
            fan_out: fo,
            hub: hubs.contains(&n.id),
        });
    }

    overview_nodes.sort_by(|a, b| {
        (b.fan_in + b.fan_out)
            .cmp(&(a.fan_in + a.fan_out))
            .then_with(|| a.id.cmp(&b.id))
    });
    let truncated = overview_nodes.len() > cap;
    overview_nodes.truncate(cap);

    let domains: Vec<OverviewDomainSummary> = comms
        .iter()
        .filter(|c| c.level == 0)
        .filter(|c| scope.map(|s| c.name.contains(s) || c.id.contains(s)).unwrap_or(true))
        .map(|c| {
            let mut syms = top_by_domain.remove(&c.id).unwrap_or_default();
            syms.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            syms.truncate(5);
            OverviewDomainSummary {
                id: c.id.clone(),
                name: c.name.clone(),
                node_count: c.node_count,
                cohesion: c.cohesion,
                top_symbols: syms.into_iter().map(|(_, name)| name).collect(),
            }
        })
        .collect();

    let mut inter_domain_edges: Vec<OverviewEdge> = inter_dom
        .into_iter()
        .map(|((from, to), count)| OverviewEdge { from, to, count })
        .collect();
    inter_domain_edges.sort_by_key(|a| std::cmp::Reverse(a.count));
    inter_domain_edges.truncate(30);

    let node_by_id: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut utility_hubs: Vec<String> = hubs
        .into_iter()
        .filter_map(|id| {
            node_by_id
                .get(id.as_str())
                .map(|n| format!("{} ({})", n.name, n.file_path))
        })
        .collect();
    utility_hubs.sort();
    utility_hubs.truncate(15);

    Ok(FullGraphOverview {
        total_files: stats.files,
        total_nodes: stats.nodes,
        total_edges: stats.edges,
        cycles_count: cycles.len(),
        truncated,
        domains,
        inter_domain_edges,
        utility_hubs,
        nodes: overview_nodes,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceLifeline {
    pub id: String,
    pub label: String,
    pub order: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceMessage {
    pub step: usize,
    pub depth: usize,
    pub from_id: String,
    pub from_name: String,
    pub from_lifeline: String,
    pub to_id: String,
    pub to_name: String,
    pub to_lifeline: String,
    pub edge_kind: String,
    pub provenance: String,
    pub location: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceTraceResult {
    pub entry_id: String,
    pub entry_name: String,
    pub entry_kind: String,
    pub entry_location: String,
    pub lifelines: Vec<SequenceLifeline>,
    pub messages: Vec<SequenceMessage>,
}

fn lifeline_for_node(n: &Node) -> (&'static str, &'static str, usize) {
    match n.kind {
        NodeKind::Prototype | NodeKind::DesignComponent => ("prototype", "Design Prototype", 0),
        NodeKind::UiSurface | NodeKind::UiElement => ("ui", "UI Surface / Control", 1),
        NodeKind::Route => ("route", "HTTP Route", 3),
        NodeKind::Table => ("db", "Database Table", 5),
        NodeKind::Event => ("event", "Event Bus", 6),
        NodeKind::Test => ("test", "Test", 7),
        _ => {
            let low = n.file_path.to_ascii_lowercase();
            if low.ends_with(".tsx")
                || low.ends_with(".jsx")
                || low.contains("/web/")
                || low.contains("/frontend/")
                || low.contains("/client/")
                || low.starts_with("web/")
                || low.starts_with("frontend/")
            {
                ("frontend", "Frontend Handler", 2)
            } else {
                ("service", "Backend Service", 4)
            }
        }
    }
}

/// Ordered cross-layer swimlane sequence trace from a UI control, prototype, route, or symbol.
pub fn sequence_trace(
    store: &GraphStore,
    entry_query: &str,
    max_depth: usize,
) -> Result<SequenceTraceResult> {
    let entry = if let Some(exact) = store.get_node(entry_query)? {
        exact
    } else if let Some(h) = store
        .locate(entry_query, Some(&NodeKind::UiElement), 1)?
        .into_iter()
        .next()
    {
        h.node
    } else if let Some(h) = store
        .locate(entry_query, Some(&NodeKind::UiSurface), 1)?
        .into_iter()
        .next()
    {
        h.node
    } else if let Some(h) = store
        .locate(entry_query, Some(&NodeKind::Route), 1)?
        .into_iter()
        .next()
    {
        h.node
    } else {
        resolve_target_node(store, entry_query)?
    };

    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let hubs = detect_utility_hubs(&nodes, &edges);
    let node_map: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let mut out_adj: HashMap<&str, Vec<(&str, &str, &str)>> = HashMap::new();
    for e in &edges {
        match e.kind {
            EdgeKind::ContainsUi
            | EdgeKind::Triggers
            | EdgeKind::Calls
            | EdgeKind::CallsRoute
            | EdgeKind::ReadsTable
            | EdgeKind::WritesTable
            | EdgeKind::PublishesEvent
            | EdgeKind::SubscribesEvent => {
                out_adj.entry(e.src_id.as_str()).or_default().push((
                    e.dst_id.as_str(),
                    e.kind.as_str(),
                    e.provenance.as_str(),
                ));
            }
            EdgeKind::ExposesRoute => {
                // Bridge HTTP route to server handler AND handler to route
                out_adj.entry(e.dst_id.as_str()).or_default().push((
                    e.src_id.as_str(),
                    "HANDLED_BY",
                    e.provenance.as_str(),
                ));
                out_adj.entry(e.src_id.as_str()).or_default().push((
                    e.dst_id.as_str(),
                    "EXPOSES_ROUTE",
                    e.provenance.as_str(),
                ));
            }
            EdgeKind::DesignedIn if e.dst_id == entry.id => {
                out_adj.entry(e.dst_id.as_str()).or_default().push((
                    e.src_id.as_str(),
                    "IMPLEMENTED_BY",
                    e.provenance.as_str(),
                ));
            }
            _ => {}
        }
    }

    let mut messages: Vec<SequenceMessage> = Vec::new();
    let mut used_lifelines: BTreeMap<usize, SequenceLifeline> = BTreeMap::new();
    let (el_id, el_label, el_ord) = lifeline_for_node(&entry);
    used_lifelines.insert(
        el_ord,
        SequenceLifeline {
            id: el_id.to_string(),
            label: el_label.to_string(),
            order: el_ord,
        },
    );

    let mut visited: HashSet<String> = HashSet::from([entry.id.clone()]);
    let mut queue: VecDeque<(String, usize)> = VecDeque::from([(entry.id.clone(), 0)]);

    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= max_depth || messages.len() >= 120 {
            continue;
        }
        let Some(src_node) = node_map.get(cur.as_str()) else {
            continue;
        };
        let (from_ll, from_label, from_ord) = lifeline_for_node(src_node);
        used_lifelines
            .entry(from_ord)
            .or_insert_with(|| SequenceLifeline {
                id: from_ll.to_string(),
                label: from_label.to_string(),
                order: from_ord,
            });

        if let Some(nbrs) = out_adj.get(cur.as_str()) {
            for &(dst_id, ek, prov) in nbrs {
                if hubs.contains(dst_id) || dst_id == cur {
                    continue;
                }
                let Some(dst_node) = node_map.get(dst_id) else {
                    continue;
                };
                // Avoid ping-ponging back to the immediately preceding node across ExposesRoute
                if visited.contains(dst_id) && ek == "EXPOSES_ROUTE" {
                    continue;
                }
                let (to_ll, to_label, to_ord) = lifeline_for_node(dst_node);
                used_lifelines
                    .entry(to_ord)
                    .or_insert_with(|| SequenceLifeline {
                        id: to_ll.to_string(),
                        label: to_label.to_string(),
                        order: to_ord,
                    });

                let step_no = messages.len() + 1;
                messages.push(SequenceMessage {
                    step: step_no,
                    depth: depth + 1,
                    from_id: src_node.id.clone(),
                    from_name: src_node.name.clone(),
                    from_lifeline: from_ll.to_string(),
                    to_id: dst_node.id.clone(),
                    to_name: dst_node.name.clone(),
                    to_lifeline: to_ll.to_string(),
                    edge_kind: ek.to_string(),
                    provenance: prov.to_string(),
                    location: format!("{}:{}", dst_node.file_path, dst_node.start_line),
                });

                if visited.insert(dst_node.id.clone()) {
                    queue.push_back((dst_node.id.clone(), depth + 1));
                }
            }
        }
    }

    Ok(SequenceTraceResult {
        entry_id: entry.id,
        entry_name: entry.name,
        entry_kind: entry.kind.as_str().to_string(),
        entry_location: format!("{}:{}", entry.file_path, entry.start_line),
        lifelines: used_lifelines.into_values().collect(),
        messages,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataAccessorRef {
    pub node_id: String,
    pub name: String,
    pub kind: String,
    pub location: String,
    pub provenance: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataTableEntry {
    pub id: String,
    pub name: String,
    pub readers: Vec<DataAccessorRef>,
    pub writers: Vec<DataAccessorRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataEventEntry {
    pub id: String,
    pub name: String,
    pub publishers: Vec<DataAccessorRef>,
    pub subscribers: Vec<DataAccessorRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataErdMap {
    pub status: String,
    pub tables: Vec<DataTableEntry>,
    pub events: Vec<DataEventEntry>,
}

/// Extracts all SQL tables (readers/writers) and pub/sub events (publishers/subscribers).
pub fn data_erd_map(store: &GraphStore) -> Result<DataErdMap> {
    let tables_nodes = store.list_nodes_by_kind(&NodeKind::Table)?;
    let event_nodes = store.list_nodes_by_kind(&NodeKind::Event)?;
    if tables_nodes.is_empty() && event_nodes.is_empty() {
        return Ok(DataErdMap {
            status: "layer_not_present".to_string(),
            tables: Vec::new(),
            events: Vec::new(),
        });
    }

    let mut src_ids: HashSet<String> = HashSet::new();
    let mut table_in: HashMap<String, Vec<(String, EdgeKind, String)>> = HashMap::new();
    let mut event_in: HashMap<String, Vec<(String, EdgeKind, String)>> = HashMap::new();

    for t in &tables_nodes {
        for e in store.neighbors_in(&t.id)? {
            if matches!(e.kind, EdgeKind::ReadsTable | EdgeKind::WritesTable) {
                src_ids.insert(e.src_id.clone());
                table_in
                    .entry(t.id.clone())
                    .or_default()
                    .push((e.src_id, e.kind, e.provenance.as_str().to_string()));
            }
        }
    }
    for ev in &event_nodes {
        for e in store.neighbors_in(&ev.id)? {
            if matches!(
                e.kind,
                EdgeKind::PublishesEvent | EdgeKind::SubscribesEvent
            ) {
                src_ids.insert(e.src_id.clone());
                event_in
                    .entry(ev.id.clone())
                    .or_default()
                    .push((e.src_id, e.kind, e.provenance.as_str().to_string()));
            }
        }
    }

    let id_vec: Vec<String> = src_ids.into_iter().collect();
    let node_map: HashMap<String, Node> = store
        .get_nodes_by_ids(&id_vec)?
        .into_iter()
        .map(|n| (n.id.clone(), n))
        .collect();

    let to_ref = |nid: &str, prov: String| -> Option<DataAccessorRef> {
        let n = node_map.get(nid)?;
        Some(DataAccessorRef {
            node_id: n.id.clone(),
            name: n.name.clone(),
            kind: n.kind.as_str().to_string(),
            location: format!("{}:{}", n.file_path, n.start_line),
            provenance: prov,
        })
    };

    let mut tables = Vec::with_capacity(tables_nodes.len());
    for t in tables_nodes {
        let mut readers = Vec::new();
        let mut writers = Vec::new();
        let mut seen_r = HashSet::new();
        let mut seen_w = HashSet::new();
        if let Some(list) = table_in.remove(&t.id) {
            for (sid, ek, prov) in list {
                if ek == EdgeKind::WritesTable {
                    if seen_w.insert(sid.clone()) {
                        if let Some(r) = to_ref(&sid, prov) {
                            writers.push(r);
                        }
                    }
                } else if seen_r.insert(sid.clone()) {
                    if let Some(r) = to_ref(&sid, prov) {
                        readers.push(r);
                    }
                }
            }
        }
        tables.push(DataTableEntry {
            id: t.id,
            name: t.name,
            readers,
            writers,
        });
    }
    tables.sort_by(|a, b| {
        (b.writers.len() + b.readers.len())
            .cmp(&(a.writers.len() + a.readers.len()))
            .then_with(|| a.name.cmp(&b.name))
    });

    let mut events = Vec::with_capacity(event_nodes.len());
    for ev in event_nodes {
        let mut publishers = Vec::new();
        let mut subscribers = Vec::new();
        let mut seen_p = HashSet::new();
        let mut seen_s = HashSet::new();
        if let Some(list) = event_in.remove(&ev.id) {
            for (sid, ek, prov) in list {
                if ek == EdgeKind::PublishesEvent {
                    if seen_p.insert(sid.clone()) {
                        if let Some(r) = to_ref(&sid, prov) {
                            publishers.push(r);
                        }
                    }
                } else if seen_s.insert(sid.clone()) {
                    if let Some(r) = to_ref(&sid, prov) {
                        subscribers.push(r);
                    }
                }
            }
        }
        events.push(DataEventEntry {
            id: ev.id,
            name: ev.name,
            publishers,
            subscribers,
        });
    }
    events.sort_by(|a, b| {
        (b.publishers.len() + b.subscribers.len())
            .cmp(&(a.publishers.len() + a.subscribers.len()))
            .then_with(|| a.name.cmp(&b.name))
    });

    Ok(DataErdMap {
        status: "ok".to_string(),
        tables,
        events,
    })
}

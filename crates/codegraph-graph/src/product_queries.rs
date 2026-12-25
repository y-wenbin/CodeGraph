use crate::queries::{resolve_target_node, FlowStep};
use anyhow::{anyhow, Result};
use codegraph_store::{Edge, EdgeKind, ExternalLink, GraphStore, Node, NodeKind};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProductRef {
    pub id: String,
    pub name: String,
    pub kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub provider: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodeProductContext {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub prototypes: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ui_elements: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tickets: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub feature_flags: Vec<ProductRef>,
}

impl NodeProductContext {
    pub fn is_empty(&self) -> bool {
        self.features.is_empty()
            && self.prototypes.is_empty()
            && self.ui_elements.is_empty()
            && self.tickets.is_empty()
            && self.feature_flags.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductMapFeature {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub prototypes: Vec<ProductRef>,
    pub ui_elements: Vec<ProductRef>,
    pub tickets: Vec<ProductRef>,
    pub flags: Vec<String>,
    pub code_node_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductMapResult {
    pub status: String,
    pub features: Vec<ProductMapFeature>,
    pub prototypes: Vec<ProductRef>,
    pub ui_surfaces: Vec<ProductRef>,
    pub tickets: Vec<ProductRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UxTraceResult {
    pub entry_id: String,
    pub entry_name: String,
    pub entry_kind: String,
    pub entry_location: String,
    pub linked_prototypes: Vec<ProductRef>,
    pub linked_features: Vec<ProductRef>,
    pub e2e_tests: Vec<ProductRef>,
    pub steps: Vec<FlowStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TicketContextResult {
    pub ticket: Node,
    pub external_links: Vec<ExternalLink>,
    pub linked_features: Vec<ProductRef>,
    pub linked_prototypes: Vec<ProductRef>,
    pub linked_ui_elements: Vec<ProductRef>,
    pub linked_symbols: Vec<ProductRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeatureCoverageEntry {
    pub feature_id: String,
    pub feature_name: String,
    pub code_symbols: usize,
    pub ui_elements: usize,
    pub prototypes: usize,
    pub unit_tests: usize,
    pub e2e_tests: usize,
    pub tickets: usize,
    pub flags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeatureCoverageReport {
    pub status: String,
    pub features: Vec<FeatureCoverageEntry>,
    pub unmapped_ui_elements: Vec<String>,
    pub orphaned_feature_flags: Vec<String>,
}

/// Collects product, design, UI, ticket, and flag context reachable from `node_id`.
/// Returns `None` on pure-code repositories so `context_pack` stays lean with zero token waste.
pub fn collect_product_context_for_node(
    store: &GraphStore,
    node_id: &str,
) -> Result<Option<NodeProductContext>> {
    if !store.has_any_product_nodes()? {
        return Ok(None);
    }
    let nodes = store.list_nodes()?;

    let edges = store.list_edges()?;
    let ext_links = store.list_external_links(None)?;
    let node_map: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let ext_by_node: HashMap<&str, &ExternalLink> = ext_links
        .iter()
        .map(|l| (l.node_id.as_str(), l))
        .collect();

    // Build reverse + HTTP-bridge adjacency so backend symbols trace back up to UI buttons & prototypes!
    let mut rev_adj: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut fwd_product: HashMap<&str, Vec<&Edge>> = HashMap::new();
    let mut callers_of_route: HashMap<&str, Vec<&str>> = HashMap::new();

    for e in &edges {
        match e.kind {
            EdgeKind::Calls | EdgeKind::Triggers | EdgeKind::ContainsUi | EdgeKind::Imports => {
                rev_adj.entry(e.dst_id.as_str()).or_default().push(e.src_id.as_str());
            }
            EdgeKind::CallsRoute => {
                callers_of_route.entry(e.dst_id.as_str()).or_default().push(e.src_id.as_str());
            }
            EdgeKind::ExposesRoute => {
                rev_adj.entry(e.src_id.as_str()).or_default().push(e.dst_id.as_str());
            }
            EdgeKind::ImplementsFeature
            | EdgeKind::DesignedIn
            | EdgeKind::TrackedBy
            | EdgeKind::GatedBy
            | EdgeKind::TokensFrom => {
                fwd_product.entry(e.src_id.as_str()).or_default().push(e);
            }
            _ => {}
        }
    }

    // Bridge routes in reverse: Route <- CALLS_ROUTE <- Frontend Handler
    for (route_id, callers) in &callers_of_route {
        for c in callers {
            rev_adj.entry(*route_id).or_default().push(*c);
        }
    }

    // Also include enclosing file node so file-level ticket/feature/design links surface cleanly
    let mut seeds: Vec<&str> = vec![node_id];
    let file_id_owned: String;
    if let Some(n) = node_map.get(node_id) {
        file_id_owned = format!("file::{}", n.file_path);
        if node_map.contains_key(file_id_owned.as_str()) {
            seeds.push(file_id_owned.as_str());
        }
    }

    // Reverse BFS up to 5 hops to discover upstream callers, UI buttons, and UI surfaces
    let mut visited: HashSet<&str> = seeds.iter().copied().collect();
    let mut queue: VecDeque<(&str, usize)> = seeds.iter().map(|s| (*s, 0)).collect();
    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= 5 {
            continue;
        }
        if let Some(prevs) = rev_adj.get(cur) {
            for p in prevs {
                if visited.insert(*p) {
                    queue.push_back((*p, depth + 1));
                }
            }
        }
    }

    // Also expand 1 hop along product links from all visited nodes (so features bring their tickets/prototypes)
    let mut ctx = NodeProductContext::default();
    let mut seen_ids: HashSet<String> = HashSet::new();

    let mut push_ref = |n: &Node, ctx: &mut NodeProductContext| {
        if !seen_ids.insert(n.id.clone()) {
            return;
        }
        let pref = node_to_product_ref(n, ext_by_node.get(n.id.as_str()).copied());
        match n.kind {
            NodeKind::Feature => ctx.features.push(pref),
            NodeKind::Prototype | NodeKind::DesignComponent => ctx.prototypes.push(pref),
            NodeKind::UiElement | NodeKind::UiSurface => ctx.ui_elements.push(pref),
            NodeKind::Ticket => ctx.tickets.push(pref),
            NodeKind::FeatureFlag => ctx.feature_flags.push(pref),
            _ => {}
        }
    };

    let visited_vec: Vec<&str> = visited.into_iter().collect();
    let mut feature_ids: Vec<&str> = Vec::new();

    for vid in &visited_vec {
        if let Some(n) = node_map.get(vid) {
            if matches!(
                n.kind,
                NodeKind::UiElement
                    | NodeKind::UiSurface
                    | NodeKind::Feature
                    | NodeKind::Prototype
                    | NodeKind::DesignComponent
                    | NodeKind::Ticket
                    | NodeKind::FeatureFlag
            ) && *vid != node_id
            {
                push_ref(n, &mut ctx);
            }
        }
        if let Some(pe) = fwd_product.get(vid) {
            for e in pe {
                if let Some(dst) = node_map.get(e.dst_id.as_str()) {
                    if dst.kind == NodeKind::Feature {
                        feature_ids.push(dst.id.as_str());
                    }
                    push_ref(dst, &mut ctx);
                }
            }
        }
    }

    // Pull tickets/prototypes/flags attached to discovered Features
    for fid in feature_ids {
        if let Some(pe) = fwd_product.get(fid) {
            for e in pe {
                if let Some(dst) = node_map.get(e.dst_id.as_str()) {
                    push_ref(dst, &mut ctx);
                }
            }
        }
    }

    if ctx.is_empty() {
        Ok(None)
    } else {
        Ok(Some(ctx))
    }
}

/// Top-down adaptive product map (Zoom 0).
pub fn product_map(store: &GraphStore, scope: Option<&str>) -> Result<ProductMapResult> {
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let ext_links = store.list_external_links(None)?;
    let node_map: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let ext_by_node: HashMap<&str, &ExternalLink> = ext_links
        .iter()
        .map(|l| (l.node_id.as_str(), l))
        .collect();

    let features_raw: Vec<&Node> = nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Feature)
        .filter(|n| scope.map(|s| n.name.contains(s) || n.id.contains(s)).unwrap_or(true))
        .collect();
    let prototypes: Vec<ProductRef> = nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Prototype | NodeKind::DesignComponent))
        .map(|n| node_to_product_ref(n, ext_by_node.get(n.id.as_str()).copied()))
        .collect();
    let ui_surfaces: Vec<ProductRef> = nodes
        .iter()
        .filter(|n| n.kind == NodeKind::UiSurface)
        .map(|n| node_to_product_ref(n, ext_by_node.get(n.id.as_str()).copied()))
        .collect();
    let tickets: Vec<ProductRef> = nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Ticket)
        .map(|n| node_to_product_ref(n, ext_by_node.get(n.id.as_str()).copied()))
        .collect();

    if features_raw.is_empty() && prototypes.is_empty() && ui_surfaces.is_empty() && tickets.is_empty() {
        return Ok(ProductMapResult {
            status: "layer_not_present".into(),
            features: Vec::new(),
            prototypes,
            ui_surfaces,
            tickets,
        });
    }

    let mut features = Vec::new();
    for f in features_raw {
        let mut f_protos = Vec::new();
        let mut f_ui = Vec::new();
        let mut f_tickets = Vec::new();
        let mut f_flags = Vec::new();
        let mut code_count = 0usize;

        for e in &edges {
            if e.src_id == f.id {
                if let Some(dst) = node_map.get(e.dst_id.as_str()) {
                    match e.kind {
                        EdgeKind::DesignedIn => {
                            f_protos.push(node_to_product_ref(dst, ext_by_node.get(dst.id.as_str()).copied()))
                        }
                        EdgeKind::TrackedBy => {
                            f_tickets.push(node_to_product_ref(dst, ext_by_node.get(dst.id.as_str()).copied()))
                        }
                        EdgeKind::GatedBy => f_flags.push(dst.name.clone()),
                        _ => {}
                    }
                }
            } else if e.dst_id == f.id && e.kind == EdgeKind::ImplementsFeature {
                if let Some(src) = node_map.get(e.src_id.as_str()) {
                    if matches!(src.kind, NodeKind::UiElement | NodeKind::UiSurface) {
                        f_ui.push(node_to_product_ref(src, ext_by_node.get(src.id.as_str()).copied()));
                    } else {
                        code_count += 1;
                    }
                }
            }
        }

        features.push(ProductMapFeature {
            id: f.id.clone(),
            name: f.name.clone(),
            summary: f.summary.clone(),
            prototypes: f_protos,
            ui_elements: f_ui,
            tickets: f_tickets,
            flags: f_flags,
            code_node_count: code_count,
        });
    }

    Ok(ProductMapResult {
        status: "ok".into(),
        features,
        prototypes,
        ui_surfaces,
        tickets,
    })
}

/// Full Design -> UI Button/Screen -> Frontend Handler -> HTTP Route -> Backend -> DB Table/Event vertical trace.
pub fn trace_ux(store: &GraphStore, query: &str, max_depth: usize) -> Result<UxTraceResult> {
    // Prefer UiElement -> UiSurface -> Prototype -> any node match
    let entry = if let Some(exact) = store.get_node(query)? {
        exact
    } else if let Some(h) = store.locate(query, Some(&NodeKind::UiElement), 1)?.into_iter().next() {
        h.node
    } else if let Some(h) = store.locate(query, Some(&NodeKind::UiSurface), 1)?.into_iter().next() {
        h.node
    } else if let Some(h) = store.locate(query, Some(&NodeKind::Prototype), 1)?.into_iter().next() {
        h.node
    } else {
        resolve_target_node(store, query)?
    };

    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let ext_links = store.list_external_links(None)?;
    let node_map: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let ext_by_node: HashMap<&str, &ExternalLink> = ext_links
        .iter()
        .map(|l| (l.node_id.as_str(), l))
        .collect();

    let mut out_adj: HashMap<&str, Vec<(&str, &str, &str)>> = HashMap::new();
    let mut linked_prototypes = Vec::new();
    let mut linked_features = Vec::new();
    let mut e2e_tests = Vec::new();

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
            // Bridge across HTTP boundary: Route -> EXPOSES_ROUTE handler (so frontend CallsRoute flows into backend!)
            EdgeKind::ExposesRoute => {
                out_adj.entry(e.dst_id.as_str()).or_default().push((
                    e.src_id.as_str(),
                    "HANDLED_BY",
                    e.provenance.as_str(),
                ));
            }
            // If starting from a Prototype, step into implementing UI elements/surfaces
            EdgeKind::DesignedIn => {
                if e.src_id == entry.id {
                    if let Some(dst) = node_map.get(e.dst_id.as_str()) {
                        linked_prototypes.push(node_to_product_ref(dst, ext_by_node.get(dst.id.as_str()).copied()));
                    }
                } else if e.dst_id == entry.id {
                    out_adj.entry(e.dst_id.as_str()).or_default().push((
                        e.src_id.as_str(),
                        "IMPLEMENTED_BY",
                        e.provenance.as_str(),
                    ));
                }
            }
            EdgeKind::ImplementsFeature if e.src_id == entry.id => {
                if let Some(dst) = node_map.get(e.dst_id.as_str()) {
                    linked_features.push(node_to_product_ref(dst, ext_by_node.get(dst.id.as_str()).copied()));
                }
            }
            EdgeKind::VerifiedByE2e if e.dst_id == entry.id => {
                if let Some(src) = node_map.get(e.src_id.as_str()) {
                    e2e_tests.push(node_to_product_ref(src, None));
                }
            }
            _ => {}
        }
    }

    // Also include file-level prototypes for entry's file (e.g. Framer/Figma Free comment on CheckoutPage.tsx)
    let entry_file_id = format!("file::{}", entry.file_path);
    for e in &edges {
        if e.kind == EdgeKind::DesignedIn
            && (e.src_id == entry_file_id || node_map.get(e.src_id.as_str()).map(|n| n.file_path == entry.file_path).unwrap_or(false))
        {
            if let Some(dst) = node_map.get(e.dst_id.as_str()) {
                if !linked_prototypes.iter().any(|p| p.id == dst.id) {
                    linked_prototypes.push(node_to_product_ref(dst, ext_by_node.get(dst.id.as_str()).copied()));
                }
            }
        }
    }

    let mut steps = Vec::new();
    let mut visited: HashSet<String> = HashSet::from([entry.id.clone()]);
    let mut queue: VecDeque<(String, usize)> = VecDeque::from([(entry.id.clone(), 0)]);

    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= max_depth {
            continue;
        }
        if let Some(nbrs) = out_adj.get(cur.as_str()) {
            for &(dst_id, ek, prov) in nbrs {
                if let Some(dst) = node_map.get(dst_id) {
                    steps.push(FlowStep {
                        depth: depth + 1,
                        from_id: cur.clone(),
                        to_id: dst.id.clone(),
                        to_name: dst.name.clone(),
                        to_kind: dst.kind.as_str().to_string(),
                        to_location: format!("{}:{}", dst.file_path, dst.start_line),
                        edge_kind: ek.to_string(),
                        provenance: prov.to_string(),
                    });
                    if visited.insert(dst.id.clone()) {
                        queue.push_back((dst.id.clone(), depth + 1));
                    }
                }
            }
        }
    }

    Ok(UxTraceResult {
        entry_id: entry.id,
        entry_name: entry.name,
        entry_kind: entry.kind.as_str().to_string(),
        entry_location: format!("{}:{}", entry.file_path, entry.start_line),
        linked_prototypes,
        linked_features,
        e2e_tests,
        steps,
    })
}

/// Resolves any ticket key (`ENG-142`, `LARK-88`, `GH-19`) or natural-language query via FTS5.
pub fn ticket_context(store: &GraphStore, query: &str) -> Result<TicketContextResult> {
    let direct_id = if query.starts_with("ticket::") {
        query.to_string()
    } else {
        format!("ticket::{query}")
    };

    let ticket = if let Some(n) = store.get_node(&direct_id)? {
        n
    } else if let Some(h) = store.locate(query, Some(&NodeKind::Ticket), 1)?.into_iter().next() {
        h.node
    } else {
        return Err(anyhow!("ticket not found: `{query}`"));
    };

    let external_links = store.list_external_links(Some(&ticket.id))?;
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let node_map: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let mut linked_features = Vec::new();
    let mut linked_prototypes = Vec::new();
    let mut linked_ui_elements = Vec::new();
    let mut linked_symbols = Vec::new();

    for e in &edges {
        if e.kind == EdgeKind::TrackedBy && e.dst_id == ticket.id {
            if let Some(src) = node_map.get(e.src_id.as_str()) {
                let pref = node_to_product_ref(src, None);
                match src.kind {
                    NodeKind::Feature => linked_features.push(pref),
                    NodeKind::Prototype | NodeKind::DesignComponent => linked_prototypes.push(pref),
                    NodeKind::UiElement | NodeKind::UiSurface => linked_ui_elements.push(pref),
                    _ => linked_symbols.push(pref),
                }
            }
        } else if e.kind == EdgeKind::DesignedIn && e.src_id == ticket.id {
            if let Some(dst) = node_map.get(e.dst_id.as_str()) {
                linked_prototypes.push(node_to_product_ref(dst, None));
            }
        }
    }

    Ok(TicketContextResult {
        ticket,
        external_links,
        linked_features,
        linked_prototypes,
        linked_ui_elements,
        linked_symbols,
    })
}

/// Product coverage & feature-flag hygiene matrix.
pub fn feature_coverage(store: &GraphStore) -> Result<FeatureCoverageReport> {
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let features_raw: Vec<&Node> = nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Feature)
        .collect();
    let ui_els: Vec<&Node> = nodes
        .iter()
        .filter(|n| n.kind == NodeKind::UiElement)
        .collect();
    let flags: Vec<&Node> = nodes
        .iter()
        .filter(|n| n.kind == NodeKind::FeatureFlag)
        .collect();

    if features_raw.is_empty() && ui_els.is_empty() && flags.is_empty() {
        return Ok(FeatureCoverageReport {
            status: "layer_not_present".into(),
            features: Vec::new(),
            unmapped_ui_elements: Vec::new(),
            orphaned_feature_flags: Vec::new(),
        });
    }

    let node_map: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut mapped_ui: HashSet<&str> = HashSet::new();
    let mut used_flags: HashSet<&str> = HashSet::new();
    for e in &edges {
        if e.kind == EdgeKind::GatedBy {
            used_flags.insert(e.dst_id.as_str());
        }
        if e.kind == EdgeKind::ImplementsFeature {
            mapped_ui.insert(e.src_id.as_str());
        }
    }

    let mut entries = Vec::new();
    for f in features_raw {
        let mut members: HashSet<&str> = HashSet::new();
        let mut ui_cnt = 0usize;
        let mut code_cnt = 0usize;
        let mut proto_cnt = 0usize;
        let mut ticket_cnt = 0usize;
        let mut f_flags = Vec::new();

        for e in &edges {
            if e.dst_id == f.id && e.kind == EdgeKind::ImplementsFeature {
                members.insert(e.src_id.as_str());
                if let Some(n) = node_map.get(e.src_id.as_str()) {
                    if matches!(n.kind, NodeKind::UiElement | NodeKind::UiSurface) {
                        ui_cnt += 1;
                    } else {
                        code_cnt += 1;
                    }
                }
            } else if e.src_id == f.id {
                match e.kind {
                    EdgeKind::DesignedIn => proto_cnt += 1,
                    EdgeKind::TrackedBy => ticket_cnt += 1,
                    EdgeKind::GatedBy => {
                        if let Some(fl) = node_map.get(e.dst_id.as_str()) {
                            f_flags.push(fl.name.clone());
                        }
                    }
                    _ => {}
                }
            }
        }

        let unit_tests = edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Tests && members.contains(e.dst_id.as_str()))
            .count();
        let e2e_tests = edges
            .iter()
            .filter(|e| e.kind == EdgeKind::VerifiedByE2e && members.contains(e.dst_id.as_str()))
            .count();

        entries.push(FeatureCoverageEntry {
            feature_id: f.id.clone(),
            feature_name: f.name.clone(),
            code_symbols: code_cnt,
            ui_elements: ui_cnt,
            prototypes: proto_cnt,
            unit_tests,
            e2e_tests,
            tickets: ticket_cnt,
            flags: f_flags,
        });
    }

    let unmapped_ui_elements: Vec<String> = ui_els
        .iter()
        .filter(|u| !mapped_ui.contains(u.id.as_str()))
        .map(|u| format!("{} ({}:{})", u.name, u.file_path, u.start_line))
        .collect();

    let orphaned_feature_flags: Vec<String> = flags
        .iter()
        .filter(|fl| !used_flags.contains(fl.id.as_str()))
        .map(|fl| fl.name.clone())
        .collect();

    Ok(FeatureCoverageReport {
        status: "ok".into(),
        features: entries,
        unmapped_ui_elements,
        orphaned_feature_flags,
    })
}

fn node_to_product_ref(n: &Node, ext: Option<&ExternalLink>) -> ProductRef {
    let mut provider = String::new();
    let mut url = String::new();
    let mut status = String::new();

    if let Ok(m) = serde_json::from_str::<serde_json::Value>(&n.metrics_json) {
        if let Some(p) = m.get("provider").and_then(|v| v.as_str()) {
            provider = p.to_string();
        }
        if let Some(u) = m.get("url").and_then(|v| v.as_str()) {
            url = u.to_string();
        }
        if let Some(s) = m.get("status").and_then(|v| v.as_str()) {
            status = s.to_string();
        }
    }
    if let Some(e) = ext {
        if provider.is_empty() {
            provider = e.provider.clone();
        }
        if url.is_empty() {
            url = e.url.clone();
        }
        if status.is_empty() {
            status = e.status.clone();
        }
    }

    ProductRef {
        id: n.id.clone(),
        name: n.name.clone(),
        kind: n.kind.as_str().to_string(),
        provider,
        url,
        status,
    }
}

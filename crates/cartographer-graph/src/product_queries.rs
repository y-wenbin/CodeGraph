//! What the product layer says: `product_map`, `trace_ux`, `ticket_context` and `feature_coverage`.

use crate::answer::{by_file, AnswerReason, ListedSymbol};
use crate::product_context::{ExternalLinks, ProductRef};
use crate::targets::{code_first, in_scope, resolve_target, scope_without_match, ResolvedTarget, TargetMatch};
use crate::trace::{trace, FlowStep, Follow, Trace, TraceCoverage};
use anyhow::Result;
use cartographer_store::{Edge, EdgeKind, ExternalLink, GraphStore, Node, NodeKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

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
    /// Why nothing is shown
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<AnswerReason>,
    /// How many entries of each list are not in the scope that was asked for
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub outside_scope: BTreeMap<String, usize>,
    pub features: Vec<ProductMapFeature>,
    pub prototypes: Vec<ProductRef>,
    pub ui_surfaces: Vec<ProductRef>,
    pub tickets: Vec<ProductRef>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UxTraceResult {
    #[serde(rename = "match")]
    pub matched: TargetMatch,
    #[serde(flatten)]
    pub coverage: TraceCoverage,
    pub entry_id: String,
    pub entry_name: String,
    pub entry_kind: String,
    pub entry_location: String,
    pub linked_prototypes: Vec<ProductRef>,
    pub linked_features: Vec<ProductRef>,
    pub e2e_tests: Vec<ProductRef>,
    #[serde(serialize_with = "by_file")]
    pub steps: Vec<FlowStep>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TicketContextResult {
    #[serde(rename = "match")]
    pub matched: TargetMatch,
    pub ticket: Node,
    pub external_links: Vec<ExternalLink>,
    pub linked_features: Vec<ProductRef>,
    pub linked_prototypes: Vec<ProductRef>,
    pub linked_ui_elements: Vec<ProductRef>,
    #[serde(serialize_with = "by_file")]
    pub linked_symbols: Vec<ListedSymbol>,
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
/// What belongs to one feature.
#[derive(Default)]
struct FeatureLinks<'a> {
    designs: Vec<&'a Node>,
    tickets: Vec<&'a Node>,
    flags: Vec<String>,
    ui_elements: Vec<&'a Node>,
    code: Vec<&'a Node>,
}

fn links_by_feature<'a>(nodes: &HashMap<&str, &'a Node>, edges: &'a [Edge]) -> HashMap<&'a str, FeatureLinks<'a>> {
    let mut features: HashMap<&str, FeatureLinks> = HashMap::new();
    for e in edges {
        let (feature, other) =
            if e.kind == EdgeKind::ImplementsFeature { (&e.dst_id, &e.src_id) } else { (&e.src_id, &e.dst_id) };
        let Some(&other) = nodes.get(other.as_str()) else { continue };
        if !matches!(e.kind, EdgeKind::ImplementsFeature | EdgeKind::DesignedIn | EdgeKind::TrackedBy | EdgeKind::GatedBy) {
            continue;
        }
        let links = features.entry(feature).or_default();
        match e.kind {
            EdgeKind::DesignedIn => links.designs.push(other),
            EdgeKind::TrackedBy => links.tickets.push(other),
            EdgeKind::GatedBy => links.flags.push(other.name.clone()),
            _ if is_ui(other) => links.ui_elements.push(other),
            _ => links.code.push(other),
        }
    }
    features
}

fn is_ui(node: &Node) -> bool {
    matches!(node.kind, NodeKind::UiElement | NodeKind::UiSurface)
}

/// The features with their designs, controls, tickets and code. A scope covers what has it in its name, and what belongs to such a
/// feature: its designs, tickets and controls, and the screens that these are on.
pub fn product_map(store: &GraphStore, scope: Option<&str>) -> Result<ProductMapResult> {
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let external = ExternalLinks::load(store)?;
    let node_map: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let is_named = |n: &Node| in_scope(scope, &[&n.name, &n.id]);
    let is_shown_feature = |id: &str| node_map.get(id).is_some_and(|n| n.kind == NodeKind::Feature && is_named(n));
    let mut belongs: HashSet<&str> = HashSet::new();
    for e in &edges {
        match e.kind {
            EdgeKind::DesignedIn | EdgeKind::TrackedBy if is_shown_feature(&e.src_id) => belongs.insert(&e.dst_id),
            EdgeKind::ImplementsFeature if is_shown_feature(&e.dst_id) => belongs.insert(&e.src_id),
            _ => false,
        };
    }
    let screens = edges.iter().filter(|e| e.kind == EdgeKind::ContainsUi && belongs.contains(e.dst_id.as_str()));
    belongs.extend(screens.map(|e| e.src_id.as_str()).collect::<Vec<_>>());

    let mut outside_scope = BTreeMap::new();
    let mut in_scope_of = |list: &str, kinds: &[NodeKind]| -> Vec<&Node> {
        let all = nodes.iter().filter(|n| kinds.contains(&n.kind));
        let (inside, outside): (Vec<&Node>, Vec<&Node>) =
            all.partition(|n| is_named(n) || (n.kind != NodeKind::Feature && belongs.contains(n.id.as_str())));
        if !outside.is_empty() {
            outside_scope.insert(list.to_string(), outside.len());
        }
        inside
    };
    let as_refs = |nodes: Vec<&Node>| -> Vec<ProductRef> { nodes.into_iter().map(|n| external.product_ref(n)).collect() };
    let shown_features = in_scope_of("features", &[NodeKind::Feature]);
    let prototypes = as_refs(in_scope_of("prototypes", &[NodeKind::Prototype, NodeKind::DesignComponent]));
    let ui_surfaces = as_refs(in_scope_of("ui_surfaces", &[NodeKind::UiSurface]));
    let tickets = as_refs(in_scope_of("tickets", &[NodeKind::Ticket]));

    let mut links = links_by_feature(&node_map, &edges);
    let features: Vec<ProductMapFeature> = shown_features
        .into_iter()
        .map(|f| {
            let FeatureLinks { designs, tickets, flags, ui_elements, code } = links.remove(f.id.as_str()).unwrap_or_default();
            ProductMapFeature {
                id: f.id.clone(),
                name: f.name.clone(),
                // Where `product.yaml` puts the description
                summary: f.docstring.clone(),
                prototypes: as_refs(designs),
                ui_elements: as_refs(ui_elements),
                tickets: as_refs(tickets),
                flags,
                code_node_count: code.len(),
            }
        })
        .collect();

    let is_empty = features.is_empty() && prototypes.is_empty() && ui_surfaces.is_empty() && tickets.is_empty();
    let mut reasons = Vec::new();
    let status = match scope {
        _ if is_empty && outside_scope.is_empty() => "layer_not_present",
        Some(scope) if is_empty => {
            let known: Vec<&str> =
                nodes.iter().filter(|n| n.kind == NodeKind::Feature).map(|n| n.name.as_str()).collect();
            reasons.push(scope_without_match(scope, "feature", &known));
            "not_found"
        }
        _ => "ok",
    };

    Ok(ProductMapResult {
        status: status.into(),
        reasons,
        outside_scope,
        features,
        prototypes,
        ui_surfaces,
        tickets,
    })
}

fn screen_or_design_first(kind: &NodeKind) -> Option<u8> {
    match kind {
        NodeKind::UiElement => Some(0),
        NodeKind::UiSurface => Some(1),
        NodeKind::Prototype => Some(2),
        other => code_first(other).map(|rank| rank + 3),
    }
}

/// From a design or a control through handler, route and backend to the tables and events.
pub fn trace_ux(store: &GraphStore, query: &str, max_depth: usize) -> Result<UxTraceResult> {
    let ResolvedTarget { node: entry, matched } = resolve_target(store, query, screen_or_design_first)?;
    let external = ExternalLinks::load(store)?;
    let from_entry = store.neighbors_out(&entry.id)?;
    // A design can also be linked in a comment that belongs to the file or to another symbol there
    let file_nodes = store.list_nodes_in_file(&entry.file_path)?;
    let in_file: HashSet<&str> = file_nodes.iter().map(|n| n.id.as_str()).collect();
    let mut designs = store.list_edges_by_kind(&EdgeKind::DesignedIn)?;
    designs.retain(|e| in_file.contains(e.src_id.as_str()));
    let own = |kind: EdgeKind| from_entry.iter().filter(move |e| e.kind == kind).map(|e| &e.dst_id);
    let mut seen = HashSet::new();
    let designs = own(EdgeKind::DesignedIn).chain(designs.iter().map(|e| &e.dst_id)).filter(|id| seen.insert(*id));
    let linked_prototypes = nodes_in_order(store, designs)?.iter().map(|n| external.product_ref(n)).collect();
    let linked_features =
        nodes_in_order(store, own(EdgeKind::ImplementsFeature))?.iter().map(|n| external.product_ref(n)).collect();
    let into_entry = store.neighbors_in(&entry.id)?;
    let tests = into_entry.iter().filter(|e| e.kind == EdgeKind::VerifiedByE2e).map(|e| &e.src_id);
    let e2e_tests = nodes_in_order(store, tests)?.iter().map(ProductRef::new).collect();

    const FOLLOW: Follow = Follow {
        kinds: &[
            EdgeKind::ContainsUi,
            EdgeKind::Triggers,
            EdgeKind::Calls,
            EdgeKind::CallsRoute,
            EdgeKind::ReadsTable,
            EdgeKind::WritesTable,
            EdgeKind::PublishesEvent,
            EdgeKind::SubscribesEvent,
        ],
        implementations: true,
        shared_helpers: true,
    };
    let Trace { steps, coverage, .. } = trace(store, &entry, max_depth, &FOLLOW)?;

    Ok(UxTraceResult {
        matched,
        coverage,
        entry_location: entry.location(),
        entry_id: entry.id,
        entry_name: entry.name,
        entry_kind: entry.kind.as_str().to_string(),
        linked_prototypes,
        linked_features,
        e2e_tests,
        steps,
    })
}

fn nodes_in_order<'a>(store: &GraphStore, ids: impl Iterator<Item = &'a String>) -> Result<Vec<Node>> {
    let ids: Vec<&String> = ids.collect();
    let nodes = store.get_nodes_by_ids(ids.iter().copied().collect::<HashSet<_>>())?;
    Ok(ids.into_iter().filter_map(|id| nodes.get(id).cloned()).collect())
}

/// Resolves a ticket key (`ENG-142`, `LARK-88`, `GH-19`), or words that only one ticket has.
pub fn ticket_context(store: &GraphStore, query: &str) -> Result<TicketContextResult> {
    let ResolvedTarget { node: ticket, matched } =
        resolve_target(store, query, |kind| (*kind == NodeKind::Ticket).then_some(0))?;

    let external_links = store.list_external_links(Some(&ticket.id))?;
    let mut linked_features = Vec::new();
    let mut linked_prototypes = Vec::new();
    let mut linked_ui_elements = Vec::new();
    let mut linked_symbols = Vec::new();

    let tracked = store.neighbors_in(&ticket.id)?;
    let mut seen = HashSet::new();
    let tracked = tracked.iter().filter(|e| e.kind == EdgeKind::TrackedBy).map(|e| &e.src_id).filter(|id| seen.insert(*id));
    for node in nodes_in_order(store, tracked)? {
        let list = match node.kind {
            NodeKind::Feature => &mut linked_features,
            NodeKind::Prototype | NodeKind::DesignComponent => &mut linked_prototypes,
            _ if is_ui(&node) => &mut linked_ui_elements,
            _ => {
                linked_symbols.push(ListedSymbol::from(&node));
                continue;
            }
        };
        list.push(ProductRef::new(&node));
    }
    let designs = store.neighbors_out(&ticket.id)?;
    let designs = designs.iter().filter(|e| e.kind == EdgeKind::DesignedIn).map(|e| &e.dst_id);
    linked_prototypes.extend(nodes_in_order(store, designs)?.iter().map(ProductRef::new));

    Ok(TicketContextResult {
        matched,
        ticket,
        external_links,
        linked_features,
        linked_prototypes,
        linked_ui_elements,
        linked_symbols,
    })
}

/// How each feature is built, designed and tested, and which controls and flags no feature has.
pub fn feature_coverage(store: &GraphStore) -> Result<FeatureCoverageReport> {
    Ok(coverage_of(&store.list_nodes()?, &store.list_edges()?))
}

pub(crate) fn coverage_of(nodes: &[Node], edges: &[Edge]) -> FeatureCoverageReport {
    let of_kind = |kind: NodeKind| nodes.iter().filter(move |n| n.kind == kind);
    if !nodes.iter().any(|n| matches!(n.kind, NodeKind::Feature | NodeKind::UiElement | NodeKind::FeatureFlag)) {
        return FeatureCoverageReport {
            status: "layer_not_present".into(),
            features: Vec::new(),
            unmapped_ui_elements: Vec::new(),
            orphaned_feature_flags: Vec::new(),
        };
    }

    let mut mapped: HashSet<&str> = HashSet::new();
    let mut used_flags: HashSet<&str> = HashSet::new();
    let mut unit_tests: HashMap<&str, usize> = HashMap::new();
    let mut e2e_tests: HashMap<&str, usize> = HashMap::new();
    for e in edges {
        match e.kind {
            EdgeKind::GatedBy => {
                used_flags.insert(&e.dst_id);
            }
            EdgeKind::ImplementsFeature => {
                mapped.insert(&e.src_id);
            }
            EdgeKind::Tests => *unit_tests.entry(&e.dst_id).or_default() += 1,
            EdgeKind::VerifiedByE2e => *e2e_tests.entry(&e.dst_id).or_default() += 1,
            _ => {}
        }
    }

    let node_map: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut links = links_by_feature(&node_map, edges);
    let features = of_kind(NodeKind::Feature)
        .map(|f| {
            let links = links.remove(f.id.as_str()).unwrap_or_default();
            let members: HashSet<&str> = links.ui_elements.iter().chain(&links.code).map(|n| n.id.as_str()).collect();
            let sum = |tests: &HashMap<&str, usize>| members.iter().filter_map(|id| tests.get(id)).sum();
            FeatureCoverageEntry {
                feature_id: f.id.clone(),
                feature_name: f.name.clone(),
                code_symbols: links.code.len(),
                ui_elements: links.ui_elements.len(),
                prototypes: links.designs.len(),
                unit_tests: sum(&unit_tests),
                e2e_tests: sum(&e2e_tests),
                tickets: links.tickets.len(),
                flags: links.flags,
            }
        })
        .collect();

    FeatureCoverageReport {
        status: "ok".into(),
        features,
        unmapped_ui_elements: of_kind(NodeKind::UiElement)
            .filter(|n| !mapped.contains(n.id.as_str()))
            .map(|n| format!("{} ({})", n.name, n.location()))
            .collect(),
        orphaned_feature_flags: of_kind(NodeKind::FeatureFlag)
            .filter(|n| !used_flags.contains(n.id.as_str()))
            .map(|n| n.name.clone())
            .collect(),
    }
}

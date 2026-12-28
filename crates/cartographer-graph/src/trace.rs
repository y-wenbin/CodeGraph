//! Follows what a symbol runs, for `trace_flow`, `trace_ux` and `sequence_trace`.

use crate::answer::{by_file, short_names, AnswerReason, AnswerStatus, ListedSymbol};
use crate::cluster::node_is_hub;
use crate::targets::{code_first, resolve_target, ResolvedTarget, TargetMatch};
use anyhow::Result;
use cartographer_store::{Edge, EdgeKind, GraphStore, Node, NodeKind};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};

const MAX_HELPER_EXAMPLES: usize = 10;

/// A link to a symbol
#[derive(Debug, Clone, Serialize)]
pub struct FlowStep {
    #[serde(flatten)]
    pub symbol: ListedSymbol,
    pub depth: usize,
    #[serde(skip)]
    pub from_id: String,
    /// The name of the entry or of another step's symbol, or its id if several there have that name
    pub from: String,
    pub edge_kind: String,
    pub provenance: String,
}

impl AsRef<ListedSymbol> for FlowStep {
    fn as_ref(&self) -> &ListedSymbol {
        &self.symbol
    }
}

/// What a trace has not followed.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TraceCoverage {
    pub status: AnswerStatus,
    /// Why the status is `partial`
    pub reasons: Vec<AnswerReason>,
    /// Widely used functions on the way, such as a logger. The trace has neither them nor what they lead to.
    pub skipped_helpers: usize,
    /// The nearest of them
    #[serde(skip_serializing_if = "Vec::is_empty", serialize_with = "by_file")]
    pub skipped_helper_examples: Vec<ListedSymbol>,
}

impl TraceCoverage {
    pub(crate) fn add_reason(&mut self, reason: AnswerReason) {
        self.reasons.push(reason);
        self.status = AnswerStatus::Partial;
    }
}

pub(crate) struct Trace {
    /// Nearest first
    pub steps: Vec<FlowStep>,
    pub coverage: TraceCoverage,
    /// The entry and everything the steps lead to
    pub nodes: HashMap<String, Node>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceFlowResult {
    #[serde(rename = "match")]
    pub matched: TargetMatch,
    #[serde(flatten)]
    pub coverage: TraceCoverage,
    pub entry_id: String,
    pub entry_name: String,
    pub entry_location: String,
    #[serde(serialize_with = "by_file")]
    pub steps: Vec<FlowStep>,
}

/// What runs after a symbol or an HTTP route, down to tables and events.
pub fn trace_flow(store: &GraphStore, entry_query: &str, max_depth: usize) -> Result<TraceFlowResult> {
    const FOLLOW: Follow = Follow {
        kinds: &[
            EdgeKind::Calls,
            EdgeKind::ExposesRoute,
            EdgeKind::CallsRoute,
            EdgeKind::ReadsTable,
            EdgeKind::WritesTable,
            EdgeKind::PublishesEvent,
            EdgeKind::SubscribesEvent,
        ],
        implementations: false,
        shared_helpers: false,
    };
    let ResolvedTarget { node: entry, matched } = resolve_target(store, entry_query, code_first)?;
    let Trace { steps, coverage, .. } = trace(store, &entry, max_depth, &FOLLOW)?;
    Ok(TraceFlowResult {
        matched,
        coverage,
        entry_location: entry.location(),
        entry_id: entry.id,
        entry_name: entry.name,
        steps,
    })
}

/// Which links a trace follows, besides those from a route to its handlers and from a class to its constructors.
pub(crate) struct Follow {
    pub kinds: &'static [EdgeKind],
    /// From a design that is the entry to what implements it
    pub implementations: bool,
    pub shared_helpers: bool,
}

/// A table, event or route is where a flow ends or crosses a boundary, however many symbols use it.
fn is_shared_helper(node: &Node) -> bool {
    !matches!(node.kind, NodeKind::Table | NodeKind::Event | NodeKind::Route) && node_is_hub(node)
}

pub(crate) fn trace(store: &GraphStore, entry: &Node, max_depth: usize, follow: &Follow) -> Result<Trace> {
    let mut nodes = HashMap::from([(entry.id.clone(), entry.clone())]);
    let mut steps = Vec::new();
    let mut helpers: Vec<ListedSymbol> = Vec::new();
    let mut skipped: HashSet<String> = HashSet::new();
    let mut visited = HashSet::from([entry.id.clone()]);
    // Links between a route or a design and its code, which can be followed from both ends, by the end they
    // were followed from. The way back is no step of its own.
    let mut followed_from: HashMap<(String, String, EdgeKind), String> = HashMap::new();
    let mut frontier = vec![entry.id.clone()];
    let mut depth_limited = false;

    // One level more than is shown, to know whether something follows
    for depth in 0..=max_depth {
        let mut links: Vec<(&String, String, &str, &str)> = Vec::new();
        let mut is_way_back = |from: &String, e: &Edge| {
            let link = (e.src_id.clone(), e.dst_id.clone(), e.kind.clone());
            matches!(e.kind, EdgeKind::ExposesRoute | EdgeKind::DesignedIn)
                && followed_from.entry(link).or_insert_with(|| from.clone()) != from
        };
        for from in &frontier {
            for e in store.neighbors_out(from)? {
                if follow.kinds.contains(&e.kind) && !is_way_back(from, &e) {
                    links.push((from, e.dst_id, e.kind.as_str(), e.provenance.as_str()));
                }
            }
            let kind = &nodes[from].kind;
            // Code that makes an object names only the class
            if matches!(kind, NodeKind::Class | NodeKind::Struct | NodeKind::Enum) {
                let constructors = store.constructors_of(from)?;
                links.extend(constructors.into_iter().map(|e| (from, e.dst_id, "CONSTRUCTED_BY", e.provenance.as_str())));
            }
            let is_design = follow.implementations && depth == 0;
            if *kind != NodeKind::Route && !is_design {
                continue;
            }
            for e in store.neighbors_in(from)? {
                let relation = match e.kind {
                    EdgeKind::ExposesRoute => "HANDLED_BY",
                    EdgeKind::DesignedIn if is_design => "IMPLEMENTED_BY",
                    _ => continue,
                };
                if is_way_back(from, &e) {
                    continue;
                }
                links.push((from, e.src_id, relation, e.provenance.as_str()));
            }
        }
        let missing: BTreeSet<&String> = links.iter().map(|(_, to, ..)| to).filter(|id| !nodes.contains_key(*id)).collect();
        nodes.extend(store.get_nodes_by_ids(missing)?);

        let mut next = Vec::new();
        for (from, to, edge_kind, provenance) in links {
            let Some(node) = nodes.get(&to) else { continue };
            if !follow.shared_helpers && is_shared_helper(node) {
                if skipped.insert(to) {
                    helpers.push(node.into());
                }
                continue;
            }
            if depth == max_depth {
                depth_limited = true;
                continue;
            }
            steps.push(FlowStep {
                symbol: node.into(),
                depth: depth + 1,
                from_id: from.clone(),
                from: String::new(),
                edge_kind: edge_kind.to_string(),
                provenance: provenance.to_string(),
            });
            if visited.insert(to.clone()) {
                next.push(to);
            }
        }
        frontier = next;
        if frontier.is_empty() {
            break;
        }
    }

    let ends = steps.iter().map(|step| &step.symbol.node_id).chain([&entry.id]).filter_map(|id| nodes.get(id));
    let names: HashMap<String, String> = short_names(ends).into_iter().map(|(id, name)| (id.into(), name.into())).collect();
    for step in &mut steps {
        step.from.clone_from(&names[&step.from_id]);
    }

    let mut coverage = TraceCoverage { skipped_helpers: helpers.len(), ..Default::default() };
    if depth_limited {
        coverage.add_reason(AnswerReason::new("depth_limit_reached", format!("More steps lie beyond depth {max_depth}.")));
    }
    if !helpers.is_empty() {
        let message = format!(
            "Widely used functions on the way are left out, with what they lead to: {}. Start a trace at one of them to see that.",
            helpers.len()
        );
        coverage.add_reason(AnswerReason::new("shared_helpers_skipped", message));
        helpers.truncate(MAX_HELPER_EXAMPLES);
    }
    coverage.skipped_helper_examples = helpers;
    Ok(Trace { steps, coverage, nodes })
}

//! `sequence_trace`: a trace as the messages of a sequence diagram.

use crate::answer::{by_file, short_names, Caps, LeftOut, ListedSymbol};
use crate::targets::{code_first, resolve_target, ResolvedTarget, TargetMatch};
use crate::trace::{trace, Follow, Trace, TraceCoverage};
use anyhow::Result;
use cartographer_store::{EdgeKind, GraphStore, Node, NodeKind};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Serialize)]
pub struct SequenceLifeline {
    pub id: String,
    pub label: String,
    pub order: usize,
}

/// What sends or receives a message, on the lifeline that has this id
#[derive(Debug, Clone, Serialize)]
pub struct SequenceParticipant {
    #[serde(flatten)]
    pub symbol: ListedSymbol,
    pub lifeline: String,
}

impl AsRef<ListedSymbol> for SequenceParticipant {
    fn as_ref(&self) -> &ListedSymbol {
        &self.symbol
    }
}

/// `from` and `to` are names of participants, or the ids of those that share a name with another one.
#[derive(Debug, Clone, Serialize)]
pub struct SequenceMessage {
    pub step: usize,
    pub depth: usize,
    pub from: String,
    pub to: String,
    pub edge_kind: String,
    pub provenance: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SequenceTraceResult {
    #[serde(rename = "match")]
    pub matched: TargetMatch,
    #[serde(flatten)]
    pub coverage: TraceCoverage,
    pub totals: BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_out: Option<LeftOut>,
    pub entry_id: String,
    pub entry_name: String,
    pub entry_kind: String,
    pub entry_location: String,
    pub lifelines: Vec<SequenceLifeline>,
    #[serde(serialize_with = "by_file")]
    pub participants: Vec<SequenceParticipant>,
    /// In the order in which they are sent
    pub messages: Vec<SequenceMessage>,
}

fn lifeline_of(n: &Node) -> SequenceLifeline {
    let (id, label, order) = match n.kind {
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
    };
    SequenceLifeline { id: id.to_string(), label: label.to_string(), order }
}

/// A name is often shared by a control, its screen, a route and code; the trace starts at the user's side.
fn screen_first(kind: &NodeKind) -> Option<u8> {
    match kind {
        NodeKind::UiElement => Some(0),
        NodeKind::UiSurface => Some(1),
        NodeKind::Route => Some(2),
        other => code_first(other).map(|rank| rank + 3),
    }
}

/// More than anyone reads in a diagram
const MAX_MESSAGES: usize = 120;

/// The messages between design, screen, route, service and data that start at a control, a route or a symbol.
pub fn sequence_trace(store: &GraphStore, entry_query: &str, max_depth: usize) -> Result<SequenceTraceResult> {
    const FOLLOW: Follow = Follow {
        kinds: &[
            EdgeKind::ContainsUi,
            EdgeKind::Triggers,
            EdgeKind::Calls,
            EdgeKind::ExposesRoute,
            EdgeKind::CallsRoute,
            EdgeKind::ReadsTable,
            EdgeKind::WritesTable,
            EdgeKind::PublishesEvent,
            EdgeKind::SubscribesEvent,
        ],
        implementations: true,
        shared_helpers: false,
    };
    let ResolvedTarget { node: entry, matched } = resolve_target(store, entry_query, screen_first)?;
    let Trace { mut steps, mut coverage, nodes } = trace(store, &entry, max_depth, &FOLLOW)?;
    let mut caps = Caps::default();
    caps.cap("messages", &mut steps, MAX_MESSAGES);
    if let Some(reason) = caps.reason() {
        coverage.add_reason(reason);
    }

    let mut lifelines = BTreeMap::new();
    let mut participants = Vec::new();
    let mut seen = HashSet::new();
    for id in [&entry.id].into_iter().chain(steps.iter().map(|step| &step.symbol.node_id)).filter(|id| seen.insert(*id)) {
        let node = &nodes[id];
        let lifeline = lifeline_of(node);
        participants.push(SequenceParticipant { symbol: node.into(), lifeline: lifeline.id.clone() });
        lifelines.entry(lifeline.order).or_insert(lifeline);
    }
    let names = short_names(participants.iter().map(|p| &nodes[&p.symbol.node_id]));
    let messages = steps
        .iter()
        .enumerate()
        .map(|(i, step)| SequenceMessage {
            step: i + 1,
            depth: step.depth,
            from: names[step.from_id.as_str()].to_string(),
            to: names[step.symbol.node_id.as_str()].to_string(),
            edge_kind: step.edge_kind.clone(),
            provenance: step.provenance.clone(),
        })
        .collect();

    Ok(SequenceTraceResult {
        matched,
        coverage,
        totals: caps.totals.clone(),
        left_out: caps.left_out("Use a lower `max_depth`, or start another trace at the last message shown."),
        entry_kind: entry.kind.as_str().to_string(),
        entry_location: entry.location(),
        entry_id: entry.id,
        entry_name: entry.name,
        lifelines: lifelines.into_values().collect(),
        participants,
        messages,
    })
}

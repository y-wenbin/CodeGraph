//! What the graph says about each symbol in one line, made without a language model.

use crate::cluster::{detect_utility_hubs, metrics_of};
use anyhow::Result;
use cartographer_store::{Edge, EdgeKind, GraphStore, Node, NodeKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Raise this when the same links would give a different summary
const SUMMARY_RULES: &str = "rules:2";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryReport {
    pub total_nodes: usize,
    pub summaries_generated: usize,
    pub summaries_cached: usize,
}

/// Stores the role and link counts of every node in `metrics_json`, and in `summary` the contracts,
/// routes, tables, events, designs and features it is linked to. A node without any has no summary:
/// its name and counts would only look like a description. Unchanged nodes are skipped on re-runs.
pub fn generate_deterministic_summaries(store: &mut GraphStore) -> Result<SummaryReport> {
    let nodes = store.list_nodes()?;
    let edges = store.list_edges()?;
    let utility_hubs = detect_utility_hubs(&nodes, &edges);
    let node_names: HashMap<&str, &str> = nodes
        .iter()
        .map(|n| (n.id.as_str(), n.name.as_str()))
        .collect();

    let mut out_by_node: HashMap<&str, Vec<&Edge>> = HashMap::new();
    let mut in_by_node: HashMap<&str, Vec<&Edge>> = HashMap::new();
    for e in &edges {
        if e.kind.dependent().is_none() {
            continue;
        }
        out_by_node.entry(e.src_id.as_str()).or_default().push(e);
        in_by_node.entry(e.dst_id.as_str()).or_default().push(e);
    }

    let mut updates: Vec<(String, String, String)> = Vec::new();
    let mut summaries_cached = 0usize;

    for n in &nodes {
        let out_e = out_by_node.get(n.id.as_str()).map_or(&[][..], Vec::as_slice);
        let in_e = in_by_node.get(n.id.as_str()).map_or(&[][..], Vec::as_slice);

        let fan_in = in_e.len();
        let fan_out = out_e.len();
        let test_count = in_e.iter().filter(|e| e.kind == EdgeKind::Tests).count();
        let is_hub = utility_hubs.contains(&n.id);

        let fingerprint = compute_node_fingerprint(n, out_e, in_e, is_hub, &node_names);

        // `metrics_json` also holds UI, design and ticket data and `is_hub`
        let mut obj = metrics_of(n);
        if obj.get("summary_fp").and_then(|v| v.as_str()) == Some(fingerprint.as_str()) {
            summaries_cached += 1;
            continue;
        }
        let role = classify_role(n, fan_in, fan_out, is_hub);
        // Someone wrote these
        let is_authored = matches!(n.kind, NodeKind::Concept | NodeKind::Requirement);
        let summary = if is_authored { n.summary.clone() } else { summarize_links(out_e, &node_names) };

        obj.insert("role".to_string(), serde_json::json!(role));
        obj.insert("fan_in".to_string(), serde_json::json!(fan_in));
        obj.insert("fan_out".to_string(), serde_json::json!(fan_out));
        obj.insert(
            "test_coverage_count".to_string(),
            serde_json::json!(test_count),
        );
        obj.insert("is_hub".to_string(), serde_json::json!(is_hub));
        obj.insert("is_utility_hub".to_string(), serde_json::json!(is_hub));
        obj.insert("summary_fp".to_string(), serde_json::json!(fingerprint));
        let metrics = serde_json::Value::Object(obj).to_string();

        updates.push((n.id.clone(), summary, metrics));
    }

    let generated = updates.len();
    if !updates.is_empty() {
        store.update_node_summaries(&updates)?;
    }

    Ok(SummaryReport {
        total_nodes: nodes.len(),
        summaries_generated: generated,
        summaries_cached,
    })
}

fn classify_role(n: &Node, fan_in: usize, fan_out: usize, is_hub: bool) -> &'static str {
    match n.kind {
        NodeKind::Feature => "product_feature",
        NodeKind::Prototype => "design_prototype",
        NodeKind::DesignComponent => "design_component",
        NodeKind::UiSurface => "ui_surface",
        NodeKind::UiElement => "ui_element",
        NodeKind::Ticket => "ticket",
        NodeKind::FeatureFlag => "feature_flag",
        NodeKind::Requirement => "requirement",
        NodeKind::Route => "http_route",
        NodeKind::Table => "db_table",
        NodeKind::Event => "event_channel",
        NodeKind::Test => "test_case",
        NodeKind::File => "source_file",
        _ if is_hub => "utility_hub",
        _ if fan_in == 0 && fan_out > 0 => "entry_point",
        _ if fan_in >= 4 => "core_abstraction",
        _ if fan_out == 0 => "leaf_symbol",
        _ => "internal_symbol",
    }
}

fn summarize_links(out_e: &[&Edge], node_names: &HashMap<&str, &str>) -> String {
    let mut parts: Vec<String> = Vec::new();

    let contracts: Vec<String> = out_e
        .iter()
        .filter(|e| matches!(e.kind, EdgeKind::Implements | EdgeKind::Extends))
        .map(|e| {
            let target = node_names.get(e.dst_id.as_str()).copied().unwrap_or(&e.dst_id);
            let verb = if e.kind == EdgeKind::Implements {
                "implements"
            } else {
                "extends"
            };
            format!("{verb} {target}")
        })
        .take(2)
        .collect();
    if !contracts.is_empty() {
        parts.push(contracts.join(", "));
    }

    let boundaries: Vec<String> = out_e
        .iter()
        .filter(|e| {
            matches!(
                e.kind,
                EdgeKind::ExposesRoute
                    | EdgeKind::CallsRoute
                    | EdgeKind::ReadsTable
                    | EdgeKind::WritesTable
                    | EdgeKind::PublishesEvent
                    | EdgeKind::SubscribesEvent
                    | EdgeKind::Triggers
                    | EdgeKind::DesignedIn
                    | EdgeKind::ImplementsFeature
                    | EdgeKind::GatedBy
            )
        })
        .map(|e| {
            let target = node_names.get(e.dst_id.as_str()).copied().unwrap_or(&e.dst_id);
            format!("{} {}", e.kind.as_str().to_ascii_lowercase().replace('_', " "), target)
        })
        .take(4)
        .collect();
    if !boundaries.is_empty() {
        parts.push(boundaries.join("; "));
    }

    parts.join(" | ")
}

fn compute_node_fingerprint(
    n: &Node,
    out_e: &[&Edge],
    in_e: &[&Edge],
    is_hub: bool,
    node_names: &HashMap<&str, &str>,
) -> String {
    let mut sigs: Vec<String> = Vec::with_capacity(out_e.len() + in_e.len() + 4);
    sigs.push(SUMMARY_RULES.to_string());
    sigs.push(n.content_hash.clone());
    sigs.push(n.docstring.clone());
    sigs.push(is_hub.to_string());
    for e in out_e {
        // The summary shows the name, which can change while the id stays
        let name = node_names.get(e.dst_id.as_str()).copied().unwrap_or_default();
        sigs.push(format!("O:{}:{}:{name}:{}", e.kind.as_str(), e.dst_id, e.provenance.as_str()));
    }
    for e in in_e {
        sigs.push(format!("I:{}:{}:{}", e.kind.as_str(), e.src_id, e.provenance.as_str()));
    }
    sigs.sort();
    // The separator keeps `ab`, `c` apart from `a`, `bc`
    format!("{:016x}", fnv1a(sigs.iter().flat_map(|sig| sig.bytes().chain([0xff]))))
}

/// FNV-1a. Its values are stored, so they have to stay the same across Rust versions, unlike those of `DefaultHasher`.
pub(crate) fn fnv1a(bytes: impl Iterator<Item = u8>) -> u64 {
    bytes.fold(0xcbf29ce484222325, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x100000001b3))
}

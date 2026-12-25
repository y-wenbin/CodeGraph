use crate::cluster::detect_utility_hubs;
use anyhow::Result;
use codegraph_store::{Edge, EdgeKind, GraphStore, Node, NodeKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryReport {
    pub total_nodes: usize,
    pub summaries_generated: usize,
    pub summaries_cached: usize,
}

/// Generates 100% deterministic, zero-LLM architectural summaries for every node,
/// cached by structural + content fingerprint so unchanged nodes are skipped on re-runs.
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
        if e.kind == EdgeKind::Contains {
            continue;
        }
        out_by_node.entry(e.src_id.as_str()).or_default().push(e);
        in_by_node.entry(e.dst_id.as_str()).or_default().push(e);
    }

    let mut updates: Vec<(String, String, String)> = Vec::new();
    let mut summaries_cached = 0usize;

    for n in &nodes {
        let out_e = out_by_node.get(n.id.as_str()).map(|v| v.as_slice()).unwrap_or(&[]);
        let in_e = in_by_node.get(n.id.as_str()).map(|v| v.as_slice()).unwrap_or(&[]);

        let fan_in = in_e.len();
        let fan_out = out_e.len();
        let test_count = in_e.iter().filter(|e| e.kind == EdgeKind::Tests).count();
        let is_hub = utility_hubs.contains(&n.id);

        // Compute deterministic fingerprint of content + structural neighborhood
        let fingerprint = compute_node_fingerprint(n, out_e, in_e, is_hub);

        // Check existing metrics_json for cache hit
        if !n.summary.is_empty() {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&n.metrics_json) {
                if val.get("summary_fp").and_then(|v| v.as_str()) == Some(fingerprint.as_str()) {
                    summaries_cached += 1;
                    continue;
                }
            }
        }

        let role = classify_role(n, fan_in, fan_out, is_hub);
        let summary = synthesize_summary(n, role, out_e, in_e, test_count, &node_names);

        // Merge into existing metrics_json so UI/design/ticket metadata and `is_hub` are preserved.
        let mut obj = serde_json::from_str::<serde_json::Value>(&n.metrics_json)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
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

fn synthesize_summary(
    n: &Node,
    role: &str,
    out_e: &[&Edge],
    in_e: &[&Edge],
    test_count: usize,
    node_names: &HashMap<&str, &str>,
) -> String {
    let mut parts: Vec<String> = Vec::new();

    // 1. Lead with role + kind + docstring first sentence (if present)
    let doc_lead = n
        .docstring
        .split('.')
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(doc) = doc_lead {
        parts.push(format!("[{role}] {} `{}` — {doc}", n.kind.as_str(), n.name));
    } else {
        parts.push(format!("[{role}] {} `{}`", n.kind.as_str(), n.name));
    }

    // 2. Heritage contracts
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

    // 3. Framework & Product boundaries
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

    // 4. Connectivity & test coverage
    let callers = in_e
        .iter()
        .filter(|e| matches!(e.kind, EdgeKind::Calls | EdgeKind::Imports))
        .count();
    let callees = out_e
        .iter()
        .filter(|e| matches!(e.kind, EdgeKind::Calls))
        .count();
    let mut stats_bits = Vec::new();
    if callers > 0 {
        stats_bits.push(format!("used by {callers}"));
    }
    if callees > 0 {
        stats_bits.push(format!("calls {callees}"));
    }
    if test_count > 0 {
        stats_bits.push(format!("covered by {test_count} test(s)"));
    }
    if !stats_bits.is_empty() {
        parts.push(stats_bits.join(", "));
    }

    parts.join(" | ")
}

fn compute_node_fingerprint(n: &Node, out_e: &[&Edge], in_e: &[&Edge], is_hub: bool) -> String {
    let mut sigs: Vec<String> = Vec::with_capacity(out_e.len() + in_e.len() + 4);
    sigs.push(n.content_hash.clone());
    sigs.push(n.docstring.clone());
    sigs.push(is_hub.to_string());
    for e in out_e {
        sigs.push(format!("O:{}:{}:{}", e.kind.as_str(), e.dst_id, e.provenance.as_str()));
    }
    for e in in_e {
        sigs.push(format!("I:{}:{}:{}", e.kind.as_str(), e.src_id, e.provenance.as_str()));
    }
    sigs.sort();
    // Deterministic FNV-1a 64-bit hash (zero extra crate dependency needed)
    let mut h: u64 = 0xcbf29ce484222325;
    for s in sigs {
        for b in s.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

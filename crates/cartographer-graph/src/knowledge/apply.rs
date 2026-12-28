//! Brings the notes of `.cartographer/knowledge.yaml` up to date with the code, and into the graph.

use super::anchor::{anchored_node, refresh_anchor, Stale};
use super::{
    load_knowledge_manifest, save_knowledge_manifest, AgentConcept, AgentLink, KnowledgeApplyReport, KnowledgeManifest,
};
use crate::project_files::lock_project_files;
use anyhow::Result;
use cartographer_store::{Edge, EdgeKind, GraphStore, Node, NodeKind, Provenance};
use serde_json::json;
use std::collections::HashSet;
use std::path::Path;

/// Starts the text of a stale concept, so that every tool that shows the concept also shows the doubt.
const STALE_MARK: &str = "[STALE: do not rely on this] ";
const UNREVIEWED_CONFIDENCE: f64 = 0.78;
const STALE_CONFIDENCE: f64 = 0.35;

/// Marks the notes whose code changed or is gone as stale, and gives the graph the notes of the file.
pub fn apply_knowledge_manifest(
    repo_root: &Path,
    store: &mut GraphStore,
) -> Result<KnowledgeApplyReport> {
    // Empty without a file, so that deleting `knowledge.yaml` removes what it added
    let mut manifest = load_knowledge_manifest(repo_root)?;
    let (report, is_changed) = refresh_notes(repo_root, store, &mut manifest)?;
    if is_changed {
        // Others may have written since it was read
        let _lock = lock_project_files(repo_root)?;
        return save_and_apply(repo_root, store, &mut load_knowledge_manifest(repo_root)?);
    }
    add_to_graph(store, &manifest)?;
    Ok(report)
}

/// The caller holds the lock since it read the manifest.
pub(super) fn save_and_apply(
    repo_root: &Path,
    store: &mut GraphStore,
    manifest: &mut KnowledgeManifest,
) -> Result<KnowledgeApplyReport> {
    let (report, _) = refresh_notes(repo_root, store, manifest)?;
    save_knowledge_manifest(repo_root, manifest)?;
    add_to_graph(store, manifest)?;
    Ok(report)
}

/// Compares every note with the code it is about. The flag tells whether that changed any.
fn refresh_notes(
    repo_root: &Path,
    store: &GraphStore,
    manifest: &mut KnowledgeManifest,
) -> Result<(KnowledgeApplyReport, bool)> {
    let mut is_changed = false;
    let mut report = KnowledgeApplyReport {
        concepts_total: manifest.concepts.len(),
        links_total: manifest.links.len(),
        ..Default::default()
    };

    for c in &mut manifest.concepts {
        let before = c.clone();
        let stale =
            refresh_anchor(repo_root, store, &c.source_file, &mut c.line, &c.verified_commit, &mut c.anchor)?;
        c.stale = stale.is_some();
        c.stale_reason = report.count_stale(stale);
        is_changed |= *c != before;
        report.stale_concepts += usize::from(c.stale);
        report.approved_items += usize::from(c.approved);
    }

    let concept_ids: HashSet<&str> = manifest.concepts.iter().map(|c| c.id.as_str()).collect();
    for l in &mut manifest.links {
        let before = l.clone();
        let mut stale =
            refresh_anchor(repo_root, store, &l.source_file, &mut l.line, &l.verified_commit, &mut l.anchor)?;
        for (end, id) in [("source", &l.src_id), ("target", &l.dst_id)] {
            if stale.is_none() && !concept_ids.contains(id.as_str()) && store.get_node(id)?.is_none() {
                stale = Some(Stale::Gone(format!("{end} node missing: `{id}`")));
            }
        }
        l.stale = stale.is_some();
        l.stale_reason = report.count_stale(stale);
        is_changed |= *l != before;
        report.stale_links += usize::from(l.stale);
        report.approved_items += usize::from(l.approved);
    }
    Ok((report, is_changed))
}

/// Replaces the notes in the graph with those of the manifest.
fn add_to_graph(store: &mut GraphStore, manifest: &KnowledgeManifest) -> Result<()> {
    let nodes: Vec<Node> = manifest.concepts.iter().map(concept_node).collect();
    let mut edges: Vec<Edge> = Vec::new();
    // A concept explains the symbol or file it was written for, unless a link already says how they relate
    for c in &manifest.concepts {
        let Some(node) = anchored_node(store, &c.source_file, c.anchor.as_ref())? else { continue };
        if !manifest.links.iter().any(|l| l.connects(&c.id, &node.id)) {
            let (kind, provenance) = (EdgeKind::RationaleFor, Provenance::AgentInferred);
            edges.push(Edge::new(c.id.clone(), node.id, kind, provenance, UNREVIEWED_CONFIDENCE, c.line));
        }
    }
    edges.extend(manifest.links.iter().map(link_edge));
    // Of two links between the same nodes, the one that a person approved is written last and stays
    edges.sort_by_key(|e| e.provenance == Provenance::HumanAnnotated);

    let concept_ids: HashSet<&str> = manifest.concepts.iter().map(|c| c.id.as_str()).collect();
    let tx = store.conn_mut().transaction()?;
    let known: Vec<String> = tx
        .prepare("SELECT id FROM nodes WHERE kind IN ('concept', 'requirement') AND metrics_json LIKE '%\"agent_knowledge\"%'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in known.iter().filter(|id| !concept_ids.contains(id.as_str())) {
        tx.execute("DELETE FROM edges WHERE src_id = ?1 OR dst_id = ?1", [id])?;
        tx.execute("DELETE FROM nodes WHERE id = ?1", [id])?;
    }
    tx.execute("DELETE FROM edges WHERE provenance = 'AGENT_INFERRED'", [])?;
    tx.execute(
        "DELETE FROM edges WHERE provenance = 'HUMAN_ANNOTATED' AND metadata_json LIKE '%\"link_id\"%'",
        [],
    )?;
    GraphStore::upsert_nodes_in_tx(&tx, &nodes)?;
    GraphStore::upsert_edges_in_tx(&tx, &edges)?;
    tx.commit()?;
    Ok(())
}

fn concept_node(c: &AgentConcept) -> Node {
    let is_requirement = c.kind.eq_ignore_ascii_case("requirement");
    let mut node = Node::new(
        c.id.clone(),
        if is_requirement { NodeKind::Requirement } else { NodeKind::Concept },
        c.name.clone(),
        format!("knowledge::{}", c.id),
        c.source_file.clone(),
        c.line,
        c.line,
    );
    node.summary = format!("{}{}", if c.stale { STALE_MARK } else { "" }, c.summary);
    node.docstring = format!("{}{}", node.summary, c.reason.describe());
    node.metrics_json = json!({
        "knowledge_source": "agent_knowledge",
        "provenance": if c.approved { "HUMAN_ANNOTATED" } else { "AGENT_INFERRED" },
        "why": c.reason.why,
        "rejected": c.reason.rejected,
        "if_broken": c.reason.if_broken,
        "source": c.reason.source,
        "verified_commit": c.verified_commit,
        "author": c.author,
        "approved": c.approved,
        "stale": c.stale,
        "stale_reason": c.stale_reason,
        "updated_at": c.updated_at,
    })
    .to_string();
    node
}

fn link_edge(l: &AgentLink) -> Edge {
    let provenance = if l.approved { Provenance::HumanAnnotated } else { Provenance::AgentInferred };
    let confidence = match (l.stale, l.approved) {
        (true, _) => STALE_CONFIDENCE,
        (false, true) => 1.0,
        (false, false) => UNREVIEWED_CONFIDENCE,
    };
    let mut edge =
        Edge::new(l.src_id.clone(), l.dst_id.clone(), EdgeKind::parse(&l.kind), provenance, confidence, l.line);
    edge.metadata_json = json!({
        "link_id": l.id,
        "why": l.reason.why,
        "rejected": l.reason.rejected,
        "if_broken": l.reason.if_broken,
        "source": l.reason.source,
        "source_file": l.source_file,
        "line": l.line,
        "verified_commit": l.verified_commit,
        "author": l.author,
        "approved": l.approved,
        "stale": l.stale,
        "stale_reason": l.stale_reason,
    })
    .to_string();
    edge
}

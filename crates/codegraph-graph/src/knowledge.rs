use anyhow::{anyhow, bail, Context, Result};
use codegraph_parser::{is_path_inside, read_source};
use codegraph_store::{unix_now, Edge, EdgeKind, GraphStore, Node, NodeKind, Provenance};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

fn default_knowledge_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeManifest {
    #[serde(default = "default_knowledge_version")]
    pub version: u32,
    #[serde(default)]
    pub concepts: Vec<AgentConcept>,
    #[serde(default)]
    pub links: Vec<AgentLink>,
}

impl Default for KnowledgeManifest {
    fn default() -> Self {
        Self {
            version: 1,
            concepts: Vec::new(),
            links: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentConcept {
    pub id: String,
    #[serde(default = "default_concept_kind")]
    pub kind: String,
    pub name: String,
    pub summary: String,
    #[serde(default)]
    pub rationale: String,
    pub source_file: String,
    pub line: i64,
    pub verified_commit: String,
    #[serde(default = "default_agent_author")]
    pub author: String,
    #[serde(default)]
    pub approved: bool,
    #[serde(default)]
    pub stale: bool,
    #[serde(default)]
    pub stale_reason: String,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentLink {
    pub id: String,
    pub src_id: String,
    pub dst_id: String,
    #[serde(default = "default_link_kind")]
    pub kind: String,
    #[serde(default)]
    pub rationale: String,
    pub source_file: String,
    pub line: i64,
    pub verified_commit: String,
    #[serde(default = "default_agent_author")]
    pub author: String,
    #[serde(default)]
    pub approved: bool,
    #[serde(default)]
    pub stale: bool,
    #[serde(default)]
    pub stale_reason: String,
    #[serde(default)]
    pub updated_at: i64,
}

fn default_concept_kind() -> String {
    "concept".to_string()
}

fn default_link_kind() -> String {
    "RATIONALE_FOR".to_string()
}

fn default_agent_author() -> String {
    "agent".to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KnowledgeApplyReport {
    pub concepts_total: usize,
    pub links_total: usize,
    pub stale_concepts: usize,
    pub stale_links: usize,
    pub approved_items: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeKnowledgeView {
    pub concepts: Vec<AgentConcept>,
    pub links: Vec<AgentLink>,
}

pub fn knowledge_yaml_path(repo_root: &Path) -> std::path::PathBuf {
    repo_root.join(".codegraph/knowledge.yaml")
}

pub fn load_knowledge_manifest(repo_root: &Path) -> Result<KnowledgeManifest> {
    let path = knowledge_yaml_path(repo_root);
    if !path.is_file() {
        return Ok(KnowledgeManifest::default());
    }
    let raw = std::fs::read_to_string(&path)?;
    let manifest: KnowledgeManifest = serde_yaml::from_str(&raw)?;
    Ok(manifest)
}

pub fn save_knowledge_manifest(repo_root: &Path, manifest: &KnowledgeManifest) -> Result<()> {
    let path = knowledge_yaml_path(repo_root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let yaml = serde_yaml::to_string(manifest)?;
    let tmp = path.with_extension("yaml.tmp");
    std::fs::write(&tmp, yaml)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Validates mandatory commit-verified source anchors (`source_file`, `line`, `verified_commit`).
/// Returns `Ok(())` when valid, or an error describing why the anchor is invalid.
pub fn validate_anchor(
    repo_root: &Path,
    source_file: &str,
    line: i64,
    verified_commit: &str,
) -> Result<()> {
    let rel = source_file.trim();
    if rel.is_empty() {
        bail!("anchor `source_file` is required");
    }
    if !is_path_inside(rel) {
        bail!("anchor `source_file` must be a repository-relative path without `..`: `{rel}`");
    }
    if line < 1 {
        bail!("anchor `line` must be >= 1, got {line}");
    }
    let commit = verified_commit.trim();
    if commit.is_empty() {
        bail!("anchor `verified_commit` is required");
    }
    let valid_sha = commit == "NO_GIT"
        || (commit.len() >= 4
            && commit.len() <= 40
            && commit.chars().all(|c| c.is_ascii_hexdigit()));
    if !valid_sha {
        bail!("anchor `verified_commit` must be a git commit hash (4-40 hex chars) or `NO_GIT`, got `{commit}`");
    }

    let canon_root = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    let abs = repo_root.join(rel);
    if !abs.is_file() {
        bail!("anchor `source_file` does not exist: `{rel}`");
    }
    let canon_file = abs.canonicalize()?;
    if !canon_file.starts_with(&canon_root) {
        bail!("anchor `source_file` escapes repository root: `{rel}`");
    }
    let content = read_source(&canon_file)
        .with_context(|| format!("anchor `source_file` is not a text file: `{rel}`"))?;
    let total_lines = content.lines().count().max(1) as i64;
    if line > total_lines {
        bail!(
            "anchor `line` {line} exceeds total lines ({total_lines}) in `{rel}`"
        );
    }
    Ok(())
}

fn check_anchor_staleness(
    repo_root: &Path,
    source_file: &str,
    line: i64,
    verified_commit: &str,
) -> (bool, String) {
    match validate_anchor(repo_root, source_file, line, verified_commit) {
        Ok(()) => (false, String::new()),
        Err(e) => (true, e.to_string()),
    }
}

/// FNV-1a
fn hash_name(name: &str) -> u64 {
    name.bytes().fold(0xcbf29ce484222325, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x100000001b3))
}

/// A readable id part. Names that only differ in what a slug can't show, such as `C`, `C++` and `C#`,
/// get a hash of the full name.
fn slugify(name: &str) -> String {
    let mut slug = String::new();
    let mut is_lossy = false;
    for c in name.chars() {
        if c.is_alphanumeric() {
            slug.extend(c.to_lowercase());
        } else {
            is_lossy |= !c.is_whitespace() && !matches!(c, '-' | '_');
            if !slug.is_empty() && !slug.ends_with('-') {
                slug.push('-');
            }
        }
    }
    let slug = slug.trim_end_matches('-');
    let hash = hash_name(name);
    match (slug, is_lossy) {
        ("", _) => format!("item-{hash:016x}"),
        (slug, true) => format!("{slug}-{:08x}", hash as u32),
        (slug, false) => slug.to_string(),
    }
}

/// Inserts or updates a commit-verified agent concept in `.codegraph/knowledge.yaml`
/// and immediately applies it to the SQLite graph under `Provenance::AgentInferred`.
#[allow(clippy::too_many_arguments)]
pub fn upsert_agent_concept(
    repo_root: &Path,
    store: &mut GraphStore,
    id: Option<&str>,
    kind: Option<&str>,
    name: &str,
    summary: &str,
    rationale: Option<&str>,
    source_file: &str,
    line: i64,
    verified_commit: &str,
    author: Option<&str>,
) -> Result<AgentConcept> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        bail!("concept `name` is required");
    }
    let clean_summary = summary.trim();
    if clean_summary.is_empty() {
        bail!("concept `summary` is required");
    }
    validate_anchor(repo_root, source_file, line, verified_commit)?;

    let norm_kind = match kind.unwrap_or("concept").to_ascii_lowercase().as_str() {
        "requirement" | "spec" | "prd" => "requirement".to_string(),
        _ => "concept".to_string(),
    };
    let mut manifest = load_knowledge_manifest(repo_root)?;
    let concept_id = match id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(id) => id.to_string(),
        // Concepts keep the id they were saved with, whichever way ids were made then
        None => manifest
            .concepts
            .iter()
            .find(|c| c.name == clean_name && c.kind == norm_kind)
            .map(|c| c.id.clone())
            .unwrap_or_else(|| {
                let id = format!("{norm_kind}::{}", slugify(clean_name));
                // `Rate Limit` and `rate-limit` are two concepts
                let is_taken = manifest.concepts.iter().any(|c| c.id == id);
                if is_taken { format!("{id}-{:08x}", hash_name(clean_name) as u32) } else { id }
            }),
    };

    let now = unix_now();
    let concept = AgentConcept {
        id: concept_id.clone(),
        kind: norm_kind,
        name: clean_name.to_string(),
        summary: clean_summary.to_string(),
        rationale: rationale.unwrap_or("").trim().to_string(),
        source_file: source_file.trim().replace('\\', "/"),
        line,
        verified_commit: verified_commit.trim().to_string(),
        author: author.unwrap_or("agent").trim().to_string(),
        approved: false,
        stale: false,
        stale_reason: String::new(),
        updated_at: now,
    };

    if let Some(existing) = manifest.concepts.iter_mut().find(|c| c.id == concept_id) {
        let was_approved = existing.approved;
        *existing = concept.clone();
        existing.approved = was_approved;
    } else {
        manifest.concepts.push(concept.clone());
    }

    save_knowledge_manifest(repo_root, &manifest)?;
    apply_knowledge_manifest(repo_root, store)?;
    Ok(concept)
}

/// Inserts or updates a commit-verified agent semantic edge in `.codegraph/knowledge.yaml`
/// and immediately applies it to the SQLite graph under `Provenance::AgentInferred`.
#[allow(clippy::too_many_arguments)]
pub fn upsert_agent_link(
    repo_root: &Path,
    store: &mut GraphStore,
    src_id: &str,
    dst_id: &str,
    kind: Option<&str>,
    rationale: Option<&str>,
    source_file: &str,
    line: i64,
    verified_commit: &str,
    author: Option<&str>,
) -> Result<AgentLink> {
    let src = src_id.trim();
    let dst = dst_id.trim();
    if src.is_empty() || dst.is_empty() {
        bail!("both `src_id` and `dst_id` are required");
    }
    if src == dst {
        bail!("self-referential link is not allowed: `{src}`");
    }
    validate_anchor(repo_root, source_file, line, verified_commit)?;

    let mut manifest = load_knowledge_manifest(repo_root)?;
    let concept_ids: HashSet<&str> = manifest.concepts.iter().map(|c| c.id.as_str()).collect();
    if store.get_node(src)?.is_none() && !concept_ids.contains(src) {
        bail!("source node not found in graph: `{src}`");
    }
    if store.get_node(dst)?.is_none() && !concept_ids.contains(dst) {
        bail!("target node not found in graph: `{dst}`");
    }

    let edge_kind = EdgeKind::parse(kind.unwrap_or("RATIONALE_FOR")).as_str().to_string();
    let link_id = format!("agent_link::{src}-->{dst}::{edge_kind}");
    let now = unix_now();
    let link = AgentLink {
        id: link_id.clone(),
        src_id: src.to_string(),
        dst_id: dst.to_string(),
        kind: edge_kind,
        rationale: rationale.unwrap_or("").trim().to_string(),
        source_file: source_file.trim().replace('\\', "/"),
        line,
        verified_commit: verified_commit.trim().to_string(),
        author: author.unwrap_or("agent").trim().to_string(),
        approved: false,
        stale: false,
        stale_reason: String::new(),
        updated_at: now,
    };

    if let Some(existing) = manifest.links.iter_mut().find(|l| l.id == link_id) {
        let was_approved = existing.approved;
        *existing = link.clone();
        existing.approved = was_approved;
    } else {
        manifest.links.push(link.clone());
    }

    save_knowledge_manifest(repo_root, &manifest)?;
    apply_knowledge_manifest(repo_root, store)?;
    Ok(link)
}

/// Validates every concept & link anchor in `.codegraph/knowledge.yaml`, marks broken anchors
/// `stale: true`, and synchronizes nodes & edges into SQLite cleanly.
pub fn apply_knowledge_manifest(
    repo_root: &Path,
    store: &mut GraphStore,
) -> Result<KnowledgeApplyReport> {
    // Empty without a file, so that deleting `knowledge.yaml` removes what it added
    let mut manifest = load_knowledge_manifest(repo_root)?;
    let mut dirty_yaml = false;
    let mut stale_concepts = 0usize;
    let mut stale_links = 0usize;
    let mut approved_items = 0usize;

    let mut nodes_to_upsert: Vec<Node> = Vec::with_capacity(manifest.concepts.len());
    let mut concept_ids: HashSet<String> = HashSet::new();

    for c in &mut manifest.concepts {
        let (is_stale, reason) =
            check_anchor_staleness(repo_root, &c.source_file, c.line, &c.verified_commit);
        if c.stale != is_stale || c.stale_reason != reason {
            c.stale = is_stale;
            c.stale_reason = reason;
            dirty_yaml = true;
        }
        if c.stale {
            stale_concepts += 1;
        }
        if c.approved {
            approved_items += 1;
        }
        concept_ids.insert(c.id.clone());

        let nk = if c.kind.eq_ignore_ascii_case("requirement") {
            NodeKind::Requirement
        } else {
            NodeKind::Concept
        };
        let mut node = Node::new(
            c.id.clone(),
            nk,
            c.name.clone(),
            format!("knowledge::{}", c.id),
            c.source_file.clone(),
            c.line,
            c.line,
        );
        node.summary = c.summary.clone();
        node.docstring = if c.rationale.is_empty() {
            c.summary.clone()
        } else {
            format!("{} — {}", c.summary, c.rationale)
        };
        node.metrics_json = serde_json::json!({
            "knowledge_source": "agent_knowledge",
            "provenance": if c.approved { "HUMAN_ANNOTATED" } else { "AGENT_INFERRED" },
            "verified_commit": c.verified_commit,
            "author": c.author,
            "approved": c.approved,
            "stale": c.stale,
            "stale_reason": c.stale_reason,
            "updated_at": c.updated_at,
        })
        .to_string();
        nodes_to_upsert.push(node);
    }

    let mut agent_edges: Vec<Edge> = Vec::new();
    let mut human_edges: Vec<Edge> = Vec::new();

    for l in &mut manifest.links {
        let (mut is_stale, mut reason) =
            check_anchor_staleness(repo_root, &l.source_file, l.line, &l.verified_commit);
        if !is_stale {
            let src_ok = concept_ids.contains(&l.src_id) || store.get_node(&l.src_id)?.is_some();
            let dst_ok = concept_ids.contains(&l.dst_id) || store.get_node(&l.dst_id)?.is_some();
            if !src_ok {
                is_stale = true;
                reason = format!("source node missing: `{}`", l.src_id);
            } else if !dst_ok {
                is_stale = true;
                reason = format!("target node missing: `{}`", l.dst_id);
            }
        }
        if l.stale != is_stale || l.stale_reason != reason {
            l.stale = is_stale;
            l.stale_reason = reason;
            dirty_yaml = true;
        }
        if l.stale {
            stale_links += 1;
        }
        if l.approved {
            approved_items += 1;
        }

        let prov = if l.approved {
            Provenance::HumanAnnotated
        } else {
            Provenance::AgentInferred
        };
        let conf = if l.stale {
            0.35
        } else if l.approved {
            1.0
        } else {
            0.78
        };
        let mut edge = Edge::new(
            l.src_id.clone(),
            l.dst_id.clone(),
            EdgeKind::parse(&l.kind),
            prov.clone(),
            conf,
            l.line,
        );
        edge.metadata_json = serde_json::json!({
            "link_id": l.id,
            "rationale": l.rationale,
            "source_file": l.source_file,
            "line": l.line,
            "verified_commit": l.verified_commit,
            "author": l.author,
            "approved": l.approved,
            "stale": l.stale,
            "stale_reason": l.stale_reason,
        })
        .to_string();

        if prov == Provenance::HumanAnnotated {
            human_edges.push(edge);
        } else {
            agent_edges.push(edge);
        }
    }

    if dirty_yaml {
        save_knowledge_manifest(repo_root, &manifest)?;
    }

    {
        let tx = store.conn_mut().transaction()?;
        let mut existing_stmt = tx.prepare(
            "SELECT id, metrics_json FROM nodes WHERE kind IN ('concept', 'requirement')",
        )?;
        let stale_ids: Vec<String> = existing_stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .filter_map(|r| r.ok())
            .filter(|(id, m)| {
                m.contains("\"agent_knowledge\"") && !concept_ids.contains(id)
            })
            .map(|(id, _)| id)
            .collect();
        drop(existing_stmt);

        for sid in &stale_ids {
            tx.execute("DELETE FROM edges WHERE src_id = ?1 OR dst_id = ?1", [sid])?;
            tx.execute("DELETE FROM nodes WHERE id = ?1", [sid])?;
        }

        tx.execute("DELETE FROM edges WHERE provenance = 'AGENT_INFERRED'", [])?;
        tx.execute(
            "DELETE FROM edges WHERE provenance = 'HUMAN_ANNOTATED' AND metadata_json LIKE '%\"link_id\"%'",
            [],
        )?;

        GraphStore::upsert_nodes_in_tx(&tx, &nodes_to_upsert)?;
        GraphStore::upsert_edges_in_tx(&tx, &agent_edges)?;
        GraphStore::upsert_edges_in_tx(&tx, &human_edges)?;
        tx.commit()?;
    }

    Ok(KnowledgeApplyReport {
        concepts_total: manifest.concepts.len(),
        links_total: manifest.links.len(),
        stale_concepts,
        stale_links,
        approved_items,
    })
}

/// Human review action (`approve` or `dismiss`) on an agent concept or link.
pub fn review_knowledge_item(
    repo_root: &Path,
    store: &mut GraphStore,
    item_type: &str,
    item_id: &str,
    action: &str,
) -> Result<KnowledgeApplyReport> {
    let mut manifest = load_knowledge_manifest(repo_root)?;
    let now = unix_now();
    match (item_type, action) {
        ("concept", "approve") => {
            let item = manifest
                .concepts
                .iter_mut()
                .find(|c| c.id == item_id)
                .ok_or_else(|| anyhow!("concept not found: `{item_id}`"))?;
            item.approved = true;
            item.updated_at = now;
        }
        ("concept", "dismiss") => {
            let before = manifest.concepts.len();
            manifest.concepts.retain(|c| c.id != item_id);
            if manifest.concepts.len() == before {
                bail!("concept not found: `{item_id}`");
            }
            manifest
                .links
                .retain(|l| l.src_id != item_id && l.dst_id != item_id);
        }
        ("link", "approve") => {
            let item = manifest
                .links
                .iter_mut()
                .find(|l| l.id == item_id)
                .ok_or_else(|| anyhow!("link not found: `{item_id}`"))?;
            item.approved = true;
            item.updated_at = now;
        }
        ("link", "dismiss") => {
            let before = manifest.links.len();
            manifest.links.retain(|l| l.id != item_id);
            if manifest.links.len() == before {
                bail!("link not found: `{item_id}`");
            }
        }
        _ => bail!("invalid review request: item_type=`{item_type}`, action=`{action}`"),
    }

    save_knowledge_manifest(repo_root, &manifest)?;
    apply_knowledge_manifest(repo_root, store)
}

/// Returns all agent concepts & links touching `node_id` (for Inspector review cards).
pub fn knowledge_for_node(repo_root: &Path, node_id: &str) -> Result<NodeKnowledgeView> {
    let manifest = load_knowledge_manifest(repo_root)?;
    let mut concepts = Vec::new();
    let mut links = Vec::new();
    let mut related_concept_ids = HashSet::new();

    for l in &manifest.links {
        if l.src_id == node_id || l.dst_id == node_id {
            related_concept_ids.insert(l.src_id.clone());
            related_concept_ids.insert(l.dst_id.clone());
            links.push(l.clone());
        }
    }
    for c in &manifest.concepts {
        if c.id == node_id || related_concept_ids.contains(&c.id) {
            concepts.push(c.clone());
        }
    }

    Ok(NodeKnowledgeView { concepts, links })
}

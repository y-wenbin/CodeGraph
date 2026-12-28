//! What agents and people know about the code beyond what it says: concepts and links with their reasons, in
//! `.cartographer/knowledge.yaml`, and notes, in `.cartographer/annotations.yaml`.

mod anchor;
mod annotations;
mod apply;

pub(crate) use annotations::notes_about;
pub use anchor::{anchored_outside_symbols, validate_anchor, Anchor};
pub use annotations::{load_annotations, pin_annotation, sync_annotations, PinnedNote};
pub use apply::apply_knowledge_manifest;

use crate::project_files::{lock_project_files, read_yaml, write_yaml};
use crate::summaries::fnv1a;
use anchor::{stable_symbol_id, Stale};
use anyhow::{anyhow, bail, Result};
use apply::save_and_apply;
use cartographer_parser::extract::file_node_id;
use cartographer_store::names::{dir_in, moved_path, project_path};
use cartographer_store::{unix_now, Edge, EdgeKind, GraphStore, Node, OtherKeys};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf, MAIN_SEPARATOR};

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
    #[serde(flatten)]
    pub other: OtherKeys,
}

impl Default for KnowledgeManifest {
    fn default() -> Self {
        Self {
            version: 1,
            concepts: Vec::new(),
            links: Vec::new(),
            other: OtherKeys::new(),
        }
    }
}

/// Why something is as it is, apart from the description of what it does.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Reason {
    /// Called `rationale` before the reason was split
    #[serde(default, alias = "rationale", skip_serializing_if = "String::is_empty")]
    pub why: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rejected: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub if_broken: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
}

impl Reason {
    fn trimmed(&self) -> Self {
        let [why, rejected, if_broken, source] =
            [&self.why, &self.rejected, &self.if_broken, &self.source].map(|s| s.trim().to_string());
        Self { why, rejected, if_broken, source }
    }

    /// One text for the full-text search
    fn describe(&self) -> String {
        [("Why", &self.why), ("Rejected", &self.rejected), ("If broken", &self.if_broken), ("Source", &self.source)]
            .into_iter()
            .filter(|(_, text)| !text.is_empty())
            .map(|(label, text)| format!(" — {label}: {text}"))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentConcept {
    pub id: String,
    #[serde(default = "default_concept_kind")]
    pub kind: String,
    pub name: String,
    pub summary: String,
    #[serde(flatten)]
    pub reason: Reason,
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
    /// Notes from older versions get theirs when they are next applied
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor>,
    #[serde(flatten)]
    pub other: OtherKeys,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentLink {
    pub id: String,
    pub src_id: String,
    pub dst_id: String,
    #[serde(default = "default_link_kind")]
    pub kind: String,
    #[serde(flatten)]
    pub reason: Reason,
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
    /// Notes from older versions get theirs when they are next applied
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor>,
    #[serde(flatten)]
    pub other: OtherKeys,
}

impl AgentLink {
    fn connects(&self, a: &str, b: &str) -> bool {
        (self.src_id == a && self.dst_id == b) || (self.src_id == b && self.dst_id == a)
    }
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
    /// Stale concepts and links whose code is still there, but reads differently
    #[serde(default)]
    pub stale_changed: usize,
    /// Stale concepts and links whose file, symbol or linked node is no longer there
    #[serde(default)]
    pub stale_gone: usize,
    pub approved_items: usize,
}

impl KnowledgeApplyReport {
    /// Counts a stale note and gives the reason to show for it.
    fn count_stale(&mut self, stale: Option<Stale>) -> String {
        match stale {
            None => String::new(),
            Some(Stale::Changed(reason)) => {
                self.stale_changed += 1;
                reason
            }
            Some(Stale::Gone(reason)) => {
                self.stale_gone += 1;
                reason
            }
        }
    }
}

/// What a reader has to know about a note before relying on it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteStatus {
    pub approved: bool,
    pub stale: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stale_reason: String,
    #[serde(flatten)]
    pub reason: Reason,
}

impl NoteStatus {
    /// The status of a concept that is reached over a link. Doubt about either one counts.
    pub(crate) fn of_neighbor(node: &Node, edge: &Edge) -> Option<Self> {
        let concept = node.metrics_json.contains("\"agent_knowledge\"").then_some(&node.metrics_json);
        let link = edge.metadata_json.contains("\"link_id\"").then_some(&edge.metadata_json);
        [concept, link]
            .into_iter()
            .flatten()
            .filter_map(|json| serde_json::from_str::<Self>(json).ok())
            .reduce(|concept, link| Self {
                approved: concept.approved && link.approved,
                stale: concept.stale || link.stale,
                stale_reason: join_texts(concept.stale_reason, link.stale_reason),
                reason: Reason {
                    why: join_texts(concept.reason.why, link.reason.why),
                    rejected: join_texts(concept.reason.rejected, link.reason.rejected),
                    if_broken: join_texts(concept.reason.if_broken, link.reason.if_broken),
                    source: join_texts(concept.reason.source, link.reason.source),
                },
            })
    }
}

fn join_texts(a: String, b: String) -> String {
    match (a.is_empty(), b.is_empty() || a == b) {
        (_, true) => a,
        (true, false) => b,
        (false, false) => format!("{a}; {b}"),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeKnowledgeView {
    pub concepts: Vec<AgentConcept>,
    pub links: Vec<AgentLink>,
}

pub fn knowledge_yaml_path(repo_root: &Path) -> PathBuf {
    project_path(repo_root, "knowledge.yaml")
}

pub fn load_knowledge_manifest(repo_root: &Path) -> Result<KnowledgeManifest> {
    let mut manifest: KnowledgeManifest = read_yaml(&knowledge_yaml_path(repo_root))?;
    // What was read in a project file is still there when their folder was renamed
    let dir = dir_in(repo_root);
    let concepts = manifest.concepts.iter_mut().map(|c| &mut c.source_file);
    for file in concepts.chain(manifest.links.iter_mut().map(|l| &mut l.source_file)) {
        *file = moved_path(file, dir).unwrap_or_else(|| std::mem::take(file));
    }
    Ok(manifest)
}

/// The caller holds the lock of [`lock_project_files`] since it read the manifest.
pub fn save_knowledge_manifest(repo_root: &Path, manifest: &KnowledgeManifest) -> Result<()> {
    write_yaml(&knowledge_yaml_path(repo_root), manifest)
}

fn path_in_repo(path: &str) -> String {
    path.trim().trim_start_matches("./").replace(MAIN_SEPARATOR, "/")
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
    let hash = fnv1a(name.bytes());
    match (slug, is_lossy) {
        ("", _) => format!("item-{hash:016x}"),
        (slug, true) => format!("{slug}-{:08x}", hash as u32),
        (slug, false) => slug.to_string(),
    }
}

/// Where an agent read what it writes down, and why that is so.
#[derive(Debug, Clone, Default)]
pub struct Evidence<'a> {
    pub reason: Reason,
    pub source_file: &'a str,
    pub line: i64,
    pub verified_commit: &'a str,
    pub author: Option<&'a str>,
}

#[derive(Debug, Clone, Default)]
pub struct NewConcept<'a> {
    pub id: Option<&'a str>,
    pub kind: Option<&'a str>,
    pub name: &'a str,
    pub summary: &'a str,
    pub evidence: Evidence<'a>,
}

#[derive(Debug, Clone, Default)]
pub struct NewLink<'a> {
    pub src_id: &'a str,
    pub dst_id: &'a str,
    pub kind: Option<&'a str>,
    pub evidence: Evidence<'a>,
}

/// Saves a concept in `.cartographer/knowledge.yaml` and in the graph, in place of the one with its id.
pub fn upsert_agent_concept(repo_root: &Path, store: &mut GraphStore, new: NewConcept<'_>) -> Result<AgentConcept> {
    let NewConcept { id, kind, name, summary, evidence } = new;
    let Evidence { reason, source_file, line, verified_commit, author } = evidence;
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
        "concept" => "concept".to_string(),
        other => bail!("there is no `kind` `{other}`; valid are `concept` and `requirement`"),
    };
    let _lock = lock_project_files(repo_root)?;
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
                if is_taken { format!("{id}-{:08x}", fnv1a(clean_name.bytes()) as u32) } else { id }
            }),
    };

    let now = unix_now();
    let mut concept = AgentConcept {
        id: concept_id.clone(),
        kind: norm_kind,
        name: clean_name.to_string(),
        summary: clean_summary.to_string(),
        reason: reason.trimmed(),
        source_file: path_in_repo(source_file),
        line,
        verified_commit: verified_commit.trim().to_string(),
        author: author.unwrap_or("agent").trim().to_string(),
        approved: false,
        stale: false,
        stale_reason: String::new(),
        updated_at: now,
        anchor: None,
        other: OtherKeys::new(),
    };

    let index = manifest.concepts.iter().position(|c| c.id == concept_id).unwrap_or(manifest.concepts.len());
    if let Some(existing) = manifest.concepts.get_mut(index) {
        // Approval was given to the words, so it doesn't pass to new ones
        concept.approved = existing.approved
            && (&existing.name, &existing.summary, &existing.reason) == (&concept.name, &concept.summary, &concept.reason);
        concept.other = std::mem::take(&mut existing.other);
        *existing = concept;
    } else {
        manifest.concepts.push(concept);
    }
    save_and_apply(repo_root, store, &mut manifest)?;
    Ok(manifest.concepts.swap_remove(index))
}

/// Saves a link in `.cartographer/knowledge.yaml` and in the graph, in place of the one with its ends and kind.
pub fn upsert_agent_link(repo_root: &Path, store: &mut GraphStore, new: NewLink<'_>) -> Result<AgentLink> {
    let NewLink { src_id, dst_id, kind, evidence } = new;
    let Evidence { reason, source_file, line, verified_commit, author } = evidence;
    let src = src_id.trim();
    let dst = dst_id.trim();
    if src.is_empty() || dst.is_empty() {
        bail!("both `src_id` and `dst_id` are required");
    }
    if src == dst {
        bail!("self-referential link is not allowed: `{src}`");
    }
    validate_anchor(repo_root, source_file, line, verified_commit)?;

    let _lock = lock_project_files(repo_root)?;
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
    let mut link = AgentLink {
        id: link_id.clone(),
        src_id: src.to_string(),
        dst_id: dst.to_string(),
        kind: edge_kind,
        reason: reason.trimmed(),
        source_file: path_in_repo(source_file),
        line,
        verified_commit: verified_commit.trim().to_string(),
        author: author.unwrap_or("agent").trim().to_string(),
        approved: false,
        stale: false,
        stale_reason: String::new(),
        updated_at: now,
        anchor: None,
        other: OtherKeys::new(),
    };

    let index = manifest.links.iter().position(|l| l.id == link_id).unwrap_or(manifest.links.len());
    if let Some(existing) = manifest.links.get_mut(index) {
        // Approval was given to the words, so it doesn't pass to new ones
        link.approved = existing.approved && existing.reason == link.reason;
        link.other = std::mem::take(&mut existing.other);
        *existing = link;
    } else {
        manifest.links.push(link);
    }
    save_and_apply(repo_root, store, &mut manifest)?;
    Ok(manifest.links.swap_remove(index))
}

/// What a person decides on a concept or a link of an agent: `approve` or `dismiss`.
pub fn review_knowledge_item(
    repo_root: &Path,
    store: &mut GraphStore,
    item_type: &str,
    item_id: &str,
    action: &str,
) -> Result<KnowledgeApplyReport> {
    let _lock = lock_project_files(repo_root)?;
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

    save_and_apply(repo_root, store, &mut manifest)
}

/// The links of a node, and the concepts that are about it or that these lead to.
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
        let is_about_node = c.anchor.as_ref().is_some_and(|anchor| match &anchor.symbol {
            Some(symbol) => symbol == stable_symbol_id(node_id),
            None => file_node_id(&c.source_file) == node_id,
        });
        if c.id == node_id || is_about_node || related_concept_ids.contains(&c.id) {
            concepts.push(c.clone());
        }
    }

    Ok(NodeKnowledgeView { concepts, links })
}

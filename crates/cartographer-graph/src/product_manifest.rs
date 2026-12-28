//! `.cartographer/product.yaml`: the features that people describe, and what they connect them to.

use crate::cluster::metrics_of;
use crate::project_files::{lock_project_files, read_yaml, write_yaml};
use anyhow::{bail, Result};
use cartographer_store::names::{is_project_file, project_file, project_path, PRODUCT_MANIFEST};
use cartographer_store::{
    unix_now, Edge, EdgeKind, ExternalLink, GraphStore, Node, NodeKind, OtherKeys, Provenance,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductManifest {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub features: Vec<FeatureSpec>,
    #[serde(flatten)]
    pub other: OtherKeys,
}

impl Default for ProductManifest {
    fn default() -> Self {
        Self { version: default_version(), features: Vec::new(), other: OtherKeys::new() }
    }
}

fn default_version() -> u32 {
    1
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FeatureSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub flags: Vec<String>,
    #[serde(default)]
    pub tickets: Vec<String>,
    #[serde(default)]
    pub designs: Vec<DesignRef>,
    #[serde(default)]
    pub specs: Vec<SpecRef>,
    #[serde(default)]
    pub selectors: FeatureSelectors,
    #[serde(flatten)]
    pub other: OtherKeys,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DesignRef {
    pub name: String,
    #[serde(default)]
    pub provider: String,
    pub url: String,
    #[serde(default)]
    pub kind: String,
    #[serde(flatten)]
    pub other: OtherKeys,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SpecRef {
    pub title: String,
    pub url: String,
    #[serde(flatten)]
    pub other: OtherKeys,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FeatureSelectors {
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub routes: Vec<String>,
    #[serde(default)]
    pub ui_testids: Vec<String>,
    #[serde(default)]
    pub symbols: Vec<String>,
    #[serde(flatten)]
    pub other: OtherKeys,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProductManifestReport {
    pub features_loaded: usize,
    pub manifest_edges_added: usize,
}

/// Empty without a file.
pub fn load_product_manifest(repo_root: &Path) -> Result<ProductManifest> {
    read_yaml(&project_path(repo_root, PRODUCT_MANIFEST))
}

/// Adds what `.cartographer/product.yaml` describes to the graph, and removes what it no longer mentions.
pub fn apply_product_manifest(
    repo_root: &Path,
    store: &mut GraphStore,
) -> Result<ProductManifestReport> {
    // Empty without a file, so that deleting it removes what it added
    let manifest = load_product_manifest(repo_root)?;
    let all_nodes = store.list_nodes()?;
    let now = unix_now();
    let manifest_file = project_file(repo_root, PRODUCT_MANIFEST);

    let mut new_nodes: HashMap<String, Node> = HashMap::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut ext_links: Vec<ExternalLink> = Vec::new();
    let node = |id: &str, kind: NodeKind, name: &str, qualified_name: String, place: &str| {
        Node::new(id.to_string(), kind, name.to_string(), qualified_name, place, 1, 1)
    };

    for f in &manifest.features {
        let fid = format!("feature::{}", f.id);
        let mut feature = node(&fid, NodeKind::Feature, &f.name, fid.clone(), &manifest_file);
        feature.docstring = f.description.clone();
        feature.metrics_json = json!({ "owner": f.owner, "status": f.status }).to_string();
        new_nodes.insert(fid.clone(), feature);

        // The first feature that mentions something describes it
        let mut link_to = |target: Node, kind: EdgeKind| {
            edges.push(manifest_edge(&fid, &target.id, kind, 0));
            new_nodes.entry(target.id.clone()).or_insert(target);
        };
        for flag in &f.flags {
            let id = format!("flag::{flag}");
            link_to(node(&id, NodeKind::FeatureFlag, flag, id.clone(), &manifest_file), EdgeKind::GatedBy);
        }
        for ticket in &f.tickets {
            let (id, qualified_name) = (format!("ticket::{ticket}"), format!("ticket::manifest::{ticket}"));
            link_to(node(&id, NodeKind::Ticket, ticket, qualified_name, &manifest_file), EdgeKind::TrackedBy);
        }
        for d in &f.designs {
            let provider =
                if d.provider.is_empty() { infer_provider_from_url(&d.url) } else { d.provider.clone() };
            let slug = slug(&d.name);
            let id = format!("proto::{provider}::{slug}");
            let mut design = node(&id, NodeKind::Prototype, &d.name, id.clone(), &manifest_file);
            design.signature = d.url.clone();
            design.metrics_json = json!({ "provider": provider, "url": d.url }).to_string();
            link_to(design, EdgeKind::DesignedIn);
            ext_links.push(ExternalLink {
                id: format!("ext::manifest::{provider}::{slug}"),
                node_id: fid.clone(),
                provider,
                external_id: slug,
                title: d.name.clone(),
                status: "linked".into(),
                priority: String::new(),
                epic: String::new(),
                url: d.url.clone(),
                metadata_json: json!({ "design_node_id": id }).to_string(),
                updated_at: now,
            });
        }
        for s in &f.specs {
            let id = format!("req::{}", slug(&s.title));
            let mut spec = node(&id, NodeKind::Requirement, &s.title, id.clone(), &s.url);
            spec.signature = s.url.clone();
            link_to(spec, EdgeKind::SpecifiedBy);
        }

        // Selectors are resolved on every run, so they survive renamed files
        for n in &all_nodes {
            if matches_selectors(n, &f.selectors) {
                edges.push(manifest_edge(&n.id, &fid, EdgeKind::ImplementsFeature, n.start_line));
            }
        }
    }

    let features_loaded = manifest.features.len();
    let manifest_edges_added = edges.len();
    replace_manifest_nodes(store, &all_nodes, new_nodes, &ext_links)?;
    store.replace_edges_by_provenance(&Provenance::ProductManifest, &edges)?;

    Ok(ProductManifestReport {
        features_loaded,
        manifest_edges_added,
    })
}

fn manifest_edge(src: &str, dst: &str, kind: EdgeKind, line: i64) -> Edge {
    Edge::new(src, dst, kind, Provenance::ProductManifest, 1.0, line)
}

fn slug(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

fn is_only_in_manifest(n: &Node) -> bool {
    // Requirements are located at the URL of their spec
    is_project_file(&n.file_path, PRODUCT_MANIFEST) || n.qualified_name.starts_with("req::")
}

/// Flags, tickets and designs that are known from code or from a sync keep the place found there.
fn replace_manifest_nodes(
    store: &mut GraphStore,
    all_nodes: &[Node],
    mentioned: HashMap<String, Node>,
    links: &[ExternalLink],
) -> Result<()> {
    let tx = store.conn_mut().transaction()?;
    tx.execute("DELETE FROM external_links WHERE id LIKE 'ext::manifest::%'", [])?;
    let gone = all_nodes.iter().filter(|n| is_only_in_manifest(n) && !mentioned.contains_key(&n.id));
    for n in gone {
        tx.execute("DELETE FROM edges WHERE src_id = ?1 OR dst_id = ?1", [&n.id])?;
        tx.execute("DELETE FROM external_links WHERE node_id = ?1", [&n.id])?;
        tx.execute("DELETE FROM nodes WHERE id = ?1", [&n.id])?;
    }
    let known_elsewhere: HashSet<&str> =
        all_nodes.iter().filter(|n| !is_only_in_manifest(n)).map(|n| n.id.as_str()).collect();
    let nodes: Vec<Node> =
        mentioned.into_values().filter(|n| !known_elsewhere.contains(n.id.as_str())).collect();
    GraphStore::upsert_nodes_in_tx(&tx, &nodes)?;
    GraphStore::upsert_external_links_in_tx(&tx, links)?;
    tx.commit()?;
    Ok(())
}

/// Adds a symbol, a ticket or a design to a feature in `.cartographer/product.yaml`, and the feature if it is new.
pub fn append_product_link(
    repo_root: &Path,
    feature_id: &str,
    feature_name: &str,
    symbol_or_path: Option<&str>,
    ticket_id: Option<&str>,
    design_url: Option<&str>,
) -> Result<ProductManifest> {
    if feature_id.trim().is_empty() {
        bail!("a link needs a `feature_id`");
    }
    let _lock = lock_project_files(repo_root)?;
    let mut manifest = load_product_manifest(repo_root)?;

    let index = manifest.features.iter().position(|f| f.id == feature_id).unwrap_or_else(|| {
        manifest.features.push(FeatureSpec {
            id: feature_id.to_string(),
            name: feature_name.to_string(),
            status: "active".into(),
            ..Default::default()
        });
        manifest.features.len() - 1
    });
    let feat = &mut manifest.features[index];

    for (list, entry) in [(&mut feat.selectors.symbols, symbol_or_path), (&mut feat.tickets, ticket_id)] {
        if let Some(entry) = entry.filter(|e| !e.is_empty() && !list.iter().any(|known| known == e)) {
            list.push(entry.to_string());
        }
    }
    if let Some(url) = design_url {
        if !url.is_empty() && !feat.designs.iter().any(|d| d.url == url) {
            feat.designs.push(DesignRef {
                name: format!("{} Design", feature_name),
                provider: infer_provider_from_url(url),
                url: url.to_string(),
                kind: "prototype".into(),
                ..Default::default()
            });
        }
    }

    write_yaml(&project_path(repo_root, PRODUCT_MANIFEST), &manifest)?;
    Ok(manifest)
}

fn matches_selectors(n: &Node, sel: &FeatureSelectors) -> bool {
    for pat in &sel.paths {
        let prefix = pat.trim_end_matches("**").trim_end_matches('*');
        if !prefix.is_empty() && n.file_path.starts_with(prefix) {
            return true;
        }
    }
    if n.kind == NodeKind::Route {
        for r in &sel.routes {
            let prefix = r.trim_end_matches('*');
            if n.name == *r || (!prefix.is_empty() && n.name.starts_with(prefix)) {
                return true;
            }
        }
    }
    if n.kind == NodeKind::UiElement {
        if let Some(testid) = metrics_of(n).get("testid").and_then(Value::as_str) {
            if sel.ui_testids.iter().any(|t| t.eq_ignore_ascii_case(testid)) {
                return true;
            }
        }
    }
    sel.symbols
        .iter()
        .any(|s| n.name == *s || n.id == *s || n.qualified_name == *s)
}

fn infer_provider_from_url(url: &str) -> String {
    let low = url.to_ascii_lowercase();
    if low.contains("figma.com") {
        "figma".into()
    } else if low.contains("framer.") {
        "framer".into()
    } else if low.contains("claude.ai/artifacts") || low.contains("artifact") {
        "claude_artifact".into()
    } else if low.contains("penpot.app") {
        "penpot".into()
    } else {
        "custom".into()
    }
}

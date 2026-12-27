use anyhow::Result;
use codegraph_store::{
    unix_now, Edge, EdgeKind, ExternalLink, GraphStore, Node, NodeKind, Provenance,
    PRODUCT_MANIFEST_PATH,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProductManifest {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub features: Vec<FeatureSpec>,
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
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DesignRef {
    pub name: String,
    #[serde(default)]
    pub provider: String,
    pub url: String,
    #[serde(default)]
    pub kind: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SpecRef {
    pub title: String,
    pub url: String,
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
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProductManifestReport {
    pub features_loaded: usize,
    pub manifest_edges_added: usize,
}

/// Evaluates `.codegraph/product.yaml` selectors dynamically against SQLite nodes, and removes what the
/// file no longer mentions.
pub fn apply_product_manifest(
    repo_root: &Path,
    store: &mut GraphStore,
) -> Result<ProductManifestReport> {
    let manifest_path = repo_root.join(PRODUCT_MANIFEST_PATH);
    // Empty without a file, so that deleting it removes what it added
    let manifest = if manifest_path.is_file() {
        serde_yaml::from_str(&std::fs::read_to_string(&manifest_path)?)?
    } else {
        ProductManifest::default()
    };
    let all_nodes = store.list_nodes()?;
    let now = unix_now();

    let mut new_nodes: HashMap<String, Node> = HashMap::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut ext_links: Vec<ExternalLink> = Vec::new();

    for f in &manifest.features {
        let fid = format!("feature::{}", f.id);
        let mut fnode = Node::new(
            fid.clone(),
            NodeKind::Feature,
            f.name.clone(),
            format!("feature::{}", f.id),
            PRODUCT_MANIFEST_PATH,
            1,
            1,
        );
        fnode.docstring = f.description.clone();
        fnode.metrics_json = serde_json::json!({
            "owner": f.owner,
            "status": f.status
        })
        .to_string();
        new_nodes.insert(fid.clone(), fnode);

        for fl in &f.flags {
            let fl_id = format!("flag::{fl}");
            new_nodes.entry(fl_id.clone()).or_insert_with(|| {
                Node::new(
                    fl_id.clone(),
                    NodeKind::FeatureFlag,
                    fl.clone(),
                    format!("flag::{fl}"),
                    PRODUCT_MANIFEST_PATH,
                    1,
                    1,
                )
            });
            edges.push(Edge::new(
                fid.clone(),
                fl_id,
                EdgeKind::GatedBy,
                Provenance::ProductManifest,
                1.0,
                0,
            ));
        }

        for tk in &f.tickets {
            let tid = format!("ticket::{tk}");
            new_nodes.entry(tid.clone()).or_insert_with(|| {
                Node::new(
                    tid.clone(),
                    NodeKind::Ticket,
                    tk.clone(),
                    format!("ticket::manifest::{tk}"),
                    PRODUCT_MANIFEST_PATH,
                    1,
                    1,
                )
            });
            edges.push(Edge::new(
                fid.clone(),
                tid,
                EdgeKind::TrackedBy,
                Provenance::ProductManifest,
                1.0,
                0,
            ));
        }

        for d in &f.designs {
            let prov = if d.provider.is_empty() {
                infer_provider_from_url(&d.url)
            } else {
                d.provider.clone()
            };
            let slug: String = d
                .name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let pid = format!("proto::{prov}::{slug}");
            new_nodes.entry(pid.clone()).or_insert_with(|| {
                let mut n = Node::new(
                    pid.clone(),
                    NodeKind::Prototype,
                    d.name.clone(),
                    format!("proto::{prov}::{slug}"),
                    PRODUCT_MANIFEST_PATH,
                    1,
                    1,
                );
                n.signature = d.url.clone();
                n.metrics_json = serde_json::json!({
                    "provider": prov,
                    "url": d.url
                })
                .to_string();
                n
            });
            edges.push(Edge::new(
                fid.clone(),
                pid.clone(),
                EdgeKind::DesignedIn,
                Provenance::ProductManifest,
                1.0,
                0,
            ));
            ext_links.push(ExternalLink {
                id: format!("ext::manifest::{prov}::{slug}"),
                node_id: fid.clone(),
                provider: prov,
                external_id: slug,
                title: d.name.clone(),
                status: "linked".into(),
                priority: String::new(),
                epic: String::new(),
                url: d.url.clone(),
                metadata_json: serde_json::json!({ "design_node_id": pid }).to_string(),
                updated_at: now,
            });
        }

        for s in &f.specs {
            let slug: String = s
                .title
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let rid = format!("req::{slug}");
            new_nodes.entry(rid.clone()).or_insert_with(|| {
                let mut n = Node::new(
                    rid.clone(),
                    NodeKind::Requirement,
                    s.title.clone(),
                    format!("req::{slug}"),
                    s.url.clone(),
                    1,
                    1,
                );
                n.signature = s.url.clone();
                n
            });
            edges.push(Edge::new(
                fid.clone(),
                rid,
                EdgeKind::SpecifiedBy,
                Provenance::ProductManifest,
                1.0,
                0,
            ));
        }

        // Selectors are resolved on every run, so they survive renamed files
        for n in &all_nodes {
            if matches_selectors(n, &f.selectors) {
                edges.push(Edge::new(
                    n.id.clone(),
                    fid.clone(),
                    EdgeKind::ImplementsFeature,
                    Provenance::ProductManifest,
                    1.0,
                    n.start_line,
                ));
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

fn is_only_in_manifest(n: &Node) -> bool {
    // Requirements are located at the URL of their spec
    n.file_path == PRODUCT_MANIFEST_PATH || n.qualified_name.starts_with("req::")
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

/// Appends a UI-created link (symbol -> Feature / Prototype / Ticket) into `.codegraph/product.yaml`.
pub fn append_product_link(
    repo_root: &Path,
    feature_id: &str,
    feature_name: &str,
    symbol_or_path: Option<&str>,
    ticket_id: Option<&str>,
    design_url: Option<&str>,
) -> Result<ProductManifest> {
    let manifest_path = repo_root.join(PRODUCT_MANIFEST_PATH);
    let mut manifest = if manifest_path.is_file() {
        serde_yaml::from_str::<ProductManifest>(&std::fs::read_to_string(&manifest_path)?)?
    } else {
        ProductManifest {
            version: 1,
            features: Vec::new(),
        }
    };

    let feat = if let Some(existing) = manifest.features.iter_mut().find(|f| f.id == feature_id) {
        existing
    } else {
        manifest.features.push(FeatureSpec {
            id: feature_id.to_string(),
            name: feature_name.to_string(),
            status: "active".into(),
            ..Default::default()
        });
        manifest.features.last_mut().unwrap()
    };

    if let Some(sym) = symbol_or_path {
        if !sym.is_empty() && !feat.selectors.symbols.contains(&sym.to_string()) {
            feat.selectors.symbols.push(sym.to_string());
        }
    }
    if let Some(tk) = ticket_id {
        if !tk.is_empty() && !feat.tickets.contains(&tk.to_string()) {
            feat.tickets.push(tk.to_string());
        }
    }
    if let Some(url) = design_url {
        if !url.is_empty() && !feat.designs.iter().any(|d| d.url == url) {
            feat.designs.push(DesignRef {
                name: format!("{} Design", feature_name),
                provider: infer_provider_from_url(url),
                url: url.to_string(),
                kind: "prototype".into(),
            });
        }
    }

    if let Some(parent) = manifest_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&manifest_path, serde_yaml::to_string(&manifest)?)?;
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
        if let Ok(m) = serde_json::from_str::<serde_json::Value>(&n.metrics_json) {
            if let Some(tid) = m.get("testid").and_then(|v| v.as_str()) {
                if sel.ui_testids.iter().any(|t| t.eq_ignore_ascii_case(tid)) {
                    return true;
                }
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

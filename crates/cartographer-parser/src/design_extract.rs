//! Links code to the designs that it implements, as sources, prototypes and token files show them.

use crate::design_text::{
    code_connect, collect_token_paths, design_id_and_label, design_provider, html_button_labels, html_testids, html_title,
    story_component, urls_in,
};
use crate::enrich::{by_file, changed_files, metric, owner_of_line};
use crate::extract::file_node_id;
use crate::indexer::{mtime_ns, relative_path, walk_repo};
use crate::literals::SourceText;
use crate::source::read_source;
use anyhow::Result;
use cartographer_store::names::{is_project_file, project_file, SYNCED_DESIGNS};
use cartographer_store::{unix_now, Edge, EdgeKind, ExternalLink, FileRecord, GraphStore, Node, NodeKind, Provenance};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

/// The nodes that come from prototypes and token files, which are read together
const IS_LOCAL_DESIGN: &str = "kind IN ('prototype', 'design_component')
    AND (id LIKE 'proto::claude_artifact::%' OR id LIKE 'proto::local_prototype::%' OR id LIKE 'design_comp::token::%')";

pub(crate) const DESIGN_TOKEN_FILES: [&str; 2] = ["tokens.json", "design-tokens.json"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomDesignPattern {
    pub provider: String,
    pub host_contains: String,
}

#[derive(Debug, Clone)]
pub struct DesignExtractConfig {
    pub prototype_dirs: Vec<String>,
    pub custom_url_patterns: Vec<CustomDesignPattern>,
}

impl Default for DesignExtractConfig {
    fn default() -> Self {
        Self {
            prototype_dirs: vec![
                "prototypes".into(),
                "designs".into(),
                "mockups".into(),
            ],
            custom_url_patterns: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DesignExtractReport {
    pub prototypes_found: usize,
    pub design_components_found: usize,
    pub design_edges_added: usize,
    pub active_providers: Vec<String>,
    pub active_tiers: Vec<String>,
}

/// Tier-Adaptive, Tool-Agnostic Prototype & Design Extractor (`Provenance::DesignSync`):
/// - Tier 1 (Universal / Free): Inline Figma/Framer/Claude Artifact/Penpot/custom URLs,
///   Storybook `parameters.design`, and local HTML/JSX/TSX prototype artifacts (e.g. Claude Artifacts).
/// - Tier 3 (Opportunistic Paid/Enterprise): Figma Code Connect (`*.figma.*`) and Design Tokens (`tokens.json`).
pub fn extract_design_layer(
    repo_root: &Path,
    store: &mut GraphStore,
    cfg: &DesignExtractConfig,
) -> Result<DesignExtractReport> {
    let files = store.list_files()?;
    let mut to_scan = changed_files(store, &files)?;
    let prototypes = find_prototypes(repo_root, &cfg.prototype_dirs);
    let signature = local_design_signature(repo_root, &prototypes);
    let is_local_changed = store.get_meta("design_proto_sig")?.as_deref() != Some(signature.as_str());
    // Nothing changed, but deleted files can leave nodes behind
    if to_scan.is_empty() && !is_local_changed {
        prune_dangling_design_links(store)?;
        return query_design_report(store);
    }

    let is_full_refresh = to_scan.len() == files.len();
    let is_any_ui_changed = to_scan.iter().any(|f| has_extension(&f.path, &[".tsx", ".jsx"]));
    if !to_scan.is_empty() && !is_full_refresh {
        // These files link to components in other files, whose links are dropped when they change
        let changed: HashSet<&str> = to_scan.iter().map(|f| f.path.as_str()).collect();
        let links_elsewhere = |f: &&FileRecord| is_code_connect(&f.path) || is_story(&f.path);
        to_scan.extend(files.iter().filter(links_elsewhere).filter(|f| !changed.contains(f.path.as_str())));
        // The first file by path becomes the location of a design
        to_scan.sort_by(|a, b| a.path.cmp(&b.path));
    }

    let existing_nodes = store.list_nodes()?;
    let mut designs = Designs::new(&existing_nodes, &cfg.custom_url_patterns);
    for f in &to_scan {
        if let Some(content) = read_source(&repo_root.join(&f.path)) {
            designs.add_source(&f.path, &content);
        }
    }
    let is_local_scanned = is_full_refresh || is_local_changed || is_any_ui_changed;
    if is_local_scanned {
        for path in &prototypes {
            if let Some(content) = read_source(&repo_root.join(path)) {
                designs.add_prototype(path, &content);
            }
        }
        for path in DESIGN_TOKEN_FILES {
            let tokens = std::fs::read_to_string(repo_root.join(path)).ok();
            if let Some(tokens) = tokens.and_then(|text| serde_json::from_str(&text).ok()) {
                designs.add_tokens(path, &tokens);
            }
        }
    }
    let Designs { nodes, edges, links, .. } = designs;

    let tx = store.conn_mut().transaction()?;
    if is_local_scanned {
        tx.execute("DELETE FROM external_links WHERE json_extract(metadata_json, '$.matched_testid') IS NOT NULL", [])?;
    }
    if is_full_refresh {
        // Synced designs have another source and stay. Their links have no line.
        tx.execute(
            "DELETE FROM nodes WHERE kind IN ('prototype', 'design_component') AND file_path != ?1",
            [project_file(repo_root, SYNCED_DESIGNS)],
        )?;
        tx.execute("DELETE FROM edges WHERE provenance = 'DESIGN_SYNC' AND line > 0", [])?;
    } else {
        let mut delete_edges = tx.prepare_cached(
            "DELETE FROM edges WHERE provenance = 'DESIGN_SYNC' AND json_extract(metadata_json, '$.found_in') = ?1",
        )?;
        for f in &to_scan {
            delete_edges.execute([&f.path])?;
        }
        if is_local_scanned {
            let local_designs = format!("SELECT id FROM nodes WHERE {IS_LOCAL_DESIGN}");
            let of_local = format!("provenance = 'DESIGN_SYNC' AND line > 0 AND dst_id IN ({local_designs})");
            tx.execute(&format!("DELETE FROM edges WHERE {of_local}"), [])?;
            tx.execute(&format!("DELETE FROM nodes WHERE {IS_LOCAL_DESIGN}"), [])?;
        }
    }
    GraphStore::upsert_first_uses_in_tx(&tx, nodes.into_values(), |known| is_project_file(&known.file_path, SYNCED_DESIGNS))?;
    GraphStore::upsert_edges_in_tx(&tx, &edges)?;
    GraphStore::upsert_external_links_in_tx(&tx, &links)?;
    tx.commit()?;

    store.set_meta("design_proto_sig", &signature)?;
    prune_dangling_design_links(store)?;
    query_design_report(store)
}

/// The designs that the scanned files show, and what is needed to link them.
struct Designs<'a> {
    nodes: HashMap<String, Node>,
    edges: Vec<Edge>,
    links: Vec<ExternalLink>,
    symbols: HashMap<&'a str, Vec<&'a Node>>,
    symbol_by_name: HashMap<&'a str, &'a str>,
    /// Both by the lowercase text
    element_by_testid: HashMap<String, &'a str>,
    element_by_label: HashMap<String, &'a str>,
    url_patterns: &'a [CustomDesignPattern],
    now: i64,
}

impl<'a> Designs<'a> {
    fn new(existing_nodes: &'a [Node], url_patterns: &'a [CustomDesignPattern]) -> Self {
        // Routes, tickets and concepts have a place in a file too, but are not what a design shows
        let is_shown = |n: &&Node| n.kind.is_code_symbol() || matches!(n.kind, NodeKind::UiSurface | NodeKind::UiElement);
        let mut designs = Self {
            nodes: HashMap::new(),
            edges: Vec::new(),
            links: Vec::new(),
            symbols: by_file(existing_nodes.iter().filter(is_shown)),
            symbol_by_name: HashMap::new(),
            element_by_testid: HashMap::new(),
            element_by_label: HashMap::new(),
            url_patterns,
            now: unix_now(),
        };
        for n in existing_nodes.iter().filter(is_shown) {
            if n.kind != NodeKind::UiElement {
                designs.symbol_by_name.entry(&n.name).or_insert(&n.id);
                continue;
            }
            designs.element_by_label.insert(n.name.to_ascii_lowercase(), &n.id);
            if let Some(testid) = metric(n, "testid") {
                designs.element_by_testid.insert(testid.to_ascii_lowercase(), &n.id);
            }
        }
        designs
    }

    fn add_source(&mut self, path: &str, content: &str) {
        let connected = if is_code_connect(path) { code_connect(content) } else { None };
        match connected {
            Some((component, url, line)) => self.add_code_connect(path, component, url, line),
            None => self.add_urls(path, content),
        }
    }

    fn add_code_connect(&mut self, path: &str, component: &str, url: &str, line: i64) {
        let (design, label) = design_id_and_label("figma", url);
        let id = format!("design_comp::figma::{design}");
        self.nodes.entry(id.clone()).or_insert_with_key(|id| {
            let title = format!("Figma: {component} ({label})");
            let name = format!("figma::code_connect::{design}");
            let mut node = Node::new(id, NodeKind::DesignComponent, title, name, path, line, line);
            node.signature = url.to_string();
            node.metrics_json = design_details("figma", "figma_code_connect", url, &design);
            node
        });
        let owner = self.symbol_by_name.get(component).map_or_else(|| file_node_id(path), |id| id.to_string());
        self.edges.push(link_found_in(path, &owner, &id, 1.0, line));
        self.links.push(ExternalLink {
            id: format!("ext::figma::cc::{design}"),
            title: format!("{component} (Code Connect)"),
            status: "connected".into(),
            url: url.to_string(),
            metadata_json: serde_json::json!({ "tier": "figma_code_connect", "design_node_id": id }).to_string(),
            ..self.external_link(owner, "figma", design)
        });
    }

    /// Links to Figma, Framer, Claude, Penpot or a configured provider
    fn add_urls(&mut self, path: &str, content: &str) {
        let component = if is_story(path) { story_component(content) } else { None };
        let (tier, confidence) = if component.is_some() { ("storybook_design", 0.95) } else { ("inline_design_url", 0.90) };
        let text = SourceText::new(path, content);
        for (line_no, line_start, line) in text.lines() {
            for url in urls_in(line) {
                let Some(provider) = design_provider(url, self.url_patterns) else { continue };
                // A URL in a test's fixture string isn't a design of this product
                if line.find(url).is_some_and(|at| text.is_test_fixture(line_start + at)) {
                    continue;
                }
                let (design, label) = design_id_and_label(provider, url);
                let id = format!("proto::{provider}::{design}");
                self.nodes.entry(id.clone()).or_insert_with_key(|id| {
                    let title = format!("{}: {label}", capitalize(provider));
                    let mut node = Node::new(id, NodeKind::Prototype, title, id, path, line_no, line_no);
                    node.signature = url.to_string();
                    node.metrics_json = design_details(provider, tier, url, &design);
                    node
                });
                let symbols = self.symbols.get(path).map_or(&[][..], Vec::as_slice);
                let owner = component.and_then(|name| self.symbol_by_name.get(name)).map(|id| id.to_string());
                let owner = owner.unwrap_or_else(|| owner_of_line(symbols, path, line_no));
                self.edges.push(link_found_in(path, &owner, &id, confidence, line_no));
                self.links.push(ExternalLink {
                    id: format!("ext::{provider}::{design}::{}", owner.replace([':', '/'], "_")),
                    title: label,
                    url: url.to_string(),
                    metadata_json: serde_json::json!({ "design_node_id": id }).to_string(),
                    ..self.external_link(owner, provider, design)
                });
            }
        }
    }

    /// Links a local prototype to the UI elements that have the same `data-testid` or button label.
    fn add_prototype(&mut self, path: &str, content: &str) {
        let is_claude = path.to_ascii_lowercase().contains("artifact") || content.to_ascii_lowercase().contains("claude");
        let provider = if is_claude { "claude_artifact" } else { "local_prototype" };
        let title = html_title(content).unwrap_or_else(|| path.rsplit('/').next().unwrap_or(path));
        let id = format!("proto::{provider}::{path}");
        let lines = content.lines().count().max(1) as i64;
        let mut node = Node::new(&id, NodeKind::Prototype, title, &id, path, 1, lines);
        node.docstring = format!("Local prototype artifact ({provider}) at {path}");
        node.metrics_json =
            serde_json::json!({ "provider": provider, "tier": "local_prototype_artifacts", "path": path }).to_string();
        self.nodes.insert(id.clone(), node);

        let mut linked: HashSet<&str> = HashSet::new();
        let designed_in = |element: &str, confidence: f64| {
            Edge::new(element, &id, EdgeKind::DesignedIn, Provenance::DesignSync, confidence, 1)
        };
        for testid in html_testids(content) {
            let element = self.element_by_testid.get(&testid.to_ascii_lowercase()).copied();
            let Some(element) = element.filter(|element| linked.insert(element)) else { continue };
            self.edges.push(designed_in(element, 0.95));
            self.links.push(ExternalLink {
                id: format!("ext::{provider}::{}::{testid}", path.replace('/', "_")),
                title: title.to_string(),
                url: path.to_string(),
                metadata_json: serde_json::json!({ "matched_testid": testid, "design_node_id": id }).to_string(),
                ..self.external_link(element.to_string(), provider, path.to_string())
            });
        }
        for label in html_button_labels(content) {
            let element = self.element_by_label.get(&label.to_ascii_lowercase()).copied();
            if let Some(element) = element.filter(|element| linked.insert(element)) {
                self.edges.push(designed_in(element, 0.85));
            }
        }
    }

    fn add_tokens(&mut self, path: &str, tokens: &serde_json::Value) {
        let mut names = Vec::new();
        collect_token_paths(tokens, "", &mut names);
        for name in names {
            self.nodes.entry(format!("design_comp::token::{name}")).or_insert_with_key(|id| {
                let mut node = Node::new(id, NodeKind::DesignComponent, &name, format!("token::{name}"), path, 1, 1);
                node.metrics_json = serde_json::json!({ "provider": "design_tokens", "tier": "design_tokens" }).to_string();
                node
            });
        }
    }

    /// A link without what only one kind of design has
    fn external_link(&self, node_id: String, provider: &str, external_id: String) -> ExternalLink {
        ExternalLink {
            id: String::new(),
            node_id,
            provider: provider.to_string(),
            external_id,
            title: String::new(),
            status: "linked".into(),
            priority: String::new(),
            epic: String::new(),
            url: String::new(),
            metadata_json: String::new(),
            updated_at: self.now,
        }
    }
}

fn design_details(provider: &str, tier: &str, url: &str, design: &str) -> String {
    serde_json::json!({ "provider": provider, "tier": tier, "url": url, "external_id": design }).to_string()
}

/// A story or Code Connect file links a component of another file, so the edge itself has to say which
/// file it comes from.
fn link_found_in(path: &str, src_id: &str, design_id: &str, confidence: f64, line: i64) -> Edge {
    let edge = Edge::new(src_id, design_id, EdgeKind::DesignedIn, Provenance::DesignSync, confidence, line);
    Edge { metadata_json: serde_json::json!({ "found_in": path }).to_string(), ..edge }
}

/// Another text whenever a prototype or token file changes.
fn local_design_signature(repo_root: &Path, prototypes: &[String]) -> String {
    let changed_at = |path: &str| std::fs::metadata(repo_root.join(path)).map_or(0, |meta| mtime_ns(&meta));
    let tokens = DESIGN_TOKEN_FILES.into_iter().filter(|path| repo_root.join(path).is_file());
    let stamps: Vec<String> =
        prototypes.iter().map(String::as_str).chain(tokens).map(|path| format!("{path}:{}", changed_at(path))).collect();
    blake3::hash(stamps.join("|").as_bytes()).to_hex().to_string()
}

fn prune_dangling_design_links(store: &mut GraphStore) -> Result<()> {
    store.conn().execute(
        r#"
        DELETE FROM edges
        WHERE provenance = 'DESIGN_SYNC'
          AND (src_id NOT IN (SELECT id FROM nodes) OR dst_id NOT IN (SELECT id FROM nodes)
               OR json_extract(metadata_json, '$.found_in') NOT IN (SELECT path FROM files))
        "#,
        [],
    )?;
    // The links to designs that sources and prototypes contain stand beside such an edge. The others
    // come from the product manifest and the synced designs, which replace their own.
    store.conn().execute(
        r#"
        DELETE FROM external_links
        WHERE json_extract(metadata_json, '$.design_node_id') IS NOT NULL
          AND id NOT LIKE 'ext::manifest::%' AND id NOT LIKE 'ext::design::%'
          AND NOT EXISTS (
            SELECT 1 FROM edges e
            WHERE e.provenance = 'DESIGN_SYNC' AND e.src_id = node_id
              AND e.dst_id = json_extract(external_links.metadata_json, '$.design_node_id')
          )
        "#,
        [],
    )?;
    Ok(())
}

fn query_design_report(store: &GraphStore) -> Result<DesignExtractReport> {
    let prototypes = store.list_nodes_by_kind(&NodeKind::Prototype)?;
    let components = store.list_nodes_by_kind(&NodeKind::DesignComponent)?;
    let design_edges_added =
        store.conn().query_row("SELECT COUNT(*) FROM edges WHERE provenance = 'DESIGN_SYNC'", [], |r| r.get(0))?;
    let all = |key: &str| {
        let texts = prototypes.iter().chain(&components).filter_map(|n| metric(n, key)).filter(|text| !text.is_empty());
        texts.collect::<BTreeSet<String>>().into_iter().collect()
    };
    Ok(DesignExtractReport {
        prototypes_found: prototypes.len(),
        design_components_found: components.len(),
        design_edges_added,
        active_providers: all("provider"),
        active_tiers: all("tier"),
    })
}

fn is_code_connect(path: &str) -> bool {
    path.to_ascii_lowercase().contains(".figma.")
}

fn is_story(path: &str) -> bool {
    path.to_ascii_lowercase().contains(".stories.")
}

fn has_extension(path: &str, extensions: &[&str]) -> bool {
    let path = path.to_ascii_lowercase();
    extensions.iter().any(|extension| path.ends_with(extension))
}

fn find_prototypes(repo_root: &Path, prototype_dirs: &[String]) -> Vec<String> {
    let files = walk_repo(repo_root).filter_map(|entry| relative_path(repo_root, entry.path()));
    let mut prototypes: Vec<String> = files.filter(|path| is_prototype_file(path, prototype_dirs)).collect();
    prototypes.sort();
    prototypes
}

pub(crate) fn is_prototype_file(path: &str, prototype_dirs: &[String]) -> bool {
    let lowercase = path.to_ascii_lowercase();
    let is_in = |dir: &String| lowercase.strip_prefix(&dir.to_ascii_lowercase()).is_some_and(|rest| rest.starts_with('/'));
    has_extension(path, &[".html", ".htm", ".tsx", ".jsx"])
        && (lowercase.contains(".artifact.") || prototype_dirs.iter().any(is_in))
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

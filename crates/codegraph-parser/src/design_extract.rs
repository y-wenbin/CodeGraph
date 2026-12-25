use anyhow::Result;
use codegraph_store::{
    unix_now, Edge, EdgeKind, ExternalLink, GraphStore, Node, NodeKind, Provenance,
};
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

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
    let enriched = store.list_file_enriched_hashes()?;
    let dirty_files: Vec<_> = files
        .iter()
        .filter(|f| enriched.get(&f.path).map(|s| s.as_str()) != Some(f.content_hash.as_str()))
        .collect();

    let local_proto_files = discover_local_prototype_files(repo_root, &cfg.prototype_dirs);
    let proto_sig = compute_local_design_signature(repo_root, &local_proto_files);
    let prev_proto_sig = store.get_meta("design_proto_sig")?;
    let proto_changed = prev_proto_sig.as_deref() != Some(proto_sig.as_str());
    let any_dirty_ui = dirty_files.iter().any(|f| {
        let low = f.path.to_ascii_lowercase();
        low.ends_with(".tsx") || low.ends_with(".jsx")
    });

    // Fast path: nothing dirty and local prototypes/tokens unchanged -> prune dangling & return live report
    if dirty_files.is_empty() && !proto_changed {
        prune_dangling_design_edges(store)?;
        return query_design_report(store);
    }

    let full_refresh = dirty_files.len() == files.len();
    let dirty_paths: HashSet<&str> = dirty_files.iter().map(|f| f.path.as_str()).collect();
    // Always re-scan cross-file design linkers (*.figma.*, *.stories.*) when any source file changes
    // so editing a component never drops its Figma Code Connect or Storybook DESIGNED_IN edges.
    let mut scanned_paths: HashSet<&str> = dirty_paths.clone();
    let mut files_to_scan = dirty_files.clone();
    if !dirty_files.is_empty() && !full_refresh {
        for f in &files {
            let low = f.path.to_ascii_lowercase();
            if (low.contains(".figma.") || low.contains(".stories."))
                && scanned_paths.insert(f.path.as_str())
            {
                files_to_scan.push(f);
            }
        }
    }
    let existing_nodes = store.list_nodes()?;
    let now = unix_now();

    let mut symbols_by_file: HashMap<String, Vec<&Node>> = HashMap::new();
    let mut symbol_by_name: HashMap<String, String> = HashMap::new();
    let mut ui_by_testid: HashMap<String, String> = HashMap::new();
    let mut ui_by_label: HashMap<String, String> = HashMap::new();

    for n in &existing_nodes {
        if matches!(n.kind, NodeKind::Prototype | NodeKind::DesignComponent) {
            continue;
        }
        symbols_by_file.entry(n.file_path.clone()).or_default().push(n);
        if !matches!(n.kind, NodeKind::File | NodeKind::UiElement) {
            symbol_by_name
                .entry(n.name.clone())
                .or_insert_with(|| n.id.clone());
        }
        if n.kind == NodeKind::UiElement {
            ui_by_label.insert(n.name.to_ascii_lowercase(), n.id.clone());
            if let Ok(m) = serde_json::from_str::<serde_json::Value>(&n.metrics_json) {
                if let Some(tid) = m.get("testid").and_then(|v| v.as_str()) {
                    ui_by_testid.insert(tid.to_ascii_lowercase(), n.id.clone());
                }
            }
        }
    }

    let mut design_nodes: HashMap<String, Node> = HashMap::new();
    let mut design_edges: Vec<Edge> = Vec::new();
    let mut ext_links: Vec<ExternalLink> = Vec::new();

    // 1. Scan dirty files + cross-file design linkers (*.figma.*, *.stories.*):
    //    - Tier 3: Figma Code Connect (`figma.connect(...)`)
    //    - Tier 1: Storybook `parameters.design` + inline Figma/Framer/Claude/Penpot/custom URLs
    for f in &files_to_scan {
        let abs = repo_root.join(&f.path);
        let Ok(content) = std::fs::read_to_string(&abs) else {
            continue;
        };
        let file_syms = symbols_by_file
            .get(&f.path)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        let low_path = f.path.to_ascii_lowercase();

        // Tier 3: Figma Code Connect (`*.figma.ts`, `*.figma.tsx`, `*.figma.swift`, `*.figma.kt`)
        if low_path.contains(".figma.") {
            if let Some((comp_name, url, line_no)) = parse_code_connect(&content) {
                let (ext_id, label) = parse_design_url_meta("figma", &url);
                let did = format!("design_comp::figma::{ext_id}");
                design_nodes.entry(did.clone()).or_insert_with(|| {
                    let mut n = Node::new(
                        did.clone(),
                        NodeKind::DesignComponent,
                        format!("Figma: {comp_name} ({label})"),
                        format!("figma::code_connect::{ext_id}"),
                        f.path.clone(),
                        line_no,
                        line_no,
                    );
                    n.signature = url.clone();
                    n.metrics_json = serde_json::json!({
                        "provider": "figma",
                        "tier": "figma_code_connect",
                        "url": url,
                        "external_id": ext_id
                    })
                    .to_string();
                    n
                });
                let src_id = symbol_by_name
                    .get(&comp_name)
                    .cloned()
                    .unwrap_or_else(|| format!("file::{}", f.path));
                design_edges.push(Edge::new(
                    src_id.clone(),
                    did.clone(),
                    EdgeKind::DesignedIn,
                    Provenance::DesignSync,
                    1.0,
                    line_no,
                ));
                ext_links.push(ExternalLink {
                    id: format!("ext::figma::cc::{ext_id}"),
                    node_id: src_id,
                    provider: "figma".into(),
                    external_id: ext_id,
                    title: format!("{comp_name} (Code Connect)"),
                    status: "connected".into(),
                    priority: String::new(),
                    epic: String::new(),
                    url,
                    metadata_json: serde_json::json!({ "tier": "figma_code_connect", "design_node_id": did }).to_string(),
                    updated_at: now,
                });
                continue;
            }
        }

        // Tier 1: Storybook design addon (`*.stories.*`)
        let story_comp = if low_path.contains(".stories.") {
            extract_storybook_component(&content)
        } else {
            None
        };

        // Tier 1: Scan lines for ANY supported prototype/design URL (Figma Free, Framer, Claude Artifacts, Penpot, Custom)
        for (idx, line) in content.lines().enumerate() {
            let line_no = idx as i64 + 1;
            for url in extract_urls_in_line(line) {
                let Some(provider) = classify_design_url(&url, &cfg.custom_url_patterns) else {
                    continue;
                };
                let (ext_id, label) = parse_design_url_meta(&provider, &url);
                let pid = format!("proto::{provider}::{ext_id}");
                let tier = if story_comp.is_some() {
                    "storybook_design"
                } else {
                    "inline_design_url"
                };

                design_nodes.entry(pid.clone()).or_insert_with(|| {
                    let mut n = Node::new(
                        pid.clone(),
                        NodeKind::Prototype,
                        format!("{}: {label}", capitalize(&provider)),
                        format!("proto::{provider}::{ext_id}"),
                        f.path.clone(),
                        line_no,
                        line_no,
                    );
                    n.signature = url.clone();
                    n.metrics_json = serde_json::json!({
                        "provider": provider,
                        "tier": tier,
                        "url": url,
                        "external_id": ext_id
                    })
                    .to_string();
                    n
                });

                let src_id = story_comp
                    .as_ref()
                    .and_then(|cname| symbol_by_name.get(cname).cloned())
                    .unwrap_or_else(|| find_enclosing_symbol(file_syms, &f.path, line_no));
                design_edges.push(Edge::new(
                    src_id.clone(),
                    pid.clone(),
                    EdgeKind::DesignedIn,
                    Provenance::DesignSync,
                    if story_comp.is_some() { 0.95 } else { 0.90 },
                    line_no,
                ));
                ext_links.push(ExternalLink {
                    id: format!("ext::{provider}::{ext_id}::{}", src_id.replace([':', '/'], "_")),
                    node_id: src_id,
                    provider: provider.clone(),
                    external_id: ext_id,
                    title: label,
                    status: "linked".into(),
                    priority: String::new(),
                    epic: String::new(),
                    url,
                    metadata_json: serde_json::json!({ "design_node_id": pid }).to_string(),
                    updated_at: now,
                });
            }
        }
    }

    // 2. Tier 1: Local Prototype Artifacts & Tier 3 Design Tokens (only when prototypes/tokens or UI changed)
    let rescan_local_protos = full_refresh || proto_changed || any_dirty_ui;
    if rescan_local_protos {
        for proto_file in &local_proto_files {
            let abs = repo_root.join(proto_file);
            let Ok(content) = std::fs::read_to_string(&abs) else {
                continue;
            };
            let is_claude = proto_file.to_ascii_lowercase().contains("artifact")
                || content.to_ascii_lowercase().contains("claude");
            let provider = if is_claude {
                "claude_artifact"
            } else {
                "local_prototype"
            };

            let title = extract_html_title(&content).unwrap_or_else(|| {
                proto_file
                    .rsplit('/')
                    .next()
                    .unwrap_or(proto_file)
                    .to_string()
            });
            let pid = format!("proto::{provider}::{proto_file}");
            let mut pnode = Node::new(
                pid.clone(),
                NodeKind::Prototype,
                title.clone(),
                format!("proto::{provider}::{proto_file}"),
                proto_file.clone(),
                1,
                content.lines().count().max(1) as i64,
            );
            pnode.docstring = format!("Local prototype artifact ({provider}) at {proto_file}");
            pnode.metrics_json = serde_json::json!({
                "provider": provider,
                "tier": "local_prototype_artifacts",
                "path": proto_file
            })
            .to_string();
            design_nodes.insert(pid.clone(), pnode);

            // Auto-link local prototype to production UI elements matching `data-testid` or button labels
            let mut matched_targets = HashSet::new();
            for tid in extract_html_testids(&content) {
                if let Some(ui_id) = ui_by_testid.get(&tid.to_ascii_lowercase()) {
                    if matched_targets.insert(ui_id.clone()) {
                        design_edges.push(Edge::new(
                            ui_id.clone(),
                            pid.clone(),
                            EdgeKind::DesignedIn,
                            Provenance::DesignSync,
                            0.95,
                            1,
                        ));
                        ext_links.push(ExternalLink {
                            id: format!("ext::{provider}::{}::{}", proto_file.replace('/', "_"), tid),
                            node_id: ui_id.clone(),
                            provider: provider.into(),
                            external_id: proto_file.clone(),
                            title: title.clone(),
                            status: "linked".into(),
                            priority: String::new(),
                            epic: String::new(),
                            url: proto_file.clone(),
                            metadata_json: serde_json::json!({ "matched_testid": tid, "design_node_id": pid }).to_string(),
                            updated_at: now,
                        });
                    }
                }
            }
            for lbl in extract_html_button_labels(&content) {
                if let Some(ui_id) = ui_by_label.get(&lbl.to_ascii_lowercase()) {
                    if matched_targets.insert(ui_id.clone()) {
                        design_edges.push(Edge::new(
                            ui_id.clone(),
                            pid.clone(),
                            EdgeKind::DesignedIn,
                            Provenance::DesignSync,
                            0.85,
                            1,
                        ));
                    }
                }
            }
        }

        // 3. Tier 3: Optional Design Tokens (`tokens.json` / `design-tokens.json`)
        for tok_file in ["tokens.json", "design-tokens.json"] {
            let abs = repo_root.join(tok_file);
            if abs.is_file() {
                if let Ok(raw) = std::fs::read_to_string(&abs) {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                        let mut keys = Vec::new();
                        collect_token_paths(&val, "", &mut keys);
                        for k in keys.into_iter().take(100) {
                            let tid = format!("design_comp::token::{k}");
                            design_nodes.entry(tid.clone()).or_insert_with(|| {
                                let mut n = Node::new(
                                    tid,
                                    NodeKind::DesignComponent,
                                    k.clone(),
                                    format!("token::{k}"),
                                    tok_file.to_string(),
                                    1,
                                    1,
                                );
                                n.metrics_json = serde_json::json!({
                                    "provider": "design_tokens",
                                    "tier": "design_tokens"
                                })
                                .to_string();
                                n
                            });
                        }
                    }
                }
            }
        }
    }

    // Persist freshly extracted design nodes & edges atomically
    let nodes_vec: Vec<Node> = design_nodes.into_values().collect();
    {
        let tx = store.conn_mut().transaction()?;
        if full_refresh {
            // Preserve design.json snapshot nodes while clearing source/local extracted design nodes
            tx.execute(
                "DELETE FROM nodes WHERE kind IN ('prototype', 'design_component') AND file_path != '.codegraph/design.json'",
                [],
            )?;
            tx.execute("DELETE FROM edges WHERE provenance = 'DESIGN_SYNC'", [])?;
        } else {
            {
                let mut del_edges = tx.prepare_cached(
                    r#"
                    DELETE FROM edges
                    WHERE provenance = 'DESIGN_SYNC'
                      AND (
                        src_id IN (SELECT id FROM nodes WHERE file_path = ?1)
                        OR dst_id IN (SELECT id FROM nodes WHERE file_path = ?1 AND kind IN ('prototype', 'design_component'))
                      )
                    "#,
                )?;
                let mut del_nodes = tx.prepare_cached(
                    "DELETE FROM nodes WHERE file_path = ?1 AND kind IN ('prototype', 'design_component')",
                )?;
                for p in &scanned_paths {
                    del_edges.execute([*p])?;
                    del_nodes.execute([*p])?;
                }
            }
            if rescan_local_protos {
                tx.execute(
                    r#"
                    DELETE FROM edges
                    WHERE provenance = 'DESIGN_SYNC'
                      AND dst_id IN (
                        SELECT id FROM nodes
                        WHERE kind IN ('prototype', 'design_component')
                          AND (id LIKE 'proto::claude_artifact::%' OR id LIKE 'proto::local_prototype::%' OR id LIKE 'design_comp::token::%')
                      )
                    "#,
                    [],
                )?;
                tx.execute(
                    r#"
                    DELETE FROM nodes
                    WHERE kind IN ('prototype', 'design_component')
                      AND (id LIKE 'proto::claude_artifact::%' OR id LIKE 'proto::local_prototype::%' OR id LIKE 'design_comp::token::%')
                    "#,
                    [],
                )?;
            }
        }

        GraphStore::upsert_nodes_in_tx(&tx, &nodes_vec)?;
        GraphStore::upsert_edges_in_tx(&tx, &design_edges)?;
        GraphStore::upsert_external_links_in_tx(&tx, &ext_links)?;

        tx.commit()?;
    }

    store.set_meta("design_proto_sig", &proto_sig)?;
    prune_dangling_design_edges(store)?;
    query_design_report(store)
}

fn compute_local_design_signature(repo_root: &Path, local_proto_files: &[String]) -> String {
    let mut parts = Vec::with_capacity(local_proto_files.len() + 2);
    for rel in local_proto_files {
        let mtime = std::fs::metadata(repo_root.join(rel))
            .and_then(|m| m.modified())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).map_err(std::io::Error::other))
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        parts.push(format!("{rel}:{mtime}"));
    }
    for tok_file in ["tokens.json", "design-tokens.json"] {
        let abs = repo_root.join(tok_file);
        if abs.is_file() {
            let mtime = std::fs::metadata(&abs)
                .and_then(|m| m.modified())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).map_err(std::io::Error::other))
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            parts.push(format!("{tok_file}:{mtime}"));
        }
    }
    blake3::hash(parts.join("|").as_bytes()).to_hex().to_string()
}

fn prune_dangling_design_edges(store: &mut GraphStore) -> Result<()> {
    store.conn().execute(
        r#"
        DELETE FROM edges
        WHERE provenance = 'DESIGN_SYNC'
          AND (src_id NOT IN (SELECT id FROM nodes) OR dst_id NOT IN (SELECT id FROM nodes))
        "#,
        [],
    )?;
    Ok(())
}

fn query_design_report(store: &GraphStore) -> Result<DesignExtractReport> {
    let protos = store.list_nodes_by_kind(&NodeKind::Prototype)?;
    let comps = store.list_nodes_by_kind(&NodeKind::DesignComponent)?;
    let design_edges_added: usize = store.conn().query_row(
        "SELECT COUNT(*) FROM edges WHERE provenance = 'DESIGN_SYNC'",
        [],
        |r| r.get(0),
    )?;
    let mut providers_seen: HashSet<String> = HashSet::new();
    let mut tiers_seen: HashSet<String> = HashSet::new();
    for n in protos.iter().chain(comps.iter()) {
        if let Ok(m) = serde_json::from_str::<serde_json::Value>(&n.metrics_json) {
            if let Some(p) = m.get("provider").and_then(|v| v.as_str()) {
                if !p.is_empty() {
                    providers_seen.insert(p.to_string());
                }
            }
            if let Some(t) = m.get("tier").and_then(|v| v.as_str()) {
                if !t.is_empty() {
                    tiers_seen.insert(t.to_string());
                }
            }
        }
    }
    let mut active_providers: Vec<String> = providers_seen.into_iter().collect();
    active_providers.sort();
    let mut active_tiers: Vec<String> = tiers_seen.into_iter().collect();
    active_tiers.sort();

    Ok(DesignExtractReport {
        prototypes_found: protos.len(),
        design_components_found: comps.len(),
        design_edges_added,
        active_providers,
        active_tiers,
    })
}

fn parse_code_connect(content: &str) -> Option<(String, String, i64)> {
    for (idx, line) in content.lines().enumerate() {
        if let Some(pos) = line.find("figma.connect(") {
            let line_no = idx as i64 + 1;
            let slice = &content[content.lines().take(idx).map(|l| l.len() + 1).sum::<usize>() + pos..];
            let after = slice.strip_prefix("figma.connect(")?;
            let comp = after
                .split(',')
                .next()?
                .trim()
                .trim_end_matches(".self")
                .to_string();
            let url = extract_urls_in_line(slice).into_iter().next()?;
            if !comp.is_empty() {
                return Some((comp, url, line_no));
            }
        }
    }
    None
}

fn extract_storybook_component(content: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("component:") {
            let ident: String = rest
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !ident.is_empty() {
                return Some(ident);
            }
        }
    }
    None
}

fn extract_urls_in_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(pos) = rest.find("https://") {
        let cand = &rest[pos..];
        let end = cand
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '"' | '\'' | '`' | ')' | ']' | '>' | ',' | ';')
            })
            .unwrap_or(cand.len());
        let url = &cand[..end];
        if url.len() > "https://".len() {
            out.push(url.to_string());
        }
        rest = &cand[end..];
    }
    out
}

fn classify_design_url(url: &str, custom: &[CustomDesignPattern]) -> Option<String> {
    let low = url.to_ascii_lowercase();
    if low.contains("figma.com/design/")
        || low.contains("figma.com/file/")
        || low.contains("figma.com/proto/")
    {
        return Some("figma".into());
    }
    if low.contains("framer.com/projects/")
        || low.contains(".framer.website")
        || low.contains("framer.link/")
    {
        return Some("framer".into());
    }
    if low.contains("claude.ai/artifacts/") || low.contains("claude.site/artifacts/") {
        return Some("claude_artifact".into());
    }
    if low.contains("penpot.app/") {
        return Some("penpot".into());
    }
    for c in custom {
        if low.contains(&c.host_contains.to_ascii_lowercase()) {
            return Some(c.provider.clone());
        }
    }
    None
}

fn parse_design_url_meta(provider: &str, url: &str) -> (String, String) {
    if provider == "figma" {
        let parts: Vec<&str> = url.split('/').collect();
        let file_key = parts.get(4).copied().unwrap_or("file");
        let slug = parts
            .get(5)
            .copied()
            .unwrap_or("frame")
            .split('?')
            .next()
            .unwrap_or("frame");
        let node_id = url
            .split("node-id=")
            .nth(1)
            .map(|s| s.split('&').next().unwrap_or(s).replace('-', ":"))
            .unwrap_or_else(|| "root".into());
        return (format!("{file_key}:{node_id}"), format!("{slug} ({node_id})"));
    }
    let trimmed = url
        .trim_start_matches("https://")
        .trim_end_matches('/');
    let short = trimmed.split('?').next().unwrap_or(trimmed);
    let label = short.rsplit('/').next().unwrap_or(short).to_string();
    let ext_id: String = short
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(64)
        .collect();
    (ext_id, if label.is_empty() { short.to_string() } else { label })
}

fn discover_local_prototype_files(repo_root: &Path, proto_dirs: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let walker = WalkBuilder::new(repo_root)
        .hidden(true)
        .parents(false)
        .ignore(false)
        .git_ignore(true)
        .git_global(false)
        .require_git(false)
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            !matches!(
                name.as_ref(),
                ".git" | ".codegraph" | "target" | "node_modules" | "dist"
            )
        })
        .build();

    for entry in walker.flatten() {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(repo_root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let low = rel_str.to_ascii_lowercase();
        let is_proto_ext = low.ends_with(".html")
            || low.ends_with(".htm")
            || low.ends_with(".tsx")
            || low.ends_with(".jsx");
        if !is_proto_ext {
            continue;
        }
        let in_dir = proto_dirs
            .iter()
            .any(|d| low.starts_with(&format!("{}/", d.to_ascii_lowercase())));
        let is_artifact_name = low.contains(".artifact.");
        if in_dir || is_artifact_name {
            out.push(rel_str);
        }
    }
    out.sort();
    out
}

fn extract_html_title(html: &str) -> Option<String> {
    let low = html.to_ascii_lowercase();
    let start = low.find("<title>")? + 7;
    let end = low[start..].find("</title>")? + start;
    let t = html[start..end].trim();
    if t.is_empty() { None } else { Some(t.to_string()) }
}

fn extract_html_testids(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("data-testid=") {
        let after = &rest[pos + "data-testid=".len()..];
        if let Some(q) = after.chars().next() {
            if q == '"' || q == '\'' {
                if let Some(end) = after[1..].find(q) {
                    out.push(after[1..1 + end].to_string());
                    rest = &after[2 + end..];
                    continue;
                }
            }
        }
        rest = after;
    }
    out
}

fn extract_html_button_labels(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let low = html.to_ascii_lowercase();
    let mut offset = 0usize;
    while let Some(pos) = low[offset..].find("<button") {
        let abs_start = offset + pos;
        let Some(gt) = low[abs_start..].find('>') else { break };
        let body_start = abs_start + gt + 1;
        let Some(close) = low[body_start..].find("</button>") else { break };
        let text = html[body_start..body_start + close].trim();
        if !text.is_empty() && !text.contains('<') && text.len() <= 48 {
            out.push(text.to_string());
        }
        offset = body_start + close + 9;
    }
    out
}

fn collect_token_paths(val: &serde_json::Value, prefix: &str, out: &mut Vec<String>) {
    if let Some(obj) = val.as_object() {
        if obj.contains_key("value") || obj.contains_key("$value") {
            if !prefix.is_empty() {
                out.push(prefix.to_string());
            }
            return;
        }
        for (k, v) in obj {
            let next = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            collect_token_paths(v, &next, out);
        }
    }
}

fn find_enclosing_symbol(syms: &[&Node], file_path: &str, line_no: i64) -> String {
    syms.iter()
        .filter(|n| n.kind != NodeKind::File && n.start_line <= line_no && n.end_line >= line_no)
        .min_by_key(|n| (n.end_line - n.start_line).max(0))
        .map(|n| n.id.clone())
        .unwrap_or_else(|| format!("file::{file_path}"))
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
    }
}

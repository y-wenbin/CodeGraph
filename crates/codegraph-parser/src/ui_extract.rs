use crate::lang::Language;
use anyhow::Result;
use codegraph_store::{Edge, EdgeKind, GraphStore, Node, NodeKind, Provenance};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use tree_sitter::{Node as TsNode, Parser};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UiExtractReport {
    pub ui_surfaces: usize,
    pub ui_elements: usize,
    pub trigger_edges: usize,
    pub e2e_links: usize,
    pub feature_flags: usize,
}

/// Deterministically extracts UI surfaces (pages/modals/routes), interactive UI elements
/// (buttons/forms/inputs with labels & `data-testid`), `TRIGGERS` edges to event handlers,
/// `VERIFIED_BY_E2E` links from Playwright/Cypress tests, and `GATED_BY` feature flags.
pub fn extract_ui_layer(repo_root: &Path, store: &mut GraphStore) -> Result<UiExtractReport> {
    let files = store.list_files()?;
    let enriched = store.list_file_enriched_hashes()?;
    let dirty_files: Vec<_> = files
        .iter()
        .filter(|f| enriched.get(&f.path).map(|s| s.as_str()) != Some(f.content_hash.as_str()))
        .collect();

    // Fast path: zero dirty files -> prune any orphaned flags and return live SQLite counts (0 disk reads)
    if dirty_files.is_empty() {
        prune_orphaned_feature_flags(store)?;
        return query_ui_report(store);
    }

    let full_refresh = dirty_files.len() == files.len();
    let dirty_paths: HashSet<&str> = dirty_files.iter().map(|f| f.path.as_str()).collect();
    let any_dirty_ui_file = dirty_files.iter().any(|f| {
        let low = f.path.to_ascii_lowercase();
        low.ends_with(".tsx") || low.ends_with(".jsx")
    });

    let existing_nodes = store.list_nodes()?;

    // Index non-UI code symbols by (file, name), global name, and file span
    let mut symbols_by_file: HashMap<String, Vec<&Node>> = HashMap::new();
    let mut by_file_name: HashMap<(String, String), String> = HashMap::new();
    let mut by_name: HashMap<String, Vec<String>> = HashMap::new();
    let mut testid_to_ui_id: HashMap<String, String> = HashMap::new();
    let mut label_to_ui_id: HashMap<String, String> = HashMap::new();

    for n in &existing_nodes {
        if matches!(
            n.kind,
            NodeKind::UiSurface | NodeKind::UiElement | NodeKind::FeatureFlag
        ) {
            // Preserve surviving clean UiElement lookup entries for incremental E2E linking
            if !full_refresh && n.kind == NodeKind::UiElement && !dirty_paths.contains(n.file_path.as_str()) {
                label_to_ui_id.insert(n.name.to_ascii_lowercase(), n.id.clone());
                if let Ok(m) = serde_json::from_str::<serde_json::Value>(&n.metrics_json) {
                    if let Some(tid) = m.get("testid").and_then(|v| v.as_str()) {
                        testid_to_ui_id.insert(tid.to_ascii_lowercase(), n.id.clone());
                    }
                    if let Some(al) = m.get("aria_label").and_then(|v| v.as_str()) {
                        label_to_ui_id.insert(al.to_ascii_lowercase(), n.id.clone());
                    }
                }
            }
            continue;
        }
        symbols_by_file.entry(n.file_path.clone()).or_default().push(n);
        if n.kind != NodeKind::File {
            by_file_name
                .entry((n.file_path.clone(), n.name.clone()))
                .or_insert_with(|| n.id.clone());
            by_name.entry(n.name.clone()).or_default().push(n.id.clone());
        }
    }

    let mut new_nodes: HashMap<String, Node> = HashMap::new();
    let mut new_edges: Vec<Edge> = Vec::new();

    // 1. Parse ONLY dirty files for feature flags and TSX / JSX UI surfaces + elements + TRIGGERS
    for f in &dirty_files {
        let abs = repo_root.join(&f.path);
        let Ok(content) = std::fs::read_to_string(&abs) else {
            continue;
        };
        let file_syms = symbols_by_file
            .get(&f.path)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);

        // Feature flags can appear in any language file (frontend or backend)
        for (idx, line) in content.lines().enumerate() {
            let line_no = idx as i64 + 1;
            if let Some(flag_name) = detect_feature_flag(line) {
                let flag_id = format!("flag::{flag_name}");
                new_nodes.entry(flag_id.clone()).or_insert_with(|| {
                    Node::new(
                        flag_id.clone(),
                        NodeKind::FeatureFlag,
                        flag_name.clone(),
                        format!("flag::{flag_name}"),
                        f.path.clone(),
                        line_no,
                        line_no,
                    )
                });
                let owner = find_enclosing_symbol(file_syms, &f.path, line_no);
                new_edges.push(Edge::new(
                    owner,
                    flag_id,
                    EdgeKind::GatedBy,
                    Provenance::UiExtracted,
                    0.95,
                    line_no,
                ));
            }
        }

        let low = f.path.to_ascii_lowercase();
        let ui_lang = if low.ends_with(".tsx") {
            Some(Language::Tsx)
        } else if low.ends_with(".jsx") {
            Some(Language::JavaScript)
        } else {
            None
        };

        let Some(lang) = ui_lang else {
            continue;
        };

        let mut parser = Parser::new();
        if parser.set_language(&lang.ts_language()).is_err() {
            continue;
        }
        let Some(tree) = parser.parse(&content, None) else {
            continue;
        };

        // Determine default UiSurface for this UI file (Next.js page or component file)
        let surface_name = infer_surface_name(&f.path);
        let surface_id = format!("ui_surface::{}", f.path);
        let mut surface_created = false;

        let mut extracted_elements: Vec<RawUiElement> = Vec::new();
        let mut extracted_routes: Vec<(String, Option<String>, i64)> = Vec::new();
        walk_jsx(
            tree.root_node(),
            &content,
            &mut extracted_elements,
            &mut extracted_routes,
        );

        // Register explicit `<Route path="/..." element={<Comp />} />` surfaces
        for (route_path, comp_name, line_no) in extracted_routes {
            let rid = format!("ui_surface::route::{route_path}");
            let label = comp_name
                .clone()
                .map(|c| format!("{route_path} ({c})"))
                .unwrap_or_else(|| route_path.clone());
            new_nodes.entry(rid.clone()).or_insert_with(|| {
                let mut n = Node::new(
                    rid.clone(),
                    NodeKind::UiSurface,
                    label,
                    format!("ui_route::{route_path}"),
                    f.path.clone(),
                    line_no,
                    line_no,
                );
                n.metrics_json = serde_json::json!({ "route_path": route_path }).to_string();
                n
            });
            if let Some(cname) = comp_name {
                if let Some(target_id) = resolve_handler_target(&f.path, &cname, &by_file_name, &by_name) {
                    new_edges.push(Edge::new(
                        rid,
                        target_id,
                        EdgeKind::Uses,
                        Provenance::UiExtracted,
                        0.95,
                        line_no,
                    ));
                }
            }
        }

        if !extracted_elements.is_empty() || looks_like_surface_file(&f.path) {
            if !new_nodes.contains_key(&surface_id) {
                new_nodes.insert(
                    surface_id.clone(),
                    Node::new(
                        surface_id.clone(),
                        NodeKind::UiSurface,
                        surface_name.clone(),
                        format!("ui_surface::{}", f.path),
                        f.path.clone(),
                        1,
                        f.loc.max(1),
                    ),
                );
                surface_created = true;
            }
            // Link UiSurface -> file node
            new_edges.push(Edge::new(
                surface_id.clone(),
                format!("file::{}", f.path),
                EdgeKind::Uses,
                Provenance::UiExtracted,
                1.0,
                1,
            ));
        }

        for el in extracted_elements {
            let key_slug = el
                .testid
                .clone()
                .or_else(|| el.aria_label.clone())
                .or_else(|| el.label.clone())
                .unwrap_or_else(|| format!("{}@L{}", el.tag, el.line));
            let clean_slug: String = key_slug
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                .take(48)
                .collect();
            let ui_id = format!("ui_el::{}::{}@L{}", f.path, clean_slug, el.line);
            let display_label = el
                .label
                .clone()
                .or_else(|| el.aria_label.clone())
                .or_else(|| el.testid.clone())
                .unwrap_or_else(|| el.tag.clone());

            let mut node = Node::new(
                ui_id.clone(),
                NodeKind::UiElement,
                display_label.clone(),
                format!("ui::{}::{}::{}", surface_name, el.tag, display_label),
                f.path.clone(),
                el.line,
                el.end_line,
            );
            node.signature = format!("<{}> {}", el.tag, display_label);
            node.metrics_json = serde_json::json!({
                "tag": el.tag,
                "testid": el.testid,
                "aria_label": el.aria_label,
                "data_feature": el.data_feature,
            })
            .to_string();

            if let Some(ref tid) = el.testid {
                testid_to_ui_id.insert(tid.to_ascii_lowercase(), ui_id.clone());
            }
            label_to_ui_id.insert(display_label.to_ascii_lowercase(), ui_id.clone());
            if let Some(ref al) = el.aria_label {
                label_to_ui_id.insert(al.to_ascii_lowercase(), ui_id.clone());
            }

            new_nodes.insert(ui_id.clone(), node);

            if surface_created || new_nodes.contains_key(&surface_id) {
                new_edges.push(Edge::new(
                    surface_id.clone(),
                    ui_id.clone(),
                    EdgeKind::ContainsUi,
                    Provenance::UiExtracted,
                    1.0,
                    el.line,
                ));
            }

            // Link UiElement --TRIGGERS--> resolved handler symbol(s)
            for handler_name in &el.handler_calls {
                if let Some(target_id) =
                    resolve_handler_target(&f.path, handler_name, &by_file_name, &by_name)
                {
                    let mut e = Edge::new(
                        ui_id.clone(),
                        target_id,
                        EdgeKind::Triggers,
                        Provenance::UiExtracted,
                        0.95,
                        el.line,
                    );
                    e.metadata_json = serde_json::json!({ "event": el.event_attr }).to_string();
                    new_edges.push(e);
                }
            }
        }
    }

    // 2. Link E2E tests (Playwright / Cypress / Testing Library) via VERIFIED_BY_E2E
    // Scan all test files only when UI files changed; otherwise scan only dirty test files.
    if !testid_to_ui_id.is_empty() || !label_to_ui_id.is_empty() {
        let test_files_to_scan: Vec<_> = if full_refresh || any_dirty_ui_file {
            files.iter().filter(|f| crate::lang::is_test_file(&f.path)).collect()
        } else {
            dirty_files
                .iter()
                .copied()
                .filter(|f| crate::lang::is_test_file(&f.path))
                .collect()
        };

        for f in test_files_to_scan {
            let abs = repo_root.join(&f.path);
            let Ok(content) = std::fs::read_to_string(&abs) else {
                continue;
            };
            let file_syms = symbols_by_file
                .get(&f.path)
                .map(|v| v.as_slice())
                .unwrap_or(&[]);

            for (idx, line) in content.lines().enumerate() {
                let line_no = idx as i64 + 1;
                if let Some(tid) = detect_e2e_testid(line) {
                    if let Some(ui_id) = testid_to_ui_id.get(&tid.to_ascii_lowercase()) {
                        let owner = find_enclosing_symbol(file_syms, &f.path, line_no);
                        new_edges.push(Edge::new(
                            owner,
                            ui_id.clone(),
                            EdgeKind::VerifiedByE2e,
                            Provenance::UiExtracted,
                            0.95,
                            line_no,
                        ));
                    }
                }
                if let Some(role_label) = detect_e2e_role_or_text(line) {
                    if let Some(ui_id) = label_to_ui_id.get(&role_label.to_ascii_lowercase()) {
                        let owner = find_enclosing_symbol(file_syms, &f.path, line_no);
                        new_edges.push(Edge::new(
                            owner,
                            ui_id.clone(),
                            EdgeKind::VerifiedByE2e,
                            Provenance::UiExtracted,
                            0.90,
                            line_no,
                        ));
                    }
                }
            }
        }
    }

    // Refresh UI nodes & UiExtracted edges atomically in one transaction
    let nodes_vec: Vec<Node> = new_nodes.into_values().collect();
    {
        let tx = store.conn_mut().transaction()?;
        if full_refresh {
            tx.execute(
                "DELETE FROM nodes WHERE kind IN ('ui_surface', 'ui_element', 'feature_flag')",
                [],
            )?;
            tx.execute("DELETE FROM edges WHERE provenance = 'UI_EXTRACTED'", [])?;
        } else {
            {
                let mut del_edges = tx.prepare_cached(
                    r#"
                    DELETE FROM edges
                    WHERE provenance = 'UI_EXTRACTED'
                      AND (src_id IN (SELECT id FROM nodes WHERE file_path = ?1)
                           OR dst_id IN (SELECT id FROM nodes WHERE file_path = ?1))
                    "#,
                )?;
                let mut del_nodes = tx.prepare_cached(
                    "DELETE FROM nodes WHERE file_path = ?1 AND kind IN ('ui_surface', 'ui_element')",
                )?;
                for p in &dirty_paths {
                    del_edges.execute([*p])?;
                    del_nodes.execute([*p])?;
                }
            }
            if any_dirty_ui_file {
                tx.execute(
                    "DELETE FROM edges WHERE provenance = 'UI_EXTRACTED' AND kind = 'VERIFIED_BY_E2E'",
                    [],
                )?;
            }
        }

        GraphStore::upsert_nodes_in_tx(&tx, &nodes_vec)?;
        GraphStore::upsert_edges_in_tx(&tx, &new_edges)?;

        tx.execute(
            r#"
            DELETE FROM nodes
            WHERE kind = 'feature_flag'
              AND id NOT IN (SELECT dst_id FROM edges WHERE kind = 'GATED_BY')
            "#,
            [],
        )?;
        tx.commit()?;
    }

    query_ui_report(store)
}

fn prune_orphaned_feature_flags(store: &mut GraphStore) -> Result<()> {
    store.conn().execute(
        r#"
        DELETE FROM nodes
        WHERE kind = 'feature_flag'
          AND id NOT IN (SELECT dst_id FROM edges WHERE kind = 'GATED_BY')
        "#,
        [],
    )?;
    Ok(())
}

fn query_ui_report(store: &GraphStore) -> Result<UiExtractReport> {
    let conn = store.conn();
    let ui_surfaces: usize = conn.query_row(
        "SELECT COUNT(*) FROM nodes WHERE kind = 'ui_surface'",
        [],
        |r| r.get(0),
    )?;
    let ui_elements: usize = conn.query_row(
        "SELECT COUNT(*) FROM nodes WHERE kind = 'ui_element'",
        [],
        |r| r.get(0),
    )?;
    let feature_flags: usize = conn.query_row(
        "SELECT COUNT(*) FROM nodes WHERE kind = 'feature_flag'",
        [],
        |r| r.get(0),
    )?;
    let trigger_edges: usize = conn.query_row(
        "SELECT COUNT(*) FROM edges WHERE provenance = 'UI_EXTRACTED' AND kind = 'TRIGGERS'",
        [],
        |r| r.get(0),
    )?;
    let e2e_links: usize = conn.query_row(
        "SELECT COUNT(*) FROM edges WHERE provenance = 'UI_EXTRACTED' AND kind = 'VERIFIED_BY_E2E'",
        [],
        |r| r.get(0),
    )?;
    Ok(UiExtractReport {
        ui_surfaces,
        ui_elements,
        trigger_edges,
        e2e_links,
        feature_flags,
    })
}

#[derive(Debug)]
struct RawUiElement {
    tag: String,
    label: Option<String>,
    aria_label: Option<String>,
    testid: Option<String>,
    data_feature: Option<String>,
    event_attr: String,
    handler_calls: Vec<String>,
    line: i64,
    end_line: i64,
}

fn walk_jsx(
    node: TsNode<'_>,
    source: &str,
    out_elements: &mut Vec<RawUiElement>,
    out_routes: &mut Vec<(String, Option<String>, i64)>,
) {
    let kind = node.kind();
    if kind == "jsx_element" || kind == "jsx_self_closing_element" {
        let opening = if kind == "jsx_element" {
            node.child_by_field_name("open_tag").or_else(|| node.named_child(0))
        } else {
            Some(node)
        };
        if let Some(open_n) = opening {
            if let Some(tag) = extract_jsx_tag_name(open_n, source) {
                let line = node.start_position().row as i64 + 1;
                let end_line = node.end_position().row as i64 + 1;
                let attrs = extract_jsx_attributes(open_n, source);

                if tag == "Route" {
                    if let Some(path_val) = attrs.get("path") {
                        let comp = attrs
                            .get("element")
                            .or_else(|| attrs.get("component"))
                            .and_then(|v| extract_component_ident(v));
                        out_routes.push((path_val.clone(), comp, line));
                    }
                } else if is_interactive_tag(&tag) {
                    let testid = attrs.get("data-testid").or_else(|| attrs.get("id")).cloned();
                    let aria_label = attrs
                        .get("aria-label")
                        .or_else(|| attrs.get("placeholder"))
                        .cloned();
                    let data_feature = attrs.get("data-feature").cloned();
                    let text_label = if kind == "jsx_element" {
                        extract_jsx_visible_text(node, source)
                    } else {
                        None
                    };

                    let mut event_attr = String::new();
                    let mut handler_calls = Vec::new();
                    for evt in ["onClick", "onSubmit", "onChange", "onPress", "onSelect"] {
                        if let Some(expr) = attrs.get(evt) {
                            event_attr = evt.to_string();
                            collect_handler_idents(expr, &mut handler_calls);
                        }
                    }

                    // Keep elements with meaningful UX identity OR event bindings
                    if testid.is_some()
                        || aria_label.is_some()
                        || text_label.is_some()
                        || !handler_calls.is_empty()
                    {
                        out_elements.push(RawUiElement {
                            tag,
                            label: text_label,
                            aria_label,
                            testid,
                            data_feature,
                            event_attr,
                            handler_calls,
                            line,
                            end_line,
                        });
                    }
                }
            }
        }
    }

    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        walk_jsx(ch, source, out_elements, out_routes);
    }
}

fn is_interactive_tag(tag: &str) -> bool {
    let low = tag.to_ascii_lowercase();
    matches!(
        low.as_str(),
        "button" | "form" | "a" | "input" | "select" | "textarea" | "dialog"
    ) || tag.ends_with("Button")
        || tag.ends_with("Btn")
        || tag.ends_with("Form")
        || tag.ends_with("Modal")
        || tag.ends_with("Dialog")
        || tag.ends_with("Tab")
        || tag.ends_with("MenuItem")
        || tag.ends_with("Switch")
        || tag.ends_with("Toggle")
}

fn extract_jsx_tag_name(open_node: TsNode<'_>, source: &str) -> Option<String> {
    if let Some(n) = open_node.child_by_field_name("name") {
        let s = n.utf8_text(source.as_bytes()).ok()?.trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    let mut cur = open_node.walk();
    for ch in open_node.children(&mut cur) {
        if matches!(
            ch.kind(),
            "identifier" | "member_expression" | "jsx_namespace_name"
        ) {
            let s = ch.utf8_text(source.as_bytes()).ok()?.trim().to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

fn extract_jsx_attributes(open_node: TsNode<'_>, source: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut cur = open_node.walk();
    for ch in open_node.children(&mut cur) {
        if ch.kind() == "jsx_attribute" {
            let mut c2 = ch.walk();
            let parts: Vec<TsNode<'_>> = ch.named_children(&mut c2).collect();
            if let Some(name_n) = parts.first() {
                let key = name_n
                    .utf8_text(source.as_bytes())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let val = parts
                    .get(1)
                    .and_then(|v| v.utf8_text(source.as_bytes()).ok())
                    .map(|s| {
                        s.trim()
                            .trim_matches('"')
                            .trim_matches('\'')
                            .trim_start_matches('{')
                            .trim_end_matches('}')
                            .trim()
                            .to_string()
                    })
                    .unwrap_or_default();
                if !key.is_empty() {
                    map.insert(key, val);
                }
            }
        }
    }
    map
}

fn extract_jsx_visible_text(elem: TsNode<'_>, source: &str) -> Option<String> {
    let mut parts = Vec::new();
    let mut cur = elem.walk();
    for ch in elem.children(&mut cur) {
        if ch.kind() == "jsx_text" {
            let t = ch.utf8_text(source.as_bytes()).unwrap_or("").trim();
            if !t.is_empty() {
                parts.push(t.to_string());
            }
        } else if ch.kind() == "jsx_expression" {
            // Capture literal string labels inside `{saving ? "Saving..." : "Pin Annotation"}`
            let raw = ch.utf8_text(source.as_bytes()).unwrap_or("");
            for seg in raw.split('"').skip(1).step_by(2) {
                let s = seg.trim();
                if !s.is_empty() && !s.ends_with("...") && s.len() <= 40 {
                    parts.push(s.to_string());
                }
            }
        }
    }
    let joined = parts.join(" ").trim().to_string();
    if joined.is_empty() {
        None
    } else {
        Some(joined.chars().take(64).collect())
    }
}

fn collect_handler_idents(expr: &str, out: &mut Vec<String>) {
    // Capture direct identifier (`handleSubmit`) or called functions (`runImpactLens(node.id)`, `api.reindex()`)
    let trimmed = expr.trim();
    if trimmed.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !trimmed.is_empty() {
        out.push(trimmed.to_string());
        return;
    }
    // Scan identifier tokens preceding `(` or after `.`
    let bytes = trimmed.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &trimmed[start..i];
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let is_call = j < bytes.len() && bytes[j] == b'(';
            if is_call
                && !matches!(
                    ident,
                    "setStatusMsg" | "setSearchText" | "setSearchHits" | "setNoteText" | "setNoteKind" | "String" | "catch" | "then"
                )
                && !out.contains(&ident.to_string())
            {
                out.push(ident.to_string());
            }
        } else {
            i += 1;
        }
    }
}

fn extract_component_ident(expr: &str) -> Option<String> {
    let cleaned = expr.trim().trim_start_matches('<');
    let ident: String = cleaned
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if ident.is_empty() { None } else { Some(ident) }
}

fn resolve_handler_target(
    file_path: &str,
    name: &str,
    by_file_name: &HashMap<(String, String), String>,
    by_name: &HashMap<String, Vec<String>>,
) -> Option<String> {
    if let Some(id) = by_file_name.get(&(file_path.to_string(), name.to_string())) {
        return Some(id.clone());
    }
    by_name.get(name).and_then(|v| v.first().cloned())
}

fn infer_surface_name(rel_path: &str) -> String {
    let fname = rel_path.rsplit('/').next().unwrap_or(rel_path);
    fname.rsplit_once('.').map(|(s, _)| s).unwrap_or(fname).to_string()
}

fn looks_like_surface_file(rel_path: &str) -> bool {
    let low = rel_path.to_ascii_lowercase();
    low.ends_with("page.tsx")
        || low.ends_with("screen.tsx")
        || low.ends_with("modal.tsx")
        || low.ends_with("app.tsx")
        || low.contains("/pages/")
}

fn find_enclosing_symbol(syms: &[&Node], file_path: &str, line_no: i64) -> String {
    syms.iter()
        .filter(|n| n.kind != NodeKind::File && n.start_line <= line_no && n.end_line >= line_no)
        .min_by_key(|n| (n.end_line - n.start_line).max(0))
        .map(|n| n.id.clone())
        .unwrap_or_else(|| format!("file::{file_path}"))
}

fn detect_feature_flag(line: &str) -> Option<String> {
    for pat in [
        "useFeatureFlag(",
        "isFeatureEnabled(",
        "isEnabled(",
        ".variation(",
    ] {
        if let Some(pos) = line.find(pat) {
            let after = &line[pos + pat.len()..];
            if let Some(val) = extract_first_quoted(after) {
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    if let Some(pos) = line.find("FEATURE_") {
        let rest = &line[pos..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.len() > "FEATURE_".len() {
            return Some(name);
        }
    }
    None
}

fn detect_e2e_testid(line: &str) -> Option<String> {
    for pat in ["getByTestId(", "findByTestId(", "queryByTestId(", "data-testid="] {
        if let Some(pos) = line.find(pat) {
            let after = &line[pos + pat.len()..];
            if let Some(val) = extract_first_quoted(after) {
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    None
}

fn detect_e2e_role_or_text(line: &str) -> Option<String> {
    for pat in ["getByText(", "findByText("] {
        if let Some(pos) = line.find(pat) {
            let after = &line[pos + pat.len()..];
            if let Some(val) = extract_first_quoted(after) {
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    if line.contains("getByRole(") {
        if let Some(pos) = line.find("name:") {
            let after = &line[pos + 5..];
            if let Some(val) = extract_first_quoted(after) {
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    None
}

fn extract_first_quoted(s: &str) -> Option<String> {
    let trimmed = s.trim_start();
    let quote = trimmed.chars().next()?;
    if quote != '"' && quote != '\'' && quote != '`' {
        return None;
    }
    let rest = &trimmed[quote.len_utf8()..];
    let end = rest.find(quote)?;
    Some(rest[..end].to_string())
}

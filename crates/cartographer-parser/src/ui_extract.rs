//! Adds what users see and act on in a React app: screens, elements, feature flags and the E2E tests of them.

use crate::enrich::{by_file, changed_files, metric, owner_of_line};
use crate::extract::file_node_id;
use crate::jsx::{read_jsx, Element, Route};
use crate::lang::{is_test_file, Language};
use crate::literals::SourceText;
use crate::source::read_source;
use crate::symbols::strip_ext;
use anyhow::Result;
use cartographer_store::{Edge, EdgeKind, FileRecord, GraphStore, Node, NodeKind, Provenance};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

const DELETE_UNUSED_FLAGS: &str = r#"
    DELETE FROM nodes
    WHERE kind = 'feature_flag'
      AND id NOT IN (SELECT dst_id FROM edges WHERE kind = 'GATED_BY')
"#;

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
    let changed = changed_files(store, &files)?;
    // Nothing changed, but deleted files can leave nodes behind
    if changed.is_empty() {
        store.conn().execute(DELETE_UNUSED_FLAGS, [])?;
        return query_ui_report(store);
    }

    let is_full_refresh = changed.len() == files.len();
    let is_any_ui_changed = changed.iter().any(|f| jsx_language(&f.path).is_some());
    let existing_nodes = store.list_nodes()?;
    let symbols = by_file(existing_nodes.iter().filter(|n| n.kind.is_code_symbol()));
    let mut ui = UiLayer::default();
    for n in existing_nodes.iter().filter(|n| n.kind.is_code_symbol()) {
        ui.symbol_by_name.entry(&n.name).or_insert(&n.id);
    }
    // E2E tests can target elements of unchanged files
    let changed_paths: HashSet<&str> = changed.iter().map(|f| f.path.as_str()).collect();
    let is_known = |n: &&Node| n.kind == NodeKind::UiElement && !changed_paths.contains(n.file_path.as_str());
    for n in existing_nodes.iter().filter(is_known) {
        ui.know_element(&n.id, &n.name, metric(n, "testid").as_deref(), metric(n, "aria_label").as_deref());
    }

    let symbols_of = |f: &FileRecord| symbols.get(f.path.as_str()).map_or(&[][..], Vec::as_slice);
    for f in &changed {
        let Some(content) = read_source(&repo_root.join(&f.path)) else { continue };
        // Flags can be used in any language
        ui.add_flags(f, &content, symbols_of(f));
        if let Some(lang) = jsx_language(&f.path) {
            ui.add_screen(f, lang, &content, symbols_of(f));
        }
    }
    // A changed UI file can affect every E2E test
    let mut to_scan = if is_any_ui_changed { files.iter().collect() } else { changed.clone() };
    to_scan.retain(|f| is_test_file(&f.path) && !ui.element_by_label.is_empty());
    for f in to_scan {
        if let Some(content) = read_source(&repo_root.join(&f.path)) {
            ui.add_e2e_links(f, &content, symbols_of(f));
        }
    }
    let UiLayer { nodes, edges, .. } = ui;

    let tx = store.conn_mut().transaction()?;
    if is_full_refresh {
        tx.execute("DELETE FROM nodes WHERE kind IN ('ui_surface', 'ui_element', 'feature_flag')", [])?;
        tx.execute("DELETE FROM edges WHERE provenance = 'UI_EXTRACTED'", [])?;
    } else {
        let mut delete_edges = tx.prepare_cached(
            r#"
            DELETE FROM edges
            WHERE provenance = 'UI_EXTRACTED'
              AND (src_id IN (SELECT id FROM nodes WHERE file_path = ?1)
                   OR dst_id IN (SELECT id FROM nodes
                                 WHERE file_path = ?1 AND kind IN ('ui_surface', 'ui_element')))
            "#,
        )?;
        let mut delete_nodes =
            tx.prepare_cached("DELETE FROM nodes WHERE file_path = ?1 AND kind IN ('ui_surface', 'ui_element')")?;
        for f in &changed {
            delete_edges.execute([&f.path])?;
            delete_nodes.execute([&f.path])?;
        }
        if is_any_ui_changed {
            tx.execute("DELETE FROM edges WHERE provenance = 'UI_EXTRACTED' AND kind = 'VERIFIED_BY_E2E'", [])?;
        }
    }
    let nodes: Vec<Node> = nodes.into_values().collect();
    GraphStore::upsert_nodes_in_tx(&tx, &nodes)?;
    GraphStore::upsert_edges_in_tx(&tx, &edges)?;
    tx.execute(DELETE_UNUSED_FLAGS, [])?;
    GraphStore::settle_shared_node_locations_in_tx(&tx, "UI_EXTRACTED")?;
    tx.commit()?;

    query_ui_report(store)
}

/// The nodes and edges that the changed files give, and what is needed to link them.
#[derive(Default)]
struct UiLayer<'a> {
    nodes: HashMap<String, Node>,
    edges: Vec<Edge>,
    symbol_by_name: HashMap<&'a str, &'a str>,
    /// Both by the lowercase text
    element_by_testid: HashMap<String, String>,
    element_by_label: HashMap<String, String>,
}

impl UiLayer<'_> {
    fn link(&mut self, src_id: impl Into<String>, dst_id: impl Into<String>, kind: EdgeKind, confidence: f64, line: i64) {
        self.edges.push(Edge::new(src_id, dst_id, kind, Provenance::UiExtracted, confidence, line));
    }

    fn know_element(&mut self, id: &str, label: &str, testid: Option<&str>, aria_label: Option<&str>) {
        for label in [Some(label), aria_label].into_iter().flatten() {
            self.element_by_label.insert(label.to_ascii_lowercase(), id.to_string());
        }
        if let Some(testid) = testid {
            self.element_by_testid.insert(testid.to_ascii_lowercase(), id.to_string());
        }
    }

    /// The function or component `name`: that of the file, or else the first in the project
    fn target(&self, name: &str, symbols: &[&Node]) -> Option<String> {
        let own = symbols.iter().find(|n| n.name == name).map(|n| n.id.as_str());
        own.or_else(|| self.symbol_by_name.get(name).copied()).map(str::to_string)
    }

    fn add_flags(&mut self, f: &FileRecord, content: &str, symbols: &[&Node]) {
        let text = SourceText::new(&f.path, content);
        for (line_no, line_start, line) in text.lines() {
            let Some(flag) = feature_flag(line, line_start, &text) else { continue };
            let id = format!("flag::{flag}");
            self.link(owner_of_line(symbols, &f.path, line_no), &id, EdgeKind::GatedBy, 0.95, line_no);
            self.nodes.entry(id).or_insert_with_key(|id| {
                Node::new(id, NodeKind::FeatureFlag, flag, id, &f.path, line_no, line_no)
            });
        }
    }

    fn add_screen(&mut self, f: &FileRecord, lang: Language, content: &str, symbols: &[&Node]) {
        let jsx = read_jsx(lang, content);
        for route in jsx.routes {
            self.add_route(f, &route, symbols);
        }
        if jsx.elements.is_empty() && !is_screen_file(&f.path) {
            return;
        }
        let id = format!("ui_surface::{}", f.path);
        let name = strip_ext(f.path.rsplit('/').next().unwrap_or(&f.path));
        self.nodes.insert(id.clone(), Node::new(&id, NodeKind::UiSurface, name, &id, &f.path, 1, f.loc.max(1)));
        self.link(&id, file_node_id(&f.path), EdgeKind::Uses, 1.0, 1);
        for element in jsx.elements {
            let element_id = self.add_element(f, name, &element, symbols);
            self.link(&id, element_id, EdgeKind::ContainsUi, 1.0, element.line);
        }
    }

    fn add_route(&mut self, f: &FileRecord, route: &Route<'_>, symbols: &[&Node]) {
        let Route { path, component, line } = *route;
        let id = format!("ui_surface::route::{path}");
        let label = component.map_or_else(|| path.to_string(), |component| format!("{path} ({component})"));
        self.nodes.entry(id.clone()).or_insert_with_key(|id| {
            let name = format!("ui_route::{path}");
            let mut node = Node::new(id, NodeKind::UiSurface, label, name, &f.path, line, line);
            node.metrics_json = serde_json::json!({ "route_path": path }).to_string();
            node
        });
        if let Some(target) = component.and_then(|component| self.target(component, symbols)) {
            self.link(id, target, EdgeKind::Uses, 0.95, line);
        }
    }

    fn add_element(&mut self, f: &FileRecord, screen: &str, element: &Element<'_>, symbols: &[&Node]) -> String {
        let Element { tag, testid, aria_label, line, .. } = *element;
        let label = element.display_label();
        let slug = testid.or(aria_label).or(element.label.as_deref()).map_or_else(|| format!("{tag}@L{line}"), str::to_string);
        let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        let slug: String = slug.chars().map(|c| if is_plain(c) { c } else { '_' }).take(48).collect();
        let id = format!("ui_el::{}::{slug}@L{line}", f.path);

        let name = format!("ui::{screen}::{tag}::{label}");
        let mut node = Node::new(&id, NodeKind::UiElement, label, name, &f.path, line, element.end_line);
        node.signature = format!("<{tag}> {label}");
        node.metrics_json = serde_json::json!({
            "tag": tag,
            "testid": testid,
            "aria_label": aria_label,
            "data_feature": element.data_feature,
        })
        .to_string();
        self.nodes.insert(id.clone(), node);
        self.know_element(&id, label, testid, aria_label);

        for target in element.handlers.iter().filter_map(|handler| self.target(handler, symbols)).collect::<Vec<_>>() {
            let edge = Edge::new(&id, target, EdgeKind::Triggers, Provenance::UiExtracted, 0.95, line);
            let metadata_json = serde_json::json!({ "event": element.event }).to_string();
            self.edges.push(Edge { metadata_json, ..edge });
        }
        id
    }

    fn add_e2e_links(&mut self, f: &FileRecord, content: &str, symbols: &[&Node]) {
        for (line, line_no) in content.lines().zip(1..) {
            let find = |elements: &HashMap<String, String>, text: Option<&str>| elements.get(&text?.to_ascii_lowercase()).cloned();
            let by_testid = find(&self.element_by_testid, e2e_testid(line));
            let by_label = find(&self.element_by_label, e2e_label(line));
            for (element, confidence) in [(by_testid, 0.95), (by_label, 0.90)] {
                if let Some(element) = element {
                    let owner = owner_of_line(symbols, &f.path, line_no);
                    self.link(owner, element, EdgeKind::VerifiedByE2e, confidence, line_no);
                }
            }
        }
    }
}

fn query_ui_report(store: &GraphStore) -> Result<UiExtractReport> {
    let count = |table_and_filter: &str| {
        store.conn().query_row(&format!("SELECT COUNT(*) FROM {table_and_filter}"), [], |r| r.get(0))
    };
    Ok(UiExtractReport {
        ui_surfaces: count("nodes WHERE kind = 'ui_surface'")?,
        ui_elements: count("nodes WHERE kind = 'ui_element'")?,
        trigger_edges: count("edges WHERE provenance = 'UI_EXTRACTED' AND kind = 'TRIGGERS'")?,
        e2e_links: count("edges WHERE provenance = 'UI_EXTRACTED' AND kind = 'VERIFIED_BY_E2E'")?,
        feature_flags: count("nodes WHERE kind = 'feature_flag'")?,
    })
}

/// The grammar for a file with JSX. `None` for all other files.
fn jsx_language(path: &str) -> Option<Language> {
    match path.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "tsx" => Some(Language::Tsx),
        "jsx" => Some(Language::JavaScript),
        _ => None,
    }
}

/// Whether the name of a file says that it is a screen, even without elements.
fn is_screen_file(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    ["page.tsx", "screen.tsx", "modal.tsx", "app.tsx"].iter().any(|end| path.ends_with(end)) || path.contains("/pages/")
}

/// `express` in `useFeatureFlag("express")`, or `FEATURE_EXPRESS`.
fn feature_flag<'a>(line: &'a str, line_start: usize, text: &SourceText<'_>) -> Option<&'a str> {
    let calls = ["useFeatureFlag(", "isFeatureEnabled(", "isEnabled(", ".variation("];
    let mut asked = calls.iter().filter_map(|call| quoted_after(line, call));
    if let Some((_, flag)) = asked.find(|(at, _)| text.is_code(line_start + at)) {
        return Some(flag);
    }
    let at = line.find("FEATURE_")?;
    let name = &line[at..];
    let end = name.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(name.len());
    (end > "FEATURE_".len() && !text.is_test_fixture(line_start + at)).then_some(&name[..end])
}

fn e2e_testid(line: &str) -> Option<&str> {
    let mut found = ["getByTestId(", "findByTestId(", "queryByTestId(", "data-testid="].iter().filter_map(|at| quoted_after(line, at));
    found.next().map(|(_, testid)| testid)
}

fn e2e_label(line: &str) -> Option<&str> {
    let mut found = ["getByText(", "findByText("].iter().filter_map(|at| quoted_after(line, at));
    let by_role = || quoted_after(line, "name:").filter(|_| line.contains("getByRole("));
    found.next().or_else(by_role).map(|(_, label)| label)
}

/// Where `pattern` first stands in `line`, and the text in quotes that follows it. `None` for an empty text.
fn quoted_after<'a>(line: &'a str, pattern: &str) -> Option<(usize, &'a str)> {
    let at = line.find(pattern)?;
    let argument = line[at + pattern.len()..].trim_start();
    let quote = argument.chars().next().filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let text = argument[1..].split_once(quote)?.0;
    (!text.is_empty()).then_some((at, text))
}

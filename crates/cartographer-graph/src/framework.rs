//! Finds what crosses the boundary of a program: routes, tables and events.

use crate::route_match::{find_handler, read_called_path, read_fetch_method, read_named_handler, Handler};
use crate::sql_tables::find_table_uses;
use anyhow::Result;
use cartographer_parser::{
    default_export, file_node_id, is_test_file, named_exports, nest_routes, read_source, Language,
    SourceText,
};
use cartographer_store::{Edge, EdgeKind, GraphStore, Node, NodeKind, Provenance};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FrameworkReport {
    pub routes_found: usize,
    pub tables_found: usize,
    pub events_found: usize,
    pub framework_edges_added: usize,
}

/// Reads the files that changed for HTTP routes, database tables and events, and links them to the code that serves
/// or uses them.
pub fn extract_framework_boundaries(
    repo_root: &Path,
    store: &mut GraphStore,
) -> Result<FrameworkReport> {
    let files = store.list_files()?;
    let enriched = store.list_file_enriched_hashes()?;
    let dirty_files: Vec<_> = files
        .iter()
        .filter(|f| enriched.get(&f.path) != Some(&f.content_hash))
        .collect();

    // Nothing changed, but deleted files can leave nodes behind
    if dirty_files.is_empty() {
        let tx = store.conn_mut().transaction()?;
        delete_links_of_missing_nodes(&tx)?;
        delete_unused_boundaries(&tx)?;
        tx.commit()?;
        return framework_report(store);
    }

    let full_refresh = dirty_files.len() == files.len();
    let dirty_paths: HashSet<&str> = dirty_files.iter().map(|f| f.path.as_str()).collect();

    let mut boundary_nodes: HashMap<String, Node> = HashMap::new();
    let mut exposed: HashSet<String> = HashSet::new();
    let mut edges: Vec<Edge> = Vec::new();

    for f in &dirty_files {
        let abs = repo_root.join(&f.path);
        let Some(content) = read_source(&abs) else {
            continue;
        };
        let file_nodes = store.list_nodes_in_file(&f.path)?;
        let file_syms: Vec<&Node> = file_nodes
            .iter()
            .filter(|n| n.kind.is_code_symbol())
            .collect();

        let text = SourceText::new(&f.path, &content);

        for route in routes_of_file(&f.path, &content) {
            let handler = file_syms
                .iter()
                .filter(|s| s.name == route.handler)
                .filter(|s| route.handler_line.is_none_or(|line| (s.start_line..=s.end_line).contains(&line)))
                // `list` at the top level, not a method with that name
                .min_by_key(|s| s.id.len());
            let name = format!("{} {}", route.method, route.path);
            let mut node = boundary_node(NodeKind::Route, &name, &f.path, route.line);
            node.signature = handler.map(|h| h.signature.clone()).unwrap_or_default();
            let owner = handler.map_or_else(|| file_node_id(&f.path), |h| h.id.clone());
            edges.push(exposing_edge(owner, &node));
            if exposed.insert(node.id.clone()) {
                boundary_nodes.insert(node.id.clone(), node);
            }
        }

        let mut line_starts = Vec::new();
        let mut decorators = Decorators::default();
        for (line_no, line_start, line) in text.lines() {
            line_starts.push(line_start);
            let trimmed = line.trim();
            let offset = line_start + (line.len() - line.trim_start().len());
            // A call quoted in a string or comment (test fixture, sample, docstring) never runs
            let is_code = |pos: usize| text.is_code(offset + pos);
            if trimmed.is_empty()
                || trimmed.starts_with("//")
                || (trimmed.starts_with('#') && !trimmed.starts_with("#["))
            {
                continue;
            }

            let owner_id = find_enclosing_symbol(&file_syms, &f.path, line_no);

            let mut served = detect_exposed_route(trimmed, &content[offset..], &is_code);
            let requested = served
                .take_if(|route| is_test_client_call(&f.path, trimmed, route))
                .map(|route| (route.method, read_called_path(route.args).unwrap_or(route.path)));
            if let Some(ExposedRoute { method, path: route_path, args }) = served {
                let name = format!("{} {route_path}", method.to_ascii_uppercase());
                let mut node = boundary_node(NodeKind::Route, &name, &f.path, line_no);
                node.signature = trimmed.chars().take(120).collect();
                let edge = if trimmed.starts_with(['@', '[']) || trimmed.starts_with("#[") {
                    let line = decorators.line_of_function(&content, &text, offset);
                    exposing_edge(find_enclosing_symbol(&file_syms, &f.path, line), &node)
                } else {
                    registering_edge(owner_id.clone(), &node, read_named_handler(args))
                };
                edges.push(edge);
                // The handler describes a route better than a caller seen earlier
                if exposed.insert(node.id.clone()) {
                    boundary_nodes.insert(node.id.clone(), node);
                }
            }

            if let Some((method, route_path)) =
                requested.or_else(|| detect_called_route(trimmed, &content[offset..], &is_code))
            {
                let name = format!("{} {route_path}", method.to_ascii_uppercase());
                let node = boundary_node(NodeKind::Route, &name, &f.path, line_no);
                edges.push(framework_edge(owner_id.clone(), &node, EdgeKind::CallsRoute, 0.90, line_no));
                boundary_nodes.entry(node.id.clone()).or_insert(node);
            }

            if let Some((event_name, is_publish)) = detect_event_op(trimmed, &is_code) {
                let node = boundary_node(NodeKind::Event, &event_name, &f.path, line_no);
                let kind =
                    if is_publish { EdgeKind::PublishesEvent } else { EdgeKind::SubscribesEvent };
                edges.push(framework_edge(owner_id, &node, kind, 0.90, line_no));
                boundary_nodes.entry(node.id.clone()).or_insert(node);
            }
        }

        for used in find_table_uses(&text) {
            let line_no = line_starts.partition_point(|start| *start <= used.offset) as i64;
            let owner = find_enclosing_symbol(&file_syms, &f.path, line_no);
            let node = boundary_node(NodeKind::Table, &used.table, &f.path, line_no);
            let kind = if used.is_write { EdgeKind::WritesTable } else { EdgeKind::ReadsTable };
            edges.push(framework_edge(owner, &node, kind, 0.92, line_no));
            boundary_nodes.entry(node.id.clone()).or_insert(node);
        }
    }

    let new_nodes: Vec<Node> = boundary_nodes.into_values().collect();
    {
        let tx = store.conn_mut().transaction()?;
        if full_refresh {
            tx.execute(
                "DELETE FROM nodes WHERE kind IN ('route', 'table', 'event')",
                [],
            )?;
            tx.execute(
                "DELETE FROM edges WHERE provenance = 'FRAMEWORK_RULE'",
                [],
            )?;
        } else {
            let mut del_edges = tx.prepare_cached(
                r#"
                DELETE FROM edges
                WHERE provenance = 'FRAMEWORK_RULE'
                  AND src_id IN (SELECT id FROM nodes WHERE file_path = ?1)
                "#,
            )?;
            for p in &dirty_paths {
                del_edges.execute([*p])?;
            }
        }

        // Editing a caller must not overwrite what the handler's file recorded about the route
        let mut to_write = Vec::with_capacity(new_nodes.len());
        {
            let mut known = tx.prepare_cached("SELECT 1 FROM nodes WHERE id = ?1")?;
            for n in new_nodes {
                if exposed.contains(&n.id) || !known.exists([n.id.as_str()])? {
                    to_write.push(n);
                }
            }
        }
        GraphStore::upsert_nodes_in_tx(&tx, &to_write)?;
        GraphStore::upsert_edges_in_tx(&tx, &edges)?;

        delete_links_of_missing_nodes(&tx)?;
        link_routes_to_named_handlers(&tx)?;
        link_calls_to_handlers(&tx)?;
        // After that, because it can leave the node for a called path without any use
        delete_unused_boundaries(&tx)?;
        GraphStore::settle_shared_node_locations_in_tx(&tx, "FRAMEWORK_RULE")?;
        tx.commit()?;
    }

    framework_report(store)
}

/// A route, table or event. Its name alone is its identity, because many files share it.
fn boundary_node(kind: NodeKind, name: &str, file_path: &str, line: i64) -> Node {
    let (prefix, scheme) = match kind {
        NodeKind::Route => ("route", "http"),
        NodeKind::Table => ("table", "db"),
        _ => ("event", "event"),
    };
    let id = format!("{prefix}::{name}");
    Node::new(id, kind, name, format!("{scheme}::{name}"), file_path, line, line)
}

fn framework_edge(src_id: String, dst: &Node, kind: EdgeKind, confidence: f64, line: i64) -> Edge {
    Edge::new(src_id, dst.id.clone(), kind, Provenance::FrameworkRule, confidence, line)
}

/// Keeps the text of the declaration, because the route node can only have one when several files serve
/// the route.
fn exposing_edge(handler_id: String, route: &Node) -> Edge {
    let mut edge = framework_edge(handler_id, route, EdgeKind::ExposesRoute, 0.95, route.start_line);
    edge.metadata_json = serde_json::json!({ "signature": route.signature }).to_string();
    edge
}

/// From the code that hands a route to the framework. `handler` is what [`link_routes_to_named_handlers`] looks up.
fn registering_edge(owner_id: String, route: &Node, handler: Option<&str>) -> Edge {
    let mut edge = exposing_edge(owner_id, route);
    if let Some(handler) = handler {
        edge.metadata_json = serde_json::json!({ "signature": route.signature, "handler": handler }).to_string();
    }
    edge
}

/// `app.post("/orders", save)` is served by the function `save` of the same file or of the one file with a `save`
/// that it certainly imports. Worked out again each time from the name, because either file can change alone.
fn link_routes_to_named_handlers(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    tx.execute(
        "DELETE FROM edges WHERE kind = 'EXPOSES_ROUTE' AND json_extract(metadata_json, '$.registered_in') IS NOT NULL",
        [],
    )?;
    tx.execute(
        r#"
        WITH registered AS (
            SELECT e.dst_id AS route, e.metadata_json AS metadata, owner.file_path AS file, owner.signature AS around,
                   json_extract(e.metadata_json, '$.handler') AS handler
            FROM edges e JOIN nodes owner ON owner.id = e.src_id
            WHERE e.kind = 'EXPOSES_ROUTE' AND e.provenance = 'FRAMEWORK_RULE'
              AND json_extract(e.metadata_json, '$.handler') IS NOT NULL
        ),
        known AS (
            SELECT r.*, n.id AS id, n.start_line AS line, n.file_path != r.file AS is_imported
            FROM registered r
            JOIN nodes n ON n.name = r.handler AND n.kind = 'function' AND n.id = 'function::' || n.file_path || '::' || n.name
            WHERE n.file_path = r.file
               OR EXISTS (
                   SELECT 1 FROM edges i
                   WHERE i.src_id = 'file::' || r.file AND i.dst_id = 'file::' || n.file_path
                     AND i.kind = 'IMPORTS' AND i.confidence >= 0.90
               )
        ),
        nearest AS (
            SELECT *, COUNT(*) OVER (PARTITION BY route, file, handler, is_imported) AS choices,
                   MIN(is_imported) OVER (PARTITION BY route, file, handler) AS first
            FROM known
        )
        INSERT OR IGNORE INTO edges(src_id, dst_id, kind, provenance, confidence, line, metadata_json)
        SELECT id, route, 'EXPOSES_ROUTE', 'FRAMEWORK_RULE', 0.95, line,
               json_object('signature', json_extract(metadata, '$.signature'), 'registered_in', file)
        FROM nearest
        -- A parameter of the function around it hides the function
        WHERE is_imported = first AND choices = 1 AND instr(substr(around, instr(around, '(')), handler) = 0
        "#,
        [],
    )?;
    Ok(())
}

/// Points each call at the route that serves it, so `GET /orders/123` leads to the handler of
/// `GET /orders/:id`. The path as written stays in the edge's metadata: when handlers come or go, the
/// link is worked out again from it, and the caller's file does not have to be read again.
fn link_calls_to_handlers(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    const ROUTE: &str = "route::";
    let served: HashSet<String> = tx
        .prepare_cached(
            "SELECT DISTINCT dst_id FROM edges WHERE kind = 'EXPOSES_ROUTE' AND provenance = 'FRAMEWORK_RULE'",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let handlers: Vec<Handler> =
        served.iter().filter_map(|id| Handler::parse(id.strip_prefix(ROUTE)?)).collect();

    type Call = (i64, String, Option<String>, String, i64);
    let calls: Vec<Call> = tx
        .prepare_cached(
            r#"
            SELECT e.rowid, e.dst_id, json_extract(e.metadata_json, '$.called'), src.file_path, e.line
            FROM edges e JOIN nodes src ON src.id = e.src_id
            WHERE e.kind = 'CALLS_ROUTE' AND e.provenance = 'FRAMEWORK_RULE'
            "#,
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<rusqlite::Result<_>>()?;

    for (rowid, linked_to, called, file_path, line) in calls {
        let called = called.unwrap_or_else(|| linked_to.strip_prefix(ROUTE).unwrap_or(&linked_to).to_string());
        let called_id = format!("{ROUTE}{called}");
        let handler = if served.contains(&called_id) { None } else { find_handler(&handlers, &called) };
        let (target, confidence, metadata) = match handler {
            Some(h) => (format!("{ROUTE}{}", h.name), 0.85, serde_json::json!({ "called": called })),
            None => (called_id, 0.90, serde_json::json!({})),
        };
        if target == linked_to {
            continue;
        }
        if handler.is_none() {
            // The handler it was linked to is gone, and with it the only node this call had
            tx.prepare_cached(
                r#"
                INSERT OR IGNORE INTO nodes(id, kind, name, qualified_name, file_path, start_line, end_line)
                VALUES (?1, 'route', ?2, 'http::' || ?2, ?3, ?4, ?4)
                "#,
            )?
            .execute(rusqlite::params![target, called, file_path, line])?;
        }
        tx.prepare_cached("UPDATE edges SET dst_id = ?1, confidence = ?2, metadata_json = ?3 WHERE rowid = ?4")?
            .execute(rusqlite::params![target, confidence, metadata.to_string(), rowid])?;
    }
    Ok(())
}

fn delete_links_of_missing_nodes(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    tx.execute(
        "DELETE FROM edges WHERE provenance = 'FRAMEWORK_RULE' AND src_id NOT IN (SELECT id FROM nodes)",
        [],
    )?;
    Ok(())
}

fn delete_unused_boundaries(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    tx.execute(
        r#"
        DELETE FROM nodes
        WHERE kind IN ('route', 'table', 'event')
          AND id NOT IN (SELECT dst_id FROM edges WHERE provenance = 'FRAMEWORK_RULE')
          AND id NOT IN (SELECT src_id FROM edges WHERE provenance = 'FRAMEWORK_RULE')
        "#,
        [],
    )?;
    Ok(())
}

fn framework_report(store: &GraphStore) -> Result<FrameworkReport> {
    let stats = store.stats()?;
    let nodes = |kind: NodeKind| stats.by_node_kind.get(kind.as_str()).copied().unwrap_or(0);
    Ok(FrameworkReport {
        routes_found: nodes(NodeKind::Route),
        tables_found: nodes(NodeKind::Table),
        events_found: nodes(NodeKind::Event),
        framework_edges_added: stats.by_provenance.get(Provenance::FrameworkRule.as_str()).copied().unwrap_or(0),
    })
}

fn find_enclosing_symbol(syms: &[&Node], file_path: &str, line_no: i64) -> String {
    syms.iter()
        .filter(|n| n.start_line <= line_no && n.end_line >= line_no)
        .min_by_key(|n| (n.end_line - n.start_line).max(0))
        .map(|n| n.id.clone())
        .unwrap_or_else(|| file_node_id(file_path))
}

/// A route that the structure of a file defines, and not a call such as `app.get("/x", handler)`.
struct FileRoute {
    method: String,
    path: String,
    /// The name of the function that answers. Empty when it has none.
    handler: String,
    /// Where that function is, if several can have the name
    handler_line: Option<i64>,
    line: i64,
}

fn routes_of_file(rel_path: &str, source: &str) -> Vec<FileRoute> {
    let Some(lang) = Language::from_path(Path::new(rel_path)) else {
        return Vec::new();
    };
    // Next.js, App Router: the folder is the URL and the export is the method
    if let Some(url) = next_route_path(rel_path) {
        return named_exports(lang, source)
            .into_iter()
            .filter(|export| HTTP_METHODS.contains(&export.name.as_str()))
            .map(|export| FileRoute {
                method: export.name,
                path: url.clone(),
                handler: export.local,
                handler_line: None,
                line: export.line,
            })
            .collect();
    }
    // Next.js, Pages Router: the file is the URL and its default export answers every method
    if let Some(url) = next_pages_api_path(rel_path) {
        return default_export(lang, source)
            .into_iter()
            .map(|export| FileRoute {
                method: "ANY".into(),
                path: url.clone(),
                handler: export.local,
                handler_line: None,
                line: export.line,
            })
            .collect();
    }
    nest_routes(lang, source)
        .into_iter()
        .map(|route| FileRoute {
            method: route.method.into(),
            path: route.path,
            handler: route.handler,
            handler_line: Some(route.handler_line),
            line: route.line,
        })
        .collect()
}

struct ExposedRoute<'a> {
    method: &'static str,
    path: String,
    /// The rest of the line after the call's opening parenthesis: `"/orders", handler);`
    args: &'a str,
}

fn detect_exposed_route<'a>(
    line: &'a str,
    source_from_line: &'a str,
    is_code: &dyn Fn(usize) -> bool,
) -> Option<ExposedRoute<'a>> {
    let lower = line.to_ascii_lowercase();
    let patterns: &[(&str, &str)] = &[
        (".get(", "GET"),
        (".post(", "POST"),
        (".put(", "PUT"),
        (".delete(", "DELETE"),
        (".patch(", "PATCH"),
        ("@getmapping(", "GET"),
        ("@postmapping(", "POST"),
        ("@putmapping(", "PUT"),
        ("@deletemapping(", "DELETE"),
        ("@patchmapping(", "PATCH"),
        ("[httpget(", "GET"),
        ("[httppost(", "POST"),
        ("[httpput(", "PUT"),
        ("[httpdelete(", "DELETE"),
        ("[httppatch(", "PATCH"),
        ("#[get(", "GET"),
        ("#[post(", "POST"),
        ("#[put(", "PUT"),
        ("#[delete(", "DELETE"),
        ("#[patch(", "PATCH"),
        (".route(", "ANY"),
    ];
    let is_decorator_line = line.starts_with('@') || line.starts_with('[') || line.starts_with("#[");
    for &(pat, method) in patterns {
        for (pos, _) in lower.match_indices(pat) {
            if pat.starts_with('.') {
                let before = lower[..pos].trim_end();
                let receiver = before
                    .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or("");
                let is_chained = before.ends_with(')');

                // HTTP clients and containers have the same methods
                if matches!(
                    receiver,
                    "axios"
                        | "client"
                        | "httpclient"
                        | "http_client"
                        | "requests"
                        | "session"
                        | "got"
                        | "superagent"
                        | "ky"
                        | "map"
                        | "hashmap"
                        | "btreemap"
                        | "dict"
                        | "cache"
                        | "store"
                        | "config"
                        | "env"
                        | "params"
                        | "query"
                        | "headers"
                        | "cookies"
                        | "localstorage"
                        | "sessionstorage"
                        | "storage"
                        | "searchparams"
                        | "formdata"
                        | "meta"
                        | "registry"
                        | "props"
                        | "state"
                        | "attrs"
                        | "node"
                        | "nodes"
                        | "edges"
                        | "files"
                        | "symbols"
                ) || lower.contains("fetch(")
                {
                    continue;
                }

                // `obj.get("/key")` is usually a lookup, so ask for a router-like receiver or a handler
                if matches!(pat, ".get(" | ".delete(") && !is_decorator_line {
                    let after = &source_from_line[pos + pat.len()..];
                    let has_handler_arg = has_second_call_arg(after);
                    let looks_like_router = is_chained || is_router_receiver(receiver);
                    if !looks_like_router && !has_handler_arg {
                        continue;
                    }
                    // `map.get("/k", fallback)` has two arguments as well
                    if !looks_like_router && matches!(receiver, "self" | "this" | "obj" | "data" | "res" | "req" | "url") {
                        continue;
                    }
                }
            }

            let after = &source_from_line[pos + pat.len()..];
            let after = if pat.starts_with('.') { after } else { skip_argument_name(after) };
            if let Some(path) = extract_first_quoted(after) {
                if path.starts_with('/') && is_code(pos) {
                    return Some(ExposedRoute { method, path, args: after });
                }
            }
        }
    }
    None
}

/// True when a line that looks like a route handler is really a test sending a request, such as
/// supertest's `request(app).get("/api/orders")`. It is then recorded as a caller of the route.
///
/// The test is what the call hands over, not what the client is called: serving a route needs a
/// function (`app.get("/x", handler)`), requesting one does not. When in doubt the answer is `false`,
/// because an extra route in a test is easier to live with than a real one that is missing.
fn is_test_client_call(rel_path: &str, line: &str, route: &ExposedRoute<'_>) -> bool {
    // Decorators put the handler on the next line, and `.route("/x")` often puts it in the next call
    let handler_is_elsewhere =
        line.starts_with('@') || line.starts_with('[') || line.starts_with("#[") || route.method == "ANY";
    if handler_is_elsewhere || !is_test_file(rel_path) {
        return false;
    }
    let Some(after_path) = text_after_first_quoted(route.args) else {
        return false;
    };
    match after_path.strip_prefix(',') {
        // Python clients name what they send: `client.post("/x", json=body)`
        Some(second_arg) => is_keyword_arg(second_arg),
        // Kotlin and Swift can write the handler after the call: `app.get("/x") { ... }`
        None => !after_path.strip_prefix(')').is_some_and(|rest| rest.trim_start().starts_with('{')),
    }
}

/// `json=body`, but not a comparison (`a == b`) or an arrow function (`ctx => ...`).
fn is_keyword_arg(arg: &str) -> bool {
    let arg = arg.trim_start();
    let name_len = arg.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(arg.len());
    let after_name = arg[name_len..].trim_start();
    name_len > 0 && after_name.starts_with('=') && !after_name.starts_with("==") && !after_name.starts_with("=>")
}

fn is_router_receiver(receiver: &str) -> bool {
    matches!(
        receiver,
        "app"
            | "router"
            | "api"
            | "server"
            | "r"
            | "mux"
            | "bp"
            | "blueprint"
            | "fastify"
            | "hono"
            | "elysia"
            | "express"
            | "gin"
            | "echo"
            | "fiber"
            | "group"
            | "routes"
            | "route"
            | "endpoints"
            | "http"
            | "web"
            | "svc"
            | "service"
            | "controller"
            | "v1"
            | "v2"
    ) || receiver.ends_with("router")
        || receiver.ends_with("app")
        || receiver.ends_with("routes")
        || receiver.ends_with("api")
        || receiver.ends_with("server")
        || receiver.ends_with("group")
}

fn has_second_call_arg(after_open_paren: &str) -> bool {
    text_after_first_quoted(after_open_paren).is_some_and(|rest| rest.starts_with(','))
}

/// What follows the string that `s` starts with: `, handler);` for `"/orders", handler);`.
fn text_after_first_quoted(s: &str) -> Option<&str> {
    let trimmed = s.trim_start();
    let quote = trimmed.chars().next().filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let (_, rest) = trimmed[quote.len_utf8()..].split_once(quote)?;
    Some(rest.trim_start())
}

/// `source` is the file from the start of `line`, because a call's options are often on the next lines.
fn detect_called_route(
    line: &str,
    source: &str,
    is_code: &dyn Fn(usize) -> bool,
) -> Option<(&'static str, String)> {
    let lower = line.to_ascii_lowercase();
    let patterns: &[(&str, &str)] = &[
        ("fetch(", "GET"),
        ("axios.get(", "GET"),
        ("axios.post(", "POST"),
        ("axios.put(", "PUT"),
        ("axios.patch(", "PATCH"),
        ("axios.delete(", "DELETE"),
    ];
    for &(pat, default_method) in patterns {
        for (pos, _) in lower.match_indices(pat) {
            let args = &source[pos + pat.len()..];
            if let Some(path) = read_called_path(args) {
                if path.starts_with('/') && is_code(pos) {
                    let method = (pat == "fetch(").then(|| read_fetch_method(args)).flatten();
                    return Some((method.unwrap_or(default_method), path));
                }
            }
        }
    }
    None
}

fn detect_event_op(line: &str, is_code: &dyn Fn(usize) -> bool) -> Option<(String, bool)> {
    let lower = line.to_ascii_lowercase();
    for (pat, is_pub) in [
        (".emit(", true),
        (".publish(", true),
        (".subscribe(", false),
        (".on(", false),
    ] {
        for (pos, _) in lower.match_indices(pat) {
            let after = &line[pos + pat.len()..];
            if let Some(ev) = extract_first_quoted(after) {
                if !ev.is_empty() && !ev.contains(' ') && ev.len() <= 64 && is_code(pos) {
                    return Some((ev, is_pub));
                }
            }
        }
    }
    None
}

/// `"/x")` for `value = "/x")` and `path = {"/x", "/y"})`, as in Java and C# annotations.
fn skip_argument_name(args: &str) -> &str {
    let args = args.trim_start();
    let name = args.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(args.len());
    let value = match args[..name].to_ascii_lowercase().as_str() {
        "value" | "path" => args[name..].trim_start().strip_prefix('=').unwrap_or(args),
        _ => args,
    };
    value.trim_start().trim_start_matches('{')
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

const HTTP_METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// The URL that a Next.js App Router file serves: `/api/orders/:id` for `app/api/orders/[id]/route.ts`.
fn next_route_path(rel_path: &str) -> Option<String> {
    let mut folders: Vec<&str> = rel_path.split('/').collect();
    let file = folders.pop()?;
    if !matches!(file, "route.ts" | "route.tsx" | "route.js" | "route.jsx") {
        return None;
    }
    // In `packages/app/src/app` and `apps/app/app`, the second `app` holds the routes
    let is_package = |i: usize| i > 0 && matches!(folders[i - 1], "apps" | "packages");
    let apps: Vec<usize> = (0..folders.len()).filter(|i| folders[*i] == "app").collect();
    let in_src = apps.iter().find(|i| **i > 0 && folders[**i - 1] == "src");
    let app = *in_src.or_else(|| apps.iter().find(|i| !is_package(**i))).or(apps.first())?;

    let mut url = String::new();
    for folder in &folders[app + 1..] {
        if folder.starts_with('_') {
            return None; // Private folders have no URL
        }
        let is_group = folder.starts_with('(') && folder.ends_with(')');
        if is_group || folder.starts_with('@') {
            continue; // Groups and slots are not part of the URL
        }
        push_next_segment(&mut url, folder);
    }
    Some(if url.is_empty() { "/".to_string() } else { url })
}

/// The URL that a Next.js Pages Router file serves: `/api/orders/:id` for `pages/api/orders/[id].ts`.
fn next_pages_api_path(rel_path: &str) -> Option<String> {
    let (folders, file) = rel_path.rsplit_once('/')?;
    let (name, extension) = file.rsplit_once('.')?;
    let is_page = matches!(extension, "ts" | "tsx" | "js" | "jsx") && !name.ends_with(".d") && name != "_middleware";
    if !is_page || is_test_file(rel_path) {
        return None;
    }
    let folders: Vec<&str> = folders.split('/').collect();
    let pages = folders.windows(2).position(|pair| pair == ["pages", "api"])?;
    let mut url = String::new();
    for folder in &folders[pages + 1..] {
        push_next_segment(&mut url, folder);
    }
    if name != "index" {
        push_next_segment(&mut url, name);
    }
    Some(url)
}

/// Adds `/:id` for `[id]`, `/*slug` for `[...slug]` and `/*slug?` for `[[...slug]]`.
fn push_next_segment(url: &mut String, folder: &str) {
    let inside = |open, close| folder.strip_prefix(open).and_then(|f| f.strip_suffix(close));
    url.push('/');
    if let Some(name) = inside("[[...", "]]") {
        url.push_str(&format!("*{name}?"));
    } else if let Some(name) = inside("[...", "]") {
        url.push_str(&format!("*{name}"));
    } else if let Some(name) = inside("[", "]") {
        // `:user-id` would mean `:user` with a suffix
        let is_plain = name.chars().all(|c| c.is_alphanumeric() || c == '_');
        url.push_str(&if is_plain { format!(":{name}") } else { format!("{{{name}}}") });
    } else {
        url.push_str(folder);
    }
}

/// Finds what decorators belong to. Remembers the last stack of decorators, so that a long one is only
/// walked once.
#[derive(Default)]
struct Decorators {
    stack: std::ops::Range<usize>,
    line: i64,
}

impl Decorators {
    /// The line of the function or class that the decorator at `offset` belongs to, below any other
    /// decorators and comments: `def read_order` for a `@app.get(` that spans several lines.
    fn line_of_function(&mut self, source: &str, text: &SourceText<'_>, offset: usize) -> i64 {
        if self.stack.contains(&offset) {
            return self.line;
        }
        let mut at = offset;
        loop {
            at = end_of_decorator(source, text, at);
            loop {
                at += source[at..].len() - source[at..].trim_start().len();
                match text.end_of_text(at) {
                    Some(end) => at = end,
                    None => break,
                }
            }
            if !source[at..].starts_with(['@', '[']) && !source[at..].starts_with("#[") {
                break;
            }
        }
        self.stack = offset..at;
        self.line = source[..at].matches('\n').count() as i64 + 1;
        self.line
    }
}

/// Where `@name.path(...)`, `@routers['v1'].get(...)`, `[...]` or `#[...]` ends.
fn end_of_decorator(source: &str, text: &SourceText<'_>, offset: usize) -> usize {
    let is_name = |c: char| c.is_alphanumeric() || matches!(c, '@' | '#' | '_' | '.' | ':');
    let mut at = offset;
    loop {
        at += source[at..].find(|c| !is_name(c)).unwrap_or(source.len() - at);
        if !source[at..].starts_with(['(', '[', '{']) {
            return at;
        }
        at = end_of_brackets(source, text, at);
        if !source[at..].starts_with(['.', '(', '[']) {
            return at;
        }
    }
}

/// Where the bracket that opens at `start` closes.
fn end_of_brackets(source: &str, text: &SourceText<'_>, start: usize) -> usize {
    let mut at = start;
    let mut depth = 0usize;
    while let Some(c) = source[at..].chars().next() {
        if let Some(end) = text.end_of_text(at).or_else(|| end_of_char_literal(source, at)) {
            at = end;
            continue;
        }
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        at += c.len_utf8();
        if depth == 0 {
            break;
        }
    }
    at
}

/// `'('` in Java, C# and Rust.
fn end_of_char_literal(source: &str, at: usize) -> Option<usize> {
    let value = source[at..].strip_prefix('\'')?;
    let len = value.strip_prefix('\\').unwrap_or(value).chars().next()?.len_utf8() + usize::from(value.starts_with('\\'));
    value[len..].starts_with('\'').then_some(at + len + 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_request(path: &str, line: &str) -> bool {
        let route = detect_exposed_route(line, line, &|_| true).unwrap_or_else(|| panic!("no route: {line}"));
        is_test_client_call(path, line, &route)
    }

    #[test]
    fn tests_that_send_a_request_are_callers() {
        for line in [
            r#"await request(app).get("/api/orders").expect(200);"#,
            r#"supertest(app).post('/api/orders').send({ id: 1 });"#,
            r#"const res = await chai.request(app).delete(`/api/orders`);"#,
            r#"const res = await api.get("/api/orders");"#,
            r#"if (await request(app).get("/api/orders")) {"#,
            r#"res = test_client.post("/api/orders", json={"id": 1})"#,
            r#"given().when().get("/api/orders").then().statusCode(200);"#,
        ] {
            assert!(is_request("tests/orders.test.ts", line), "{line}");
            assert!(!is_request("src/orders.ts", line), "only test files send test requests: {line}");
        }
    }

    #[test]
    fn small_servers_inside_tests_still_serve_their_routes() {
        for line in [
            r#"app.get("/api/orders", (req, res) => res.redirect("/login"));"#,
            r#"app.get("/api/orders", ctx => ctx.json([]));"#,
            r#"app.post("/api/orders","#,
            r#"router.Get("/api/orders", listOrders)"#,
            r#"app.route("/api/orders").get(listOrders);"#,
            r#"@app.get("/api/orders")"#,
            r#"[HttpGet("/api/orders")]"#,
            r#"app.get("/api/orders") { ctx -> ctx.json(orders) }"#,
        ] {
            assert!(!is_request("tests/orders.test.ts", line), "{line}");
        }
    }

    #[test]
    fn next_js_folders_become_urls() {
        for (path, url) in [
            ("app/api/orders/route.ts", "/api/orders"),
            ("apps/app/app/api/orders/route.ts", "/api/orders"),
            ("packages/app/src/app/x/route.ts", "/x"),
            ("apps/app/x/route.ts", "/x"),
            ("app/app/route.ts", "/app"),
            ("app/users/[user-id]/[id]/route.js", "/users/{user-id}/:id"),
        ] {
            assert_eq!(next_route_path(path).as_deref(), Some(url), "{path}");
        }
        assert_eq!(next_route_path("src/route.ts"), None);

        for (path, url) in [
            ("pages/api/index.ts", Some("/api")),
            ("src/pages/api/orders/[id].ts", Some("/api/orders/:id")),
            ("apps/web/pages/api/docs/[[...slug]].js", Some("/api/docs/*slug?")),
            ("pages/api/orders/index.tsx", Some("/api/orders")),
            ("pages/api/types.d.ts", None),
            ("pages/api/orders.test.ts", None),
            ("pages/api/readme.md", None),
            ("pages/orders.tsx", None),
            ("src/api/orders.ts", None),
        ] {
            assert_eq!(next_pages_api_path(path).as_deref(), url, "{path}");
        }
    }

    #[test]
    fn annotations_can_name_their_path() {
        for (line, route) in [
            (r#"@GetMapping(value = "/x")"#, "GET /x"),
            (r#"@PatchMapping(path = {"/x", "/y"})"#, "PATCH /x"),
            (r#"[HttpDelete("/x")]"#, "DELETE /x"),
            (r##"#[put("/x")]"##, "PUT /x"),
        ] {
            let found = detect_exposed_route(line, line, &|_| true).unwrap();
            assert_eq!(format!("{} {}", found.method, found.path), route);
        }
    }

    #[test]
    fn decorators_end_at_their_function() {
        for (path, source) in [
            ("a.py", "@routers['v1'].get('/x')\ndef FN(): pass\n"),
            ("a.py", "@app.get('/x')(y)\n@limit('5').per('x')\n@mark(1)(2)\ndef FN(): pass\n"),
            ("A.java", "class A {\n@GetMapping(\"/x\")\n@Csv(delimiter = '(', b = '\\\\')\nvoid FN() {}\n}\n"),
            ("a.rs", "#[get(\"/x\")]\n#[x(sep = '[')]\nfn FN<'a>() {}\n"),
        ] {
            let text = SourceText::new(path, source);
            let start = source.find(['@', '#']).unwrap();
            let line = Decorators::default().line_of_function(source, &text, start);
            assert!(source.lines().nth(line as usize - 1).unwrap().contains("FN"), "{source}");
        }
    }
}

use anyhow::Result;
use codegraph_store::{Edge, EdgeKind, GraphStore, Node, NodeKind, Provenance};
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

/// Declarative, deterministic framework boundary extractor (`Provenance::FrameworkRule`):
/// - HTTP routes (`EXPOSES_ROUTE`, `CALLS_ROUTE`)
/// - SQL / ORM tables (`READS_TABLE`, `WRITES_TABLE`)
/// - Pub/Sub events (`PUBLISHES_EVENT`, `SUBSCRIBES_EVENT`)
pub fn extract_framework_boundaries(
    repo_root: &Path,
    store: &mut GraphStore,
) -> Result<FrameworkReport> {
    let files = store.list_files()?;
    let enriched = store.list_file_enriched_hashes()?;
    let dirty_files: Vec<_> = files
        .iter()
        .filter(|f| enriched.get(&f.path).map(|s| s.as_str()) != Some(f.content_hash.as_str()))
        .collect();

    // Fast path: zero dirty files -> prune any orphaned nodes/edges and return live counts (0 disk reads)
    if dirty_files.is_empty() {
        prune_orphaned_framework_nodes(store)?;
        return query_framework_report(store);
    }

    let full_refresh = dirty_files.len() == files.len();
    let dirty_paths: HashSet<&str> = dirty_files.iter().map(|f| f.path.as_str()).collect();

    let mut boundary_nodes: HashMap<String, Node> = HashMap::new();
    let mut edges: Vec<Edge> = Vec::new();

    for f in &dirty_files {
        let abs = repo_root.join(&f.path);
        let Ok(content) = std::fs::read_to_string(&abs) else {
            continue;
        };
        let file_nodes = store.list_nodes_in_file(&f.path)?;
        let file_syms: Vec<&Node> = file_nodes
            .iter()
            .filter(|n| {
                !matches!(
                    n.kind,
                    NodeKind::File | NodeKind::Route | NodeKind::Table | NodeKind::Event
                )
            })
            .collect();

        for (idx, line) in content.lines().enumerate() {
            let line_no = idx as i64 + 1;
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("//")
                || (trimmed.starts_with('#') && !trimmed.starts_with("#["))
            {
                continue;
            }

            let owner_id = find_enclosing_symbol(&file_syms, &f.path, line_no);

            // 1. HTTP Route exposure (Express/FastAPI/Flask/Spring/ASP.NET/Gin/Axum/Actix)
            if let Some((method, route_path)) = detect_exposed_route(trimmed) {
                let norm = format!("{} {}", method.to_ascii_uppercase(), route_path);
                let rid = format!("route::{norm}");
                boundary_nodes.entry(rid.clone()).or_insert_with(|| {
                    let mut n = Node::new(
                        rid.clone(),
                        NodeKind::Route,
                        norm.clone(),
                        format!("http::{norm}"),
                        f.path.clone(),
                        line_no,
                        line_no,
                    );
                    n.signature = trimmed.chars().take(120).collect();
                    n
                });
                // For decorator/attribute lines (`@app.get`, `[HttpGet]`, `@GetMapping`), attach to next line's handler if available
                let handler_id = if trimmed.starts_with('@')
                    || trimmed.starts_with('[')
                    || trimmed.starts_with("#[")
                {
                    find_enclosing_symbol(&file_syms, &f.path, line_no + 1)
                } else {
                    owner_id.clone()
                };
                edges.push(Edge::new(
                    handler_id,
                    rid,
                    EdgeKind::ExposesRoute,
                    Provenance::FrameworkRule,
                    0.95,
                    line_no,
                ));
            }

            // 2. Client HTTP calls (`fetch("/api/...")`, `axios.post("/api/...")`)
            if let Some((method, route_path)) = detect_called_route(trimmed) {
                let norm = format!("{} {}", method.to_ascii_uppercase(), route_path);
                let rid = format!("route::{norm}");
                boundary_nodes.entry(rid.clone()).or_insert_with(|| {
                    Node::new(
                        rid.clone(),
                        NodeKind::Route,
                        norm.clone(),
                        format!("http::{norm}"),
                        f.path.clone(),
                        line_no,
                        line_no,
                    )
                });
                edges.push(Edge::new(
                    owner_id.clone(),
                    rid,
                    EdgeKind::CallsRoute,
                    Provenance::FrameworkRule,
                    0.90,
                    line_no,
                ));
            }

            // 3. SQL / ORM table reads and writes
            for (table, is_write) in detect_sql_table_ops(trimmed) {
                let tid = format!("table::{table}");
                boundary_nodes.entry(tid.clone()).or_insert_with(|| {
                    Node::new(
                        tid.clone(),
                        NodeKind::Table,
                        table.clone(),
                        format!("db::{table}"),
                        f.path.clone(),
                        line_no,
                        line_no,
                    )
                });
                edges.push(Edge::new(
                    owner_id.clone(),
                    tid,
                    if is_write {
                        EdgeKind::WritesTable
                    } else {
                        EdgeKind::ReadsTable
                    },
                    Provenance::FrameworkRule,
                    0.92,
                    line_no,
                ));
            }

            // 4. Pub/Sub events (`emit("...")`, `publish("...")`, `on("...")`, `subscribe("...")`)
            if let Some((event_name, is_publish)) = detect_event_op(trimmed) {
                let eid = format!("event::{event_name}");
                boundary_nodes.entry(eid.clone()).or_insert_with(|| {
                    Node::new(
                        eid.clone(),
                        NodeKind::Event,
                        event_name.clone(),
                        format!("event::{event_name}"),
                        f.path.clone(),
                        line_no,
                        line_no,
                    )
                });
                edges.push(Edge::new(
                    owner_id.clone(),
                    eid,
                    if is_publish {
                        EdgeKind::PublishesEvent
                    } else {
                        EdgeKind::SubscribesEvent
                    },
                    Provenance::FrameworkRule,
                    0.90,
                    line_no,
                ));
            }
        }
    }

    // Wrap boundary node + FrameworkRule edge replacement in ONE atomic SQLite transaction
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

        GraphStore::upsert_nodes_in_tx(&tx, &new_nodes)?;
        GraphStore::upsert_edges_in_tx(&tx, &edges)?;

        // Remove any dangling FrameworkRule edges and orphaned route/table/event nodes
        tx.execute(
            r#"
            DELETE FROM edges
            WHERE provenance = 'FRAMEWORK_RULE'
              AND src_id NOT IN (SELECT id FROM nodes)
            "#,
            [],
        )?;
        tx.execute(
            r#"
            DELETE FROM nodes
            WHERE kind IN ('route', 'table', 'event')
              AND id NOT IN (SELECT dst_id FROM edges WHERE provenance = 'FRAMEWORK_RULE')
              AND id NOT IN (SELECT src_id FROM edges WHERE provenance = 'FRAMEWORK_RULE')
            "#,
            [],
        )?;
        tx.commit()?;
    }

    query_framework_report(store)
}

fn prune_orphaned_framework_nodes(store: &mut GraphStore) -> Result<()> {
    let tx = store.conn_mut().transaction()?;
    tx.execute(
        r#"
        DELETE FROM edges
        WHERE provenance = 'FRAMEWORK_RULE'
          AND src_id NOT IN (SELECT id FROM nodes)
        "#,
        [],
    )?;
    tx.execute(
        r#"
        DELETE FROM nodes
        WHERE kind IN ('route', 'table', 'event')
          AND id NOT IN (SELECT dst_id FROM edges WHERE provenance = 'FRAMEWORK_RULE')
          AND id NOT IN (SELECT src_id FROM edges WHERE provenance = 'FRAMEWORK_RULE')
        "#,
        [],
    )?;
    tx.commit()?;
    Ok(())
}

fn query_framework_report(store: &GraphStore) -> Result<FrameworkReport> {
    let conn = store.conn();
    let routes_found: usize = conn.query_row(
        "SELECT COUNT(*) FROM nodes WHERE kind = 'route'",
        [],
        |r| r.get(0),
    )?;
    let tables_found: usize = conn.query_row(
        "SELECT COUNT(*) FROM nodes WHERE kind = 'table'",
        [],
        |r| r.get(0),
    )?;
    let events_found: usize = conn.query_row(
        "SELECT COUNT(*) FROM nodes WHERE kind = 'event'",
        [],
        |r| r.get(0),
    )?;
    let framework_edges_added: usize = conn.query_row(
        "SELECT COUNT(*) FROM edges WHERE provenance = 'FRAMEWORK_RULE'",
        [],
        |r| r.get(0),
    )?;
    Ok(FrameworkReport {
        routes_found,
        tables_found,
        events_found,
        framework_edges_added,
    })
}

fn find_enclosing_symbol(syms: &[&Node], file_path: &str, line_no: i64) -> String {
    // Pick the innermost (smallest span) symbol enclosing `line_no`
    syms.iter()
        .filter(|n| n.start_line <= line_no && n.end_line >= line_no)
        .min_by_key(|n| (n.end_line - n.start_line).max(0))
        .map(|n| n.id.clone())
        .unwrap_or_else(|| format!("file::{file_path}"))
}

fn detect_exposed_route(line: &str) -> Option<(&'static str, String)> {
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
        ("[httpget(", "GET"),
        ("[httppost(", "POST"),
        ("#[get(", "GET"),
        ("#[post(", "POST"),
        (".route(", "ANY"),
    ];
    let is_decorator_line = line.starts_with('@') || line.starts_with('[') || line.starts_with("#[");
    for &(pat, method) in patterns {
        if let Some(pos) = lower.find(pat) {
            if pat.starts_with('.') {
                let before = lower[..pos].trim_end();
                let receiver = before
                    .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or("");
                let is_chained = before.ends_with(')');

                // Reject known HTTP clients and key/value containers (`map.get("/...")`, `axios.get(...)`, etc.)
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

                // For heavily overloaded `.get(` / `.delete(`, require a decorator, router-like receiver,
                // or a second handler argument (eliminates `obj.get("/key")` container lookups).
                if matches!(pat, ".get(" | ".delete(") && !is_decorator_line {
                    let after = &line[pos + pat.len()..];
                    let has_handler_arg = has_second_call_arg(after);
                    let looks_like_router = is_chained || is_router_receiver(receiver);
                    if !looks_like_router && !has_handler_arg {
                        continue;
                    }
                    // Even with 2 args (`map.get("/k", defaultVal)`), reject obviously generic non-router names
                    if !looks_like_router && matches!(receiver, "self" | "this" | "obj" | "data" | "res" | "req" | "url") {
                        continue;
                    }
                }
            }

            let after = &line[pos + pat.len()..];
            if let Some(path) = extract_first_quoted(after) {
                if path.starts_with('/') {
                    return Some((method, path));
                }
            }
        }
    }
    None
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
    let trimmed = after_open_paren.trim_start();
    let Some(quote) = trimmed.chars().next() else {
        return false;
    };
    if quote != '"' && quote != '\'' && quote != '`' {
        return false;
    }
    let rest = &trimmed[quote.len_utf8()..];
    let Some(end) = rest.find(quote) else {
        return false;
    };
    let after_str = rest[end + quote.len_utf8()..].trim_start();
    after_str.starts_with(',')
}

fn detect_called_route(line: &str) -> Option<(&'static str, String)> {
    let lower = line.to_ascii_lowercase();
    let patterns: &[(&str, &str)] = &[
        ("fetch(", "GET"),
        ("axios.get(", "GET"),
        ("axios.post(", "POST"),
        ("axios.put(", "PUT"),
        ("axios.delete(", "DELETE"),
    ];
    for &(pat, default_method) in patterns {
        if let Some(pos) = lower.find(pat) {
            let after = &line[pos + pat.len()..];
            if let Some(path) = extract_first_quoted(after) {
                if path.starts_with('/') {
                    let method = if pat == "fetch(" && lower.contains("post") {
                        "POST"
                    } else {
                        default_method
                    };
                    return Some((method, path));
                }
            }
        }
    }
    None
}

fn detect_sql_table_ops(line: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let upper = line.to_ascii_uppercase();
    let tokens: Vec<&str> = line
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|t| !t.is_empty())
        .collect();

    if upper.contains("SELECT ") && upper.contains(" FROM ") {
        for w in tokens.windows(2) {
            if w[0].eq_ignore_ascii_case("FROM") && is_valid_table_name(w[1]) {
                out.push((w[1].to_ascii_lowercase(), false));
            }
        }
    }
    if upper.contains("INSERT INTO ") {
        for w in tokens.windows(3) {
            if w[0].eq_ignore_ascii_case("INSERT")
                && w[1].eq_ignore_ascii_case("INTO")
                && is_valid_table_name(w[2])
            {
                out.push((w[2].to_ascii_lowercase(), true));
            }
        }
    }
    if upper.contains("UPDATE ") && upper.contains(" SET ") {
        for w in tokens.windows(2) {
            if w[0].eq_ignore_ascii_case("UPDATE") && is_valid_table_name(w[1]) {
                out.push((w[1].to_ascii_lowercase(), true));
            }
        }
    }
    if upper.contains("DELETE FROM ") {
        for w in tokens.windows(3) {
            if w[0].eq_ignore_ascii_case("DELETE")
                && w[1].eq_ignore_ascii_case("FROM")
                && is_valid_table_name(w[2])
            {
                out.push((w[2].to_ascii_lowercase(), true));
            }
        }
    }
    out
}

fn detect_event_op(line: &str) -> Option<(String, bool)> {
    let lower = line.to_ascii_lowercase();
    for (pat, is_pub) in [
        (".emit(", true),
        (".publish(", true),
        (".subscribe(", false),
        (".on(", false),
    ] {
        if let Some(pos) = lower.find(pat) {
            let after = &line[pos + pat.len()..];
            if let Some(ev) = extract_first_quoted(after) {
                if !ev.is_empty() && !ev.contains(' ') && ev.len() <= 64 {
                    return Some((ev, is_pub));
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

fn is_valid_table_name(tok: &str) -> bool {
    tok.len() >= 2
        && !matches!(
            tok.to_ascii_uppercase().as_str(),
            "SELECT" | "WHERE" | "VALUES" | "SET" | "INTO" | "FROM" | "TABLE" | "DUAL"
        )
}

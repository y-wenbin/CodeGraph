use crate::embedded_ui::{embedded_ui_asset, has_embedded_ui};
use crate::pipeline::run_adaptive_enrichment;
use crate::pr_walkthrough::{git_ref_diff_health, list_git_refs};
use crate::workspace::{compute_repo_id, default_codegraph_home, list_registered_repos};
use anyhow::{anyhow, Result};
use codegraph_graph::{
    append_product_link, apply_product_manifest, arch_map, architecture_health,
    collect_product_context_for_node, compute_design_drift, context_pack, data_erd_map, ego_graph,
    feature_coverage, full_graph, graph_diff_with_health, impact_analysis, knowledge_for_node,
    load_knowledge_manifest, module_detail, probe_capabilities, product_map, render_offline_html,
    resolve_annotation_target, review_knowledge_item, sequence_trace, ticket_context, trace_flow,
    trace_ux, ContextIntent,
};
use codegraph_parser::sync_dirty_files;
use codegraph_store::{unix_now, Annotation, GraphStore, NodeKind};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

type GraphCache = Arc<Mutex<HashMap<(String, u64), Vec<u8>>>>;

pub struct ServerConfig {
    pub repo_root: PathBuf,
    pub db_path: PathBuf,
    pub ui_dist_dir: Option<PathBuf>,
    pub watch_interval_ms: u64,
}

pub struct ServerHandle {
    pub addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    revision: Arc<AtomicU64>,
}

impl ServerHandle {
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
    }
}

/// Starts the local HTTP + SSE server and blocks until shutdown (for CLI `codegraph serve`).
pub fn run_http_server(config: ServerConfig, host: &str, port: u16) -> Result<()> {
    let bind_addr = format!("{host}:{port}");
    let listener = TcpListener::bind(&bind_addr)?;
    let addr = listener.local_addr()?;
    eprintln!(
        "codegraph Explorer server listening on http://{addr} (repo: {})",
        config.repo_root.display()
    );
    let shutdown = Arc::new(AtomicBool::new(false));
    let revision = Arc::new(AtomicU64::new(1));
    serve_loop(listener, Arc::new(config), shutdown, revision)
}

/// Spawns an ephemeral server on `127.0.0.1:0` in a background thread for tests.
pub fn spawn_ephemeral_server(config: ServerConfig) -> Result<ServerHandle> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?;
    let shutdown = Arc::new(AtomicBool::new(false));
    let revision = Arc::new(AtomicU64::new(1));

    let cfg = Arc::new(config);
    let sd = Arc::clone(&shutdown);
    let rev = Arc::clone(&revision);
    thread::spawn(move || {
        let _ = serve_loop(listener, cfg, sd, rev);
    });

    Ok(ServerHandle {
        addr,
        shutdown,
        revision,
    })
}

fn serve_loop(
    listener: TcpListener,
    cfg: Arc<ServerConfig>,
    shutdown: Arc<AtomicBool>,
    revision: Arc<AtomicU64>,
) -> Result<()> {
    let graph_cache: GraphCache = Arc::new(Mutex::new(HashMap::new()));
    // Background dirty-file watcher pushing SSE revisions automatically
    {
        let cfg_w = Arc::clone(&cfg);
        let sd_w = Arc::clone(&shutdown);
        let rev_w = Arc::clone(&revision);
        let cache_w = Arc::clone(&graph_cache);
        thread::spawn(move || {
            let interval = Duration::from_millis(cfg_w.watch_interval_ms.max(250));
            while !sd_w.load(Ordering::SeqCst) {
                thread::sleep(interval);
                if sd_w.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(mut store) = GraphStore::open(&cfg_w.db_path) {
                    if let Ok(rep) = sync_dirty_files(&cfg_w.repo_root, &mut store) {
                        if rep.files_indexed > 0 || rep.files_deleted > 0 {
                            if let Err(e) = run_adaptive_enrichment(&cfg_w.repo_root, &mut store, None) {
                                eprintln!("[codegraph-server] warning: background enrichment failed: {e}");
                            }
                            if let Ok(mut guard) = cache_w.lock() {
                                guard.clear();
                            }
                            rev_w.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                }
            }
        });
    }

    listener.set_nonblocking(false)?;
    for incoming in listener.incoming() {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = incoming else {
            continue;
        };
        if shutdown.load(Ordering::SeqCst) {
            break;
        }
        let cfg_c = Arc::clone(&cfg);
        let sd_c = Arc::clone(&shutdown);
        let rev_c = Arc::clone(&revision);
        let cache_c = Arc::clone(&graph_cache);
        thread::spawn(move || {
            let _ = handle_connection(stream, &cfg_c, &sd_c, &rev_c, &cache_c);
        });
    }
    Ok(())
}

fn resolve_active_repo(params: &HashMap<String, String>, cfg: &ServerConfig) -> (PathBuf, PathBuf, String) {
    if let Some(req_repo) = params.get("repo").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let home = default_codegraph_home();
        let registered = list_registered_repos(&home);
        if let Some(entry) = registered.into_iter().find(|r| r.repo_id == req_repo) {
            let root = PathBuf::from(&entry.repo_root);
            let db = PathBuf::from(&entry.db_path);
            if root.is_dir() && db.is_file() {
                return (root, db, entry.repo_id);
            }
        }
    }
    let canon = cfg
        .repo_root
        .canonicalize()
        .unwrap_or_else(|_| cfg.repo_root.clone());
    let id = compute_repo_id(&canon);
    (canon, cfg.db_path.clone(), id)
}

fn handle_connection(
    mut stream: TcpStream,
    cfg: &ServerConfig,
    shutdown: &Arc<AtomicBool>,
    revision: &Arc<AtomicU64>,
    graph_cache: &GraphCache,
) -> Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));

    // Scope BufReader over `&mut stream` to avoid `try_clone()` OS socket duplication
    // races on Windows (Winsock2 WSAECONNRESET / error 10054).
    let (method, target, body_bytes) = {
        let mut reader = BufReader::new(&mut stream);
        let mut req_line = String::new();
        if reader.read_line(&mut req_line)? == 0 {
            return Ok(());
        }
        let parts: Vec<&str> = req_line.split_whitespace().collect();
        if parts.len() < 2 {
            drop(reader);
            let res = write_json(&mut stream, 400, &json!({ "error": "malformed request" }));
            finish_http_connection(stream);
            return res;
        }
        let method = parts[0].to_string();
        let target = parts[1].to_string();

        // Read headers
        let mut content_len: usize = 0;
        loop {
            let mut hline = String::new();
            if reader.read_line(&mut hline)? == 0 {
                break;
            }
            let trimmed = hline.trim();
            if trimmed.is_empty() {
                break;
            }
            if let Some((k, v)) = trimmed.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    content_len = v.trim().parse::<usize>().unwrap_or(0);
                }
            }
        }

        // Read optional body (capped at 1 MiB)
        let mut body_bytes = vec![0u8; content_len.min(1_048_576)];
        if !body_bytes.is_empty() {
            reader.read_exact(&mut body_bytes)?;
        }
        (method, target, body_bytes)
    };

    if method == "OPTIONS" {
        let res = write_raw(&mut stream, 204, "text/plain", b"");
        finish_http_connection(stream);
        return res;
    }

    let (path, query_str) = target.split_once('?').unwrap_or((target.as_str(), ""));
    let params = parse_query(query_str);

    // Server-Sent Events endpoint
    if method == "GET" && path == "/api/events" {
        return handle_sse(stream, shutdown, revision);
    }

    let res = if method == "GET" && path == "/api/graph" {
        // Fast cached byte path for GET /api/graph (keyed by repo_id + revision)
        let (_, db_path, repo_id) = resolve_active_repo(&params, cfg);
        let rev = revision.load(Ordering::SeqCst);
        let cache_key = (repo_id, rev);
        let cached_bytes = graph_cache
            .lock()
            .ok()
            .and_then(|guard| guard.get(&cache_key).cloned());
        if let Some(cached) = cached_bytes {
            write_raw(&mut stream, 200, "application/json; charset=utf-8", &cached)
        } else {
            let result = (|| -> Result<Vec<u8>> {
                let store = GraphStore::open(&db_path)?;
                let fg = full_graph(&store)?;
                Ok(serde_json::to_vec(&fg)?)
            })();
            match result {
                Ok(bytes) => {
                    if let Ok(mut guard) = graph_cache.lock() {
                        if guard.len() >= 8 {
                            guard.clear();
                        }
                        guard.insert(cache_key, bytes.clone());
                    }
                    write_raw(&mut stream, 200, "application/json; charset=utf-8", &bytes)
                }
                Err(e) => write_json(&mut stream, 400, &json!({ "error": e.to_string() })),
            }
        }
    } else if method == "GET" && path == "/api/export/html" {
        // Offline single-file HTML export download endpoint
        let (repo_root, db_path, _) = resolve_active_repo(&params, cfg);
        let title = repo_root
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("codegraph");
        match GraphStore::open(&db_path).and_then(|s| render_offline_html(&s, title)) {
            Ok(html) => {
                let filename = format!("{title}-codegraph.html");
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Disposition: attachment; filename=\"{filename}\"\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
                    html.len()
                );
                let mut payload = Vec::with_capacity(header.len() + html.len());
                payload.extend_from_slice(header.as_bytes());
                payload.extend_from_slice(html.as_bytes());
                stream.write_all(&payload)?;
                stream.flush()?;
                Ok(())
            }
            Err(e) => write_json(&mut stream, 400, &json!({ "error": e.to_string() })),
        }
    } else if path.starts_with("/api/") {
        match dispatch_api(&method, path, &params, &body_bytes, cfg, revision, graph_cache) {
            Ok((status, val)) => write_json(&mut stream, status, &val),
            Err(e) => write_json(&mut stream, 400, &json!({ "error": e.to_string() })),
        }
    } else {
        serve_static(&mut stream, path, cfg.ui_dist_dir.as_deref())
    };

    finish_http_connection(stream);
    res
}

/// Performs an RFC 9112 / Winsock2 graceful TCP half-close so Windows clients
/// never receive a spurious `WSAECONNRESET` (error 10054) while draining responses.
fn finish_http_connection(mut stream: TcpStream) {
    let _ = stream.shutdown(Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let mut drain = [0u8; 64];
    while let Ok(n) = stream.read(&mut drain) {
        if n == 0 {
            break;
        }
    }
}

fn handle_sse(
    mut stream: TcpStream,
    shutdown: &Arc<AtomicBool>,
    revision: &Arc<AtomicU64>,
) -> Result<()> {
    let header = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nAccess-Control-Allow-Origin: *\r\n\r\n";
    stream.write_all(header.as_bytes())?;
    let mut last_rev = revision.load(Ordering::SeqCst);
    let init_evt = format!(
        "event: connected\ndata: {{\"revision\":{last_rev}}}\n\n"
    );
    stream.write_all(init_evt.as_bytes())?;
    stream.flush()?;

    let mut ticks = 0u32;
    while !shutdown.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(150));
        let cur = revision.load(Ordering::SeqCst);
        if cur != last_rev {
            last_rev = cur;
            let msg = format!("event: reindex\ndata: {{\"revision\":{cur}}}\n\n");
            if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err() {
                break;
            }
        } else {
            ticks += 1;
            if ticks.is_multiple_of(100)
                && (stream.write_all(b": keepalive\n\n").is_err() || stream.flush().is_err())
            {
                break;
            }
        }
    }
    let _ = stream.shutdown(Shutdown::Write);
    Ok(())
}

fn dispatch_api(
    method: &str,
    path: &str,
    params: &HashMap<String, String>,
    body: &[u8],
    cfg: &ServerConfig,
    revision: &Arc<AtomicU64>,
    graph_cache: &GraphCache,
) -> Result<(u16, Value)> {
    let (active_root, active_db, active_repo_id) = resolve_active_repo(params, cfg);
    let mut store = GraphStore::open(&active_db)?;
    match (method, path) {
        ("GET", "/api/stats") => {
            let stats = store.stats()?;
            let git_head = store.get_meta("git_head")?.unwrap_or_default();
            Ok((
                200,
                json!({
                    "stats": stats,
                    "git_head": git_head,
                    "revision": revision.load(Ordering::SeqCst),
                    "repo": active_root.file_name().and_then(|s| s.to_str()).unwrap_or("repo"),
                    "repo_id": active_repo_id,
                    "repo_root": active_root.to_string_lossy()
                }),
            ))
        }
        ("GET", "/api/repos") => {
            let home = default_codegraph_home();
            Ok((
                200,
                json!({
                    "active_repo_id": active_repo_id,
                    "active_repo_root": active_root.to_string_lossy(),
                    "repos": list_registered_repos(&home)
                }),
            ))
        }
        ("GET", "/api/arch") => {
            let level = params.get("level").map(|s| s.as_str()).unwrap_or("domains");
            let scope = params.get("scope").map(|s| s.as_str());
            let res = arch_map(&store, level, scope)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/graph") => {
            let res = full_graph(&store)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/snapshots") => {
            let list: Vec<Value> = store
                .list_snapshots()?
                .into_iter()
                .map(|(name, git_head, created_at)| {
                    json!({ "name": name, "git_head": git_head, "created_at": created_at })
                })
                .collect();
            Ok((200, json!({ "snapshots": list })))
        }
        ("GET", "/api/diff") => {
            let base = params
                .get("base")
                .ok_or_else(|| anyhow!("missing query parameter `base`"))?;
            // An unknown snapshot would otherwise diff against nothing and report every
            // edge in the repository as newly added.
            if !store.list_snapshots()?.iter().any(|(name, _, _)| name == base) {
                return Ok((404, json!({ "error": format!("no snapshot named `{base}`") })));
            }
            let res = graph_diff_with_health(&store, base)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/git-refs") => {
            let refs = list_git_refs(&active_root);
            Ok((200, json!({ "refs": refs })))
        }
        ("GET", "/api/git-diff") => {
            let base = params
                .get("base")
                .ok_or_else(|| anyhow!("missing query parameter `base`"))?;
            match git_ref_diff_health(&active_root, &store, base) {
                Ok((health, walkthrough)) => Ok((
                    200,
                    json!({
                        "diff": health.diff,
                        "circular_dependencies": health.circular_dependencies,
                        "walkthrough": walkthrough
                    }),
                )),
                Err(e) => Ok((404, json!({ "error": e.to_string() }))),
            }
        }
        ("GET", "/api/sequence") => {
            let q = params
                .get("q")
                .or_else(|| params.get("entry"))
                .ok_or_else(|| anyhow!("missing query parameter `q`"))?;
            let depth = params
                .get("depth")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(8);
            let res = sequence_trace(&store, q, depth)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/data-erd") => {
            let res = data_erd_map(&store)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/module") => {
            let id = params
                .get("id")
                .ok_or_else(|| anyhow!("missing query parameter `id`"))?;
            let res = module_detail(&store, id)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/capabilities") => {
            let cap = probe_capabilities(&active_root, &store)?;
            Ok((200, serde_json::to_value(cap)?))
        }
        ("GET", "/api/product") => {
            let scope = params.get("scope").map(|s| s.as_str());
            let res = product_map(&store, scope)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/trace-ux") => {
            let q = params
                .get("q")
                .ok_or_else(|| anyhow!("missing query parameter `q`"))?;
            let depth = params
                .get("depth")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(8);
            let res = trace_ux(&store, q, depth)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/ticket") => {
            let q = params
                .get("q")
                .or_else(|| params.get("id"))
                .ok_or_else(|| anyhow!("missing query parameter `q`"))?;
            let res = ticket_context(&store, q)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/design-drift") => {
            let res = compute_design_drift(&store)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/feature-coverage") => {
            let res = feature_coverage(&store)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("POST", "/api/product/link") => {
            let payload: Value = serde_json::from_slice(body)?;
            let feature_id = payload
                .get("feature_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing `feature_id`"))?;
            let feature_name = payload
                .get("feature_name")
                .and_then(|v| v.as_str())
                .unwrap_or(feature_id);
            let symbol = payload.get("symbol").and_then(|v| v.as_str());
            let ticket_id = payload.get("ticket_id").and_then(|v| v.as_str());
            let design_url = payload.get("design_url").and_then(|v| v.as_str());

            let manifest = append_product_link(
                &active_root,
                feature_id,
                feature_name,
                symbol,
                ticket_id,
                design_url,
            )?;
            let rep = apply_product_manifest(&active_root, &mut store)?;
            if let Err(e) = probe_capabilities(&active_root, &store) {
                eprintln!("[codegraph-server] warning: capability probe failed after product link: {e}");
            }
            if let Ok(mut guard) = graph_cache.lock() {
                guard.clear();
            }
            revision.fetch_add(1, Ordering::SeqCst);
            Ok((
                201,
                json!({
                    "manifest_features": manifest.features.len(),
                    "applied": rep
                }),
            ))
        }
        ("GET", "/api/ego") => {
            let id = params
                .get("id")
                .ok_or_else(|| anyhow!("missing query parameter `id`"))?;
            let depth = params
                .get("depth")
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(1);
            let ego = ego_graph(&store, id, depth)?;
            let pack = context_pack(&store, &ego.center.id, ContextIntent::Edit, 1500).ok();
            let product_ctx = match &pack {
                Some(p) => p.product_context.clone(),
                None => collect_product_context_for_node(&store, &ego.center.id)?,
            };
            let agent_knowledge = knowledge_for_node(&active_root, &ego.center.id).ok();
            Ok((
                200,
                json!({
                    "center": ego.center,
                    "nodes": ego.nodes,
                    "edges": ego.edges,
                    "annotations": ego.annotations,
                    "context_pack": pack,
                    "product_context": product_ctx,
                    "agent_knowledge": agent_knowledge
                }),
            ))
        }
        ("GET", "/api/knowledge") => {
            let manifest = load_knowledge_manifest(&active_root)?;
            Ok((200, serde_json::to_value(manifest)?))
        }
        ("POST", "/api/knowledge/review") => {
            let payload: Value = serde_json::from_slice(body)?;
            let item_type = payload
                .get("item_type")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing `item_type` (concept or link)"))?;
            let item_id = payload
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing `id`"))?;
            let action = payload
                .get("action")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing `action` (approve or dismiss)"))?;
            let report = review_knowledge_item(
                &active_root,
                &mut store,
                item_type,
                item_id,
                action,
            )?;
            if let Ok(mut guard) = graph_cache.lock() {
                guard.clear();
            }
            revision.fetch_add(1, Ordering::SeqCst);
            Ok((200, serde_json::to_value(report)?))
        }
        ("GET", "/api/locate") => {
            let q = params.get("q").map(|s| s.as_str()).unwrap_or("");
            let kind = params.get("kind").map(|s| NodeKind::parse(s));
            let limit = params
                .get("limit")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(15);
            let hits = store.locate(q, kind.as_ref(), limit)?;
            Ok((200, serde_json::to_value(hits)?))
        }
        ("GET", "/api/impact") => {
            let target = params
                .get("target")
                .ok_or_else(|| anyhow!("missing query parameter `target`"))?;
            let depth = params
                .get("depth")
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(3);
            let res = impact_analysis(&store, std::slice::from_ref(target), depth)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/trace") => {
            let entry = params
                .get("entry")
                .ok_or_else(|| anyhow!("missing query parameter `entry`"))?;
            let depth = params
                .get("depth")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(6);
            let res = trace_flow(&store, entry, depth)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/health") => {
            let res = architecture_health(&store)?;
            Ok((200, serde_json::to_value(res)?))
        }
        ("GET", "/api/file") => {
            let rel = params
                .get("path")
                .ok_or_else(|| anyhow!("missing query parameter `path`"))?;
            let start = params
                .get("start")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(1)
                .max(1);
            let end = params
                .get("end")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(start + 120);
            let snippet = read_safe_source_slice(&active_root, rel, start, end)?;
            Ok((200, snippet))
        }
        ("GET", "/api/annotations") => {
            let target_id = params.get("target_id").map(|s| s.as_str());
            let list = store.list_annotations(target_id)?;
            Ok((200, serde_json::to_value(list)?))
        }
        ("POST", "/api/annotations") => {
            let payload: Value = serde_json::from_slice(body)?;
            let target_id = payload
                .get("target_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing `target_id`"))?;
            let text = payload
                .get("body")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing `body`"))?;
            let kind = payload
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("note");
            let author = payload
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("human");

            let resolved_target = resolve_annotation_target(&store, target_id);
            let now = unix_now();
            let ann = Annotation {
                id: format!("ann-{}-{now}", resolved_target.replace([':', '/'], "_")),
                target_id: resolved_target,
                author: author.to_string(),
                kind: kind.to_string(),
                body: text.to_string(),
                updated_at: now,
            };
            store.upsert_annotation(&ann)?;
            let yaml_path = active_root.join(".codegraph/annotations.yaml");
            let total = store.export_annotations_yaml(&yaml_path)?;
            if let Ok(mut guard) = graph_cache.lock() {
                guard.clear();
            }
            revision.fetch_add(1, Ordering::SeqCst);
            Ok((201, json!({ "saved": ann, "total": total })))
        }
        ("POST", "/api/reindex") => {
            let rep = sync_dirty_files(&active_root, &mut store)?;
            let enriched = run_adaptive_enrichment(&active_root, &mut store, None)?;
            if let Ok(mut guard) = graph_cache.lock() {
                guard.clear();
            }
            let rev = revision.fetch_add(1, Ordering::SeqCst) + 1;
            Ok((
                200,
                json!({
                    "revision": rev,
                    "index": rep,
                    "enrichment": enriched
                }),
            ))
        }
        _ => Ok((404, json!({ "error": format!("unknown route: {method} {path}") }))),
    }
}

/// Safely reads a line range from a source file, strictly confined inside `repo_root`.
fn read_safe_source_slice(
    repo_root: &Path,
    rel_path: &str,
    start_line: usize,
    end_line: usize,
) -> Result<Value> {
    if rel_path.contains("..") || rel_path.starts_with('/') {
        anyhow::bail!("invalid relative path: `{rel_path}`");
    }
    let canon_root = repo_root.canonicalize()?;
    let target = repo_root.join(rel_path).canonicalize()?;
    if !target.starts_with(&canon_root) {
        anyhow::bail!("path escapes repository root");
    }
    let content = std::fs::read_to_string(&target)?;
    let all_lines: Vec<&str> = content.lines().collect();
    let total = all_lines.len();
    let s = start_line.clamp(1, total.max(1));
    let e = end_line.clamp(s, total.max(1));
    let lines: Vec<Value> = all_lines
        .iter()
        .enumerate()
        .skip(s - 1)
        .take(e - s + 1)
        .map(|(i, txt)| json!({ "num": i + 1, "text": txt }))
        .collect();

    Ok(json!({
        "path": rel_path,
        "total_lines": total,
        "start_line": s,
        "end_line": e,
        "lines": lines
    }))
}

fn mime_for_ext(ext: &str) -> &'static str {
    match ext {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        "png" => "image/png",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn serve_static(stream: &mut TcpStream, req_path: &str, ui_dist: Option<&Path>) -> Result<()> {
    let clean = req_path.trim_start_matches('/');
    let rel = if clean.is_empty() { "index.html" } else { clean };
    if rel.contains("..") {
        return write_json(stream, 403, &json!({ "error": "forbidden" }));
    }
    let is_hashed_asset = rel.starts_with("assets/");
    let cache = if is_hashed_asset {
        Some("public, max-age=31536000, immutable")
    } else {
        None
    };

    if let Some(dist) = ui_dist {
        let candidate = dist.join(rel);
        let file_path = if candidate.is_file() {
            candidate
        } else if is_hashed_asset {
            return write_json(stream, 404, &json!({ "error": "asset not found" }));
        } else {
            dist.join("index.html")
        };
        if !file_path.is_file() {
            return write_json(stream, 404, &json!({ "error": "UI index.html not found" }));
        }
        let bytes = std::fs::read(&file_path)?;
        let ext = file_path.extension().and_then(|e| e.to_str()).unwrap_or("");
        return write_raw_with_cache(stream, 200, mime_for_ext(ext), cache, &bytes);
    }

    if has_embedded_ui() {
        let (target_rel, bytes) = if let Some(b) = embedded_ui_asset(rel) {
            (rel, b)
        } else if is_hashed_asset {
            return write_json(stream, 404, &json!({ "error": "asset not found" }));
        } else if let Some(b) = embedded_ui_asset("index.html") {
            ("index.html", b)
        } else {
            return write_json(stream, 404, &json!({ "error": "UI index.html not found" }));
        };
        let ext = Path::new(target_rel)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        return write_raw_with_cache(stream, 200, mime_for_ext(ext), cache, bytes);
    }

    write_json(
        stream,
        200,
        &json!({
            "service": "codegraph-explorer-api",
            "message": "UI bundle not provided; run Vite dev server or pass --ui-dist packages/explorer-ui/dist"
        }),
    )
}

fn write_json(stream: &mut TcpStream, status: u16, val: &Value) -> Result<()> {
    let bytes = serde_json::to_vec(val)?;
    write_raw(stream, status, "application/json; charset=utf-8", &bytes)
}

fn write_raw(stream: &mut TcpStream, status: u16, content_type: &str, body: &[u8]) -> Result<()> {
    write_raw_with_cache(stream, status, content_type, None, body)
}

fn write_raw_with_cache(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    cache_control: Option<&str>,
    body: &[u8],
) -> Result<()> {
    let reason = match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Error",
    };
    let cache_line = cache_control
        .map(|cc| format!("Cache-Control: {cc}\r\n"))
        .unwrap_or_default();
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\n{cache_line}Content-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let mut payload = Vec::with_capacity(header.len() + body.len());
    payload.extend_from_slice(header.as_bytes());
    payload.extend_from_slice(body);
    stream.write_all(&payload)?;
    stream.flush()?;
    Ok(())
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(percent_decode(k), percent_decode(v));
        }
    }
    map
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

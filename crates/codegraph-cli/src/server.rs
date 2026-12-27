use crate::embedded_ui::{embedded_ui_asset, has_embedded_ui};
use crate::http::{listen, warn_if_public, AccessRules, Reply};
use crate::pipeline::run_adaptive_enrichment;
use crate::pr_walkthrough::{git_ref_diff_health, list_git_refs};
use crate::workspace::{
    build_repo_identity, compute_repo_id, default_codegraph_home, list_registered_repos,
    RepoRegistryEntry, RepoRoot, StorageMode,
};
use anyhow::{anyhow, bail, Context, Result};
use codegraph_graph::{
    append_product_link, apply_product_manifest, arch_map, architecture_health,
    collect_product_context_for_node, compute_design_drift, context_pack, data_erd_map, ego_graph,
    feature_coverage, full_graph, graph_diff_with_health, impact_analysis, knowledge_for_node,
    load_knowledge_manifest, module_detail, probe_capabilities, product_map, render_offline_html,
    resolve_annotation_target, review_knowledge_item, sequence_trace, ticket_context, trace_flow,
    trace_ux, ContextIntent,
};
use codegraph_parser::{is_path_inside, read_source, sync_dirty_files};
use codegraph_store::{unix_now, Annotation, GraphStore, NodeKind};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// `/api/graph` answers by repo_id, revision and last change of the database
type GraphCache = Arc<Mutex<HashMap<(String, u64, Option<String>), Vec<u8>>>>;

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
pub fn run_http_server(
    config: ServerConfig,
    host: &str,
    port: u16,
    rules: AccessRules,
) -> Result<()> {
    let listener = listen(host, port)?;
    let addr = listener.local_addr()?;
    warn_if_public(addr);
    eprintln!(
        "codegraph Explorer server listening on http://{addr} (repo: {})",
        config.repo_root.display()
    );
    let shutdown = Arc::new(AtomicBool::new(false));
    let revision = Arc::new(AtomicU64::new(1));
    serve_loop(listener, Arc::new(config), rules, shutdown, revision)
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
        let _ = serve_loop(listener, cfg, AccessRules::default(), sd, rev);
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
    rules: AccessRules,
    shutdown: Arc<AtomicBool>,
    revision: Arc<AtomicU64>,
) -> Result<()> {
    let rules = Arc::new(rules);
    let graph_cache: GraphCache = Arc::new(Mutex::new(HashMap::new()));
    {
        let cfg_w = Arc::clone(&cfg);
        let sd_w = Arc::clone(&shutdown);
        let rev_w = Arc::clone(&revision);
        let cache_w = Arc::clone(&graph_cache);
        thread::spawn(move || {
            let interval = Duration::from_millis(cfg_w.watch_interval_ms.max(250));
            let mut seen = None;
            while !sd_w.load(Ordering::SeqCst) {
                thread::sleep(interval);
                if sd_w.load(Ordering::SeqCst) {
                    break;
                }
                // Also notices what the CLI and agents indexed in the meantime
                let Ok(change) = refresh(&cfg_w) else {
                    continue;
                };
                if seen.replace(change.clone()).is_some_and(|before| before != change) {
                    if let Ok(mut guard) = cache_w.lock() {
                        guard.clear();
                    }
                    rev_w.fetch_add(1, Ordering::SeqCst);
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
        let rules_c = Arc::clone(&rules);
        thread::spawn(move || {
            let _ = handle_connection(stream, &rules_c, &cfg_c, &sd_c, &rev_c, &cache_c);
        });
    }
    Ok(())
}

/// Indexes what changed on disk. Returns the last change of the database, whoever made it.
fn refresh(cfg: &ServerConfig) -> Result<Option<String>> {
    if !cfg.repo_root.is_dir() {
        bail!("{} no longer exists", cfg.repo_root.display());
    }
    let mut store = GraphStore::open(&cfg.db_path)?;
    if sync_dirty_files(&cfg.repo_root, &mut store)?.needs_enrichment {
        if let Err(e) = run_adaptive_enrichment(&cfg.repo_root, &mut store, None) {
            eprintln!("[codegraph-server] warning: background enrichment failed: {e}");
        }
    }
    store.last_change()
}

struct ActiveRepo {
    id: String,
    root: PathBuf,
    db_path: PathBuf,
}

impl ActiveRepo {
    /// The indexed project that `?repo=<repo_id>` names, or the one that the server was started for.
    fn from_query(params: &HashMap<String, String>, cfg: &ServerConfig) -> Result<Self> {
        let served = cfg
            .repo_root
            .canonicalize()
            .with_context(|| format!("{} no longer exists", cfg.repo_root.display()))?;
        let served_id = compute_repo_id(&served);
        let wanted = params.get("repo").map_or("", |id| id.trim());
        if wanted.is_empty() || wanted == served_id {
            return Ok(Self { id: served_id, root: served, db_path: cfg.db_path.clone() });
        }
        let home = default_codegraph_home();
        let entry = list_registered_repos(&home)
            .into_iter()
            .find(|r| r.repo_id == wanted)
            .ok_or_else(|| anyhow!("`{wanted}` is not an indexed project"))?;
        Self::from_registry(&entry, &home)
    }

    fn from_registry(entry: &RepoRegistryEntry, codegraph_home: &Path) -> Result<Self> {
        let root = RepoRoot::locate(Path::new(&entry.repo_root))?;
        let mode = StorageMode::from_env_or_flag(entry.storage_mode == StorageMode::Central.as_str());
        let identity = build_repo_identity(&root, None, mode, codegraph_home);
        // Older versions registered subfolders of a repo as projects of their own
        let is_same = root.as_path() == Path::new(&entry.repo_root);
        let db_path = if is_same { PathBuf::from(&entry.db_path) } else { identity.db_path };
        if !db_path.is_file() {
            bail!("{} is not indexed any more", identity.repo_root.display());
        }
        Ok(Self { id: identity.repo_id, root: identity.repo_root, db_path })
    }
}

fn handle_connection(
    stream: TcpStream,
    rules: &AccessRules,
    cfg: &ServerConfig,
    shutdown: &Arc<AtomicBool>,
    revision: &Arc<AtomicU64>,
    graph_cache: &GraphCache,
) -> Result<()> {
    let Some((req, mut reply)) = Reply::accept(stream, rules)? else {
        return Ok(());
    };
    let (method, path) = (req.method.as_str(), req.path.as_str());
    let params = parse_query(&req.query);

    if method == "GET" && path == "/api/events" {
        return handle_sse(reply, shutdown, revision);
    }

    if !path.starts_with("/api/") {
        return serve_static(&mut reply, path, cfg.ui_dist_dir.as_deref());
    }
    let repo = match ActiveRepo::from_query(&params, cfg) {
        Ok(repo) => repo,
        Err(e) => return reply.send_json(404, &json!({ "error": e.to_string() })),
    };

    if method == "GET" && path == "/api/graph" {
        match graph_bytes(&repo, revision.load(Ordering::SeqCst), graph_cache) {
            Ok(bytes) => reply.send(200, "application/json; charset=utf-8", &[], &bytes),
            Err(e) => reply.send_json(400, &json!({ "error": e.to_string() })),
        }
    } else if method == "GET" && path == "/api/export/html" {
        let title = repo.root.file_name().and_then(|s| s.to_str()).unwrap_or("codegraph");
        match GraphStore::open(&repo.db_path).and_then(|s| render_offline_html(&s, title)) {
            Ok(html) => {
                // Folder names can hold quotes and line breaks
                let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
                let name = title.replace(|c| !is_plain(c), "_");
                let disposition = format!("attachment; filename=\"{name}-codegraph.html\"");
                reply.send(
                    200,
                    "text/html; charset=utf-8",
                    &[("Content-Disposition", &disposition)],
                    html.as_bytes(),
                )
            }
            Err(e) => reply.send_json(400, &json!({ "error": e.to_string() })),
        }
    } else {
        match dispatch_api(method, path, &params, &req.body, repo, revision, graph_cache) {
            Ok((status, val)) => reply.send_json(status, &val),
            Err(e) => reply.send_json(400, &json!({ "error": e.to_string() })),
        }
    }
}

/// Serialized once per change, because the whole graph can be megabytes.
fn graph_bytes(repo: &ActiveRepo, revision: u64, cache: &GraphCache) -> Result<Vec<u8>> {
    let store = GraphStore::open(&repo.db_path)?;
    let key = (repo.id.clone(), revision, store.last_change()?);
    if let Some(bytes) = cache.lock().ok().and_then(|guard| guard.get(&key).cloned()) {
        return Ok(bytes);
    }
    let bytes = serde_json::to_vec(&full_graph(&store)?)?;
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 8 {
            guard.clear();
        }
        guard.insert(key, bytes.clone());
    }
    Ok(bytes)
}

fn handle_sse(
    mut reply: Reply,
    shutdown: &Arc<AtomicBool>,
    revision: &Arc<AtomicU64>,
) -> Result<()> {
    reply.start_events()?;
    let mut last_rev = revision.load(Ordering::SeqCst);
    reply.push(&format!("event: connected\ndata: {{\"revision\":{last_rev}}}\n\n"))?;

    let mut ticks = 0u32;
    while !shutdown.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(150));
        let cur = revision.load(Ordering::SeqCst);
        if cur != last_rev {
            last_rev = cur;
            reply.push(&format!("event: reindex\ndata: {{\"revision\":{cur}}}\n\n"))?;
            continue;
        }
        ticks += 1;
        if ticks.is_multiple_of(100) {
            reply.push(": keepalive\n\n")?;
        }
    }
    Ok(())
}

fn dispatch_api(
    method: &str,
    path: &str,
    params: &HashMap<String, String>,
    body: &[u8],
    repo: ActiveRepo,
    revision: &Arc<AtomicU64>,
    graph_cache: &GraphCache,
) -> Result<(u16, Value)> {
    let ActiveRepo { id: active_repo_id, root: active_root, db_path } = repo;
    let mut store = GraphStore::open(&db_path)?;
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
            let mut repos = list_registered_repos(&home);
            repos.retain(|entry| ActiveRepo::from_registry(entry, &home).is_ok());
            Ok((
                200,
                json!({
                    "active_repo_id": active_repo_id,
                    "active_repo_root": active_root.to_string_lossy(),
                    "repos": repos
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
                .unwrap_or(start.saturating_add(120));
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
    if !is_path_inside(rel_path) {
        anyhow::bail!("invalid relative path: `{rel_path}`");
    }
    let canon_root = repo_root.canonicalize()?;
    let target = repo_root.join(rel_path).canonicalize()?;
    if !target.starts_with(&canon_root) {
        anyhow::bail!("path escapes repository root");
    }
    let content = read_source(&target).ok_or_else(|| anyhow!("`{rel_path}` is not a text file"))?;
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

fn serve_static(reply: &mut Reply, req_path: &str, ui_dist: Option<&Path>) -> Result<()> {
    let clean = req_path.trim_start_matches('/');
    let rel = if clean.is_empty() { "index.html" } else { clean };
    if rel.contains("..") || !is_path_inside(rel) {
        return reply.send_json(403, &json!({ "error": "forbidden" }));
    }
    let is_hashed_asset = rel.starts_with("assets/");
    let cache: &[(&str, &str)] = if is_hashed_asset {
        &[("Cache-Control", "public, max-age=31536000, immutable")]
    } else {
        &[]
    };

    if let Some(dist) = ui_dist {
        let candidate = dist.join(rel);
        let file_path = if candidate.is_file() {
            candidate
        } else if is_hashed_asset {
            return reply.send_json(404, &json!({ "error": "asset not found" }));
        } else {
            dist.join("index.html")
        };
        if !file_path.is_file() {
            return reply.send_json(404, &json!({ "error": "UI index.html not found" }));
        }
        let bytes = std::fs::read(&file_path)?;
        let ext = file_path.extension().and_then(|e| e.to_str()).unwrap_or("");
        return reply.send(200, mime_for_ext(ext), cache, &bytes);
    }

    if has_embedded_ui() {
        let (target_rel, bytes) = if let Some(b) = embedded_ui_asset(rel) {
            (rel, b)
        } else if is_hashed_asset {
            return reply.send_json(404, &json!({ "error": "asset not found" }));
        } else if let Some(b) = embedded_ui_asset("index.html") {
            ("index.html", b)
        } else {
            return reply.send_json(404, &json!({ "error": "UI index.html not found" }));
        };
        let ext = Path::new(target_rel)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        return reply.send(200, mime_for_ext(ext), cache, bytes);
    }

    reply.send_json(200,
        &json!({
            "service": "codegraph-explorer-api",
            "message": "UI bundle not provided; run Vite dev server or pass --ui-dist packages/explorer-ui/dist"
        }),
    )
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

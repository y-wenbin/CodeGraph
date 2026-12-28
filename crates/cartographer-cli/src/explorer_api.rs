//! The `/api/` routes of the Explorer.

use crate::arguments::{number_param, required_field, required_param, text_field, text_param};
use crate::http::{Reply, Request, JSON, MATCHES_TOTAL};
use crate::mcp::lock;
use crate::pipeline::run_adaptive_enrichment;
use crate::pr_walkthrough::{generate_pr_walkthrough, list_git_refs};
use crate::server::ServerConfig;
use crate::tool_schemas::{FLOW_DEPTH, IMPACT_DEPTH, UX_DEPTH};
use crate::tools::nothing_found;
use crate::workspace::{
    build_repo_identity, compute_repo_id, default_cartographer_home, list_registered_repos, repo_name, RepoRegistryEntry,
    RepoRoot, StorageMode,
};
use anyhow::{anyhow, bail, Context, Result};
use cartographer_graph::{
    append_product_link, apply_product_manifest, arch_map, architecture_health, collect_product_context_for_node,
    compute_design_drift, context_pack, data_erd_map, ego_graph, feature_coverage, full_graph, graph_diff_with_health,
    impact_analysis, knowledge_for_node, load_knowledge_manifest, locate, module_detail, pin_annotation,
    probe_capabilities, product_map, project_file_problems, render_offline_html, review_knowledge_item, sequence_trace,
    ticket_context, trace_flow, trace_ux, ByFile, ContextIntent, MAX_EGO_DEPTH,
};
use cartographer_parser::{is_path_inside, read_source, sync_dirty_files};
use cartographer_store::GraphStore;
use serde::Serialize;
use serde_json::{json, to_value, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

type Params = HashMap<String, String>;
/// repo_id, revision and last change of the database
type GraphVersion = (String, u64, Option<String>);

/// How many results the search field of the Explorer asks for when it names no limit
const SEARCH_LIMIT: usize = 15;
const EGO_CONTEXT_TOKENS: usize = 1_500;
const MAX_CACHED_GRAPHS: usize = 8;

/// What open pages follow: a number that grows with every change, and the whole graph as they load it.
pub(crate) struct LiveGraph {
    revision: AtomicU64,
    answers: Mutex<HashMap<GraphVersion, Arc<Vec<u8>>>>,
}

impl Default for LiveGraph {
    fn default() -> Self {
        Self { revision: AtomicU64::new(1), answers: Mutex::default() }
    }
}

impl LiveGraph {
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    /// Returns the new revision.
    pub fn changed(&self) -> u64 {
        lock(&self.answers).clear();
        self.revision.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Serialized once per change, because the whole graph can be megabytes.
    fn json(&self, repo_id: &str, store: &GraphStore) -> Result<Arc<Vec<u8>>> {
        let key = (repo_id.to_string(), self.revision(), store.last_change()?);
        if let Some(json) = lock(&self.answers).get(&key) {
            return Ok(Arc::clone(json));
        }
        let json = Arc::new(serde_json::to_vec(&full_graph(store)?)?);
        let mut answers = lock(&self.answers);
        if answers.len() >= MAX_CACHED_GRAPHS {
            answers.clear();
        }
        answers.insert(key, Arc::clone(&json));
        Ok(json)
    }
}

struct ActiveRepo {
    id: String,
    root: PathBuf,
    db_path: PathBuf,
}

impl ActiveRepo {
    /// The indexed project that `?repo=<repo_id>` names, or the one that the server was started for.
    fn from_query(params: &Params, config: &ServerConfig) -> Result<Self> {
        let served = config
            .repo_root
            .canonicalize()
            .with_context(|| format!("{} no longer exists", config.repo_root.display()))?;
        let served_id = compute_repo_id(&served);
        let wanted = text_param(params, "repo").unwrap_or(&served_id);
        if wanted == served_id {
            return Ok(Self { id: served_id, root: served, db_path: config.db_path.clone() });
        }
        let home = default_cartographer_home();
        let entry = list_registered_repos(&home)
            .into_iter()
            .find(|r| r.repo_id == wanted)
            .ok_or_else(|| anyhow!("`{wanted}` is not an indexed project"))?;
        Self::from_registry(&entry, &home)
    }

    fn from_registry(entry: &RepoRegistryEntry, cartographer_home: &Path) -> Result<Self> {
        let root = RepoRoot::locate(Path::new(&entry.repo_root))?;
        let mode = StorageMode::from_env_or_flag(entry.storage_mode == StorageMode::Central.as_str());
        let identity = build_repo_identity(&root, None, mode, cartographer_home);
        // Older versions registered subfolders of a repo as projects of their own
        let is_same = root.as_path() == Path::new(&entry.repo_root);
        let db_path = if is_same { PathBuf::from(&entry.db_path) } else { identity.db_path };
        if !db_path.is_file() {
            bail!("{} is not indexed any more", identity.repo_root.display());
        }
        Ok(Self { id: identity.repo_id, root: identity.repo_root, db_path })
    }
}

pub(crate) fn answer_api(req: &Request, reply: &mut Reply, config: &ServerConfig, graph: &LiveGraph) -> Result<()> {
    let params = req.params();
    let repo = match ActiveRepo::from_query(&params, config) {
        Ok(repo) => repo,
        Err(e) => return reply.send_json(404, &json!({ "error": e.to_string() })),
    };
    let sent = GraphStore::open(&repo.db_path).and_then(|mut store| {
        Ok(match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/api/graph") => Answer::Bytes(JSON, vec![], graph.json(&repo.id, &store)?),
            ("GET", "/api/export/html") => offline_page(&repo.root, &store)?,
            ("GET", "/api/locate") => search(&store, &params)?,
            ("GET", path) => read(path, &params, &repo, &store, graph)?,
            ("POST", path) => write(path, &req.body, &repo.root, &mut store, graph)?,
            (method, path) => unknown_route(method, path),
        })
    });
    match sent.unwrap_or_else(refusal) {
        Answer::Json(status, answer) => reply.send_json(status, &answer),
        Answer::Bytes(content_type, headers, body) => {
            let headers: Vec<(&str, &str)> = headers.iter().map(|(name, value)| (*name, value.as_str())).collect();
            reply.send(200, content_type, &headers, &body)
        }
    }
}

enum Answer {
    Json(u16, Value),
    /// Content type, headers and body
    Bytes(&'static str, Vec<(&'static str, String)>, Arc<Vec<u8>>),
}

fn unknown_route(method: &str, path: &str) -> Answer {
    Answer::Json(404, json!({ "error": format!("unknown route: {method} {path}") }))
}

/// What to say instead of an answer: for something that is not in the graph, the same as the tools do.
fn refusal(error: anyhow::Error) -> Answer {
    let message = error.to_string();
    match nothing_found(error) {
        Ok(mut answer) => {
            answer["error"] = message.into();
            Answer::Json(if answer["status"] == "not_found" { 404 } else { 400 }, answer)
        }
        Err(_) => Answer::Json(400, json!({ "error": message })),
    }
}

fn offline_page(repo_root: &Path, store: &GraphStore) -> Result<Answer> {
    let title = repo_name(repo_root);
    // Folder names can hold quotes and line breaks
    let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
    let name = title.replace(|c| !is_plain(c), "_");
    let disposition = format!("attachment; filename=\"{name}-cartographer.html\"");
    let html = render_offline_html(store, title)?;
    Ok(Answer::Bytes("text/html; charset=utf-8", vec![("Content-Disposition", disposition)], Arc::new(html.into_bytes())))
}

fn search(store: &GraphStore, params: &Params) -> Result<Answer> {
    let limit = size_param(params, "limit")?.unwrap_or(SEARCH_LIMIT);
    let found = locate(store, text_param(params, "q").unwrap_or_default(), text_param(params, "kind"), limit)?;
    if let Some(reason) = found.unknown_kind {
        bail!(reason.message);
    }
    Ok(Answer::Bytes(JSON, vec![(MATCHES_TOTAL, found.total.to_string())], Arc::new(serde_json::to_vec(&ByFile(&found.hits))?)))
}

fn size_param(params: &Params, name: &str) -> Result<Option<usize>> {
    Ok(number_param(params, name, 0..=i64::MAX)?.map(|number| number as usize))
}

fn read(path: &str, params: &Params, repo: &ActiveRepo, store: &GraphStore, graph: &LiveGraph) -> Result<Answer> {
    let root = repo.root.as_path();
    let required = |name: &str| required_param(params, name);
    let depth = |default: usize| Ok::<_, anyhow::Error>(size_param(params, "depth")?.unwrap_or(default));
    let answer = match path {
        "/api/stats" => json!({
            "stats": store.stats()?,
            "git_head": store.get_meta("git_head")?.unwrap_or_default(),
            "project_file_problems": project_file_problems(root),
            "revision": graph.revision(),
            "repo": repo_name(root),
            "repo_id": repo.id,
            "repo_root": root.to_string_lossy()
        }),
        "/api/repos" => {
            let home = default_cartographer_home();
            let mut repos = list_registered_repos(&home);
            repos.retain(|entry| ActiveRepo::from_registry(entry, &home).is_ok());
            json!({ "active_repo_id": repo.id, "active_repo_root": root.to_string_lossy(), "repos": repos })
        }
        "/api/arch" => {
            let level = text_param(params, "level").unwrap_or("domains");
            to_value(arch_map(store, level, text_param(params, "scope"))?)?
        }
        "/api/snapshots" => {
            let snapshots = store.list_snapshots()?.into_iter();
            let snapshots: Vec<Value> = snapshots
                .map(|(name, git_head, created_at)| json!({ "name": name, "git_head": git_head, "created_at": created_at }))
                .collect();
            json!({ "snapshots": snapshots })
        }
        "/api/diff" => to_value(graph_diff_with_health(store, required("base")?)?)?,
        "/api/git-refs" => json!({ "refs": list_git_refs(root) }),
        "/api/git-diff" => match generate_pr_walkthrough(root, store, required("base")?) {
            Ok(walkthrough) => json!({
                "diff": walkthrough.structural_diff,
                "circular_dependencies": walkthrough.current_cycles,
                "walkthrough": walkthrough
            }),
            Err(e) => return Ok(Answer::Json(404, json!({ "error": e.to_string() }))),
        },
        "/api/sequence" => {
            let query = params.get("q").or_else(|| params.get("entry"));
            to_value(sequence_trace(store, query.map_or_else(|| required("q"), Ok)?, depth(UX_DEPTH)?)?)?
        }
        "/api/trace-ux" => to_value(trace_ux(store, required("q")?, depth(UX_DEPTH)?)?)?,
        "/api/trace" => to_value(trace_flow(store, required("entry")?, depth(FLOW_DEPTH)?)?)?,
        "/api/impact" => {
            let target = required("target")?;
            let depth = number_param(params, "depth", 0..=i64::MAX)?.unwrap_or(IMPACT_DEPTH);
            // The Explorer draws and counts everything, so only an explicit limit applies
            let limit = size_param(params, "limit")?;
            to_value(impact_analysis(store, std::slice::from_ref(target), depth, limit)?)?
        }
        "/api/ticket" => {
            let query = params.get("q").or_else(|| params.get("id"));
            to_value(ticket_context(store, query.map_or_else(|| required("q"), Ok)?)?)?
        }
        "/api/data-erd" => to_value(data_erd_map(store)?)?,
        "/api/module" => to_value(module_detail(store, required("id")?)?)?,
        "/api/capabilities" => to_value(probe_capabilities(root, store)?)?,
        "/api/product" => to_value(product_map(store, text_param(params, "scope"))?)?,
        "/api/design-drift" => to_value(compute_design_drift(store)?)?,
        "/api/feature-coverage" => to_value(feature_coverage(store)?)?,
        "/api/health" => to_value(architecture_health(store)?)?,
        "/api/knowledge" => knowledge_json(&load_knowledge_manifest(root)?)?,
        "/api/annotations" => to_value(store.list_annotations(params.get("target_id").map(String::as_str))?)?,
        "/api/ego" => {
            let id = required("id")?;
            let ego = ego_graph(store, id, number_param(params, "depth", 1..=MAX_EGO_DEPTH)?.unwrap_or(1))?;
            let pack = context_pack(store, &ego.center.id, ContextIntent::Edit, EGO_CONTEXT_TOKENS).ok();
            let product_context = match &pack {
                Some(pack) => pack.product_context.clone(),
                None => collect_product_context_for_node(store, &ego.center.id)?,
            };
            let knowledge = knowledge_for_node(root, &ego.center.id).and_then(|view| knowledge_json(&view));
            json!({
                "center": ego.center,
                "nodes": ego.nodes,
                "edges": ego.edges,
                "annotations": ego.annotations,
                "context_pack": pack,
                "product_context": product_context,
                "agent_knowledge": knowledge.ok()
            })
        }
        "/api/file" => {
            let path = required("path")?;
            // The answer says which lines it has, after both were moved into the file
            let start = size_param(params, "start")?.unwrap_or(1);
            let end = size_param(params, "end")?.unwrap_or(start.saturating_add(120));
            source_lines(root, path, start, end)?
        }
        _ => return Ok(unknown_route("GET", path)),
    };
    Ok(Answer::Json(200, answer))
}

fn write(path: &str, body: &[u8], root: &Path, store: &mut GraphStore, graph: &LiveGraph) -> Result<Answer> {
    if path == "/api/reindex" {
        let index = sync_dirty_files(root, store)?;
        let enrichment = run_adaptive_enrichment(root, store, None)?;
        return Ok(Answer::Json(200, json!({ "revision": graph.changed(), "index": index, "enrichment": enrichment })));
    }
    let sent = || serde_json::from_slice::<Value>(body);
    let answer = match path {
        "/api/annotations" => {
            let body = sent()?;
            let (target, text) = (required_field(&body, "target_id")?, required_field(&body, "body")?);
            let kind = text_field(&body, "kind")?.unwrap_or("note");
            let author = text_field(&body, "author")?.unwrap_or("human");
            let note = pin_annotation(root, store, target, text, kind, author)?;
            Answer::Json(201, json!({ "saved": note.saved, "total": note.total_annotations }))
        }
        "/api/product/link" => {
            let body = sent()?;
            let feature_id = required_field(&body, "feature_id")?;
            let manifest = append_product_link(
                root,
                feature_id,
                text_field(&body, "feature_name")?.unwrap_or(feature_id),
                text_field(&body, "symbol")?,
                text_field(&body, "ticket_id")?,
                text_field(&body, "design_url")?,
            )?;
            let applied = apply_product_manifest(root, store)?;
            if let Err(e) = probe_capabilities(root, store) {
                eprintln!("[cartographer-server] warning: capability probe failed after product link: {e}");
            }
            Answer::Json(201, json!({ "manifest_features": manifest.features.len(), "applied": applied }))
        }
        "/api/knowledge/review" => {
            let body = sent()?;
            let kind = text_field(&body, "item_type")?.context("missing `item_type` (concept or link)")?;
            let id = required_field(&body, "id")?;
            let action = text_field(&body, "action")?.context("missing `action` (approve or dismiss)")?;
            Answer::Json(200, to_value(review_knowledge_item(root, store, kind, id, action)?)?)
        }
        _ => return Ok(unknown_route("POST", path)),
    };
    graph.changed();
    Ok(answer)
}

/// Concepts and links as JSON, with `why` also under `rationale`, its name in earlier versions.
fn knowledge_json(knowledge: &impl Serialize) -> Result<Value> {
    let mut json = to_value(knowledge)?;
    for key in ["concepts", "links"] {
        for item in json[key].as_array_mut().into_iter().flatten() {
            item["rationale"] = item.get("why").cloned().unwrap_or_else(|| "".into());
        }
    }
    Ok(json)
}

/// The lines `start` to `end` of a source file, which has to be inside `repo_root`.
fn source_lines(repo_root: &Path, path: &str, start: usize, end: usize) -> Result<Value> {
    if !is_path_inside(path) {
        bail!("invalid relative path: `{path}`");
    }
    let file = repo_root.join(path).canonicalize()?;
    if !file.starts_with(repo_root.canonicalize()?) {
        bail!("path escapes repository root");
    }
    let text = read_source(&file).ok_or_else(|| anyhow!("`{path}` is not a text file"))?;
    let total = text.lines().count();
    let start = start.clamp(1, total.max(1));
    let end = end.clamp(start, total.max(1));
    let lines: Vec<Value> =
        (start..).zip(text.lines().skip(start - 1).take(end - start + 1)).map(|(num, text)| json!({ "num": num, "text": text })).collect();
    Ok(json!({ "path": path, "total_lines": total, "start_line": start, "end_line": end, "lines": lines }))
}

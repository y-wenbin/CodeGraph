use crate::pipeline::run_adaptive_enrichment;
use crate::workspace::{
    build_repo_identity, compute_repo_id, default_codegraph_home, ensure_repo_bootstrapped,
    list_registered_repos, parse_file_uri, resolve_repo_reference, StorageMode,
};
use anyhow::Result;
use codegraph_graph::{
    arch_map, compute_design_drift, context_pack, data_erd_map, feature_coverage,
    full_graph_overview, graph_diff_with_health, impact_analysis, probe_capabilities, product_map,
    resolve_annotation_target, sequence_trace, ticket_context, trace_flow, trace_ux,
    upsert_agent_concept, upsert_agent_link, ContextIntent,
};
use codegraph_parser::sync_dirty_files;
use codegraph_store::{unix_now, Annotation, GraphStore, NodeKind};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub fn mcp_tools_manifest() -> Value {
    let repo_prop = json!({
        "type": "string",
        "description": "Optional repository path, file:// URI, repo_id, or unique project name on this device (defaults to active workspace root)."
    });
    json!([
        {
            "name": "list_repos",
            "description": "Lists all CodeGraph-indexed repositories on this device (distinguished by canonical repo_id) plus the currently active workspace root.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "capabilities",
            "description": "Reports dynamically detected capabilities for this repository (languages, git, UI layer, ticket sources, prototype/design providers & tiers, product manifest, SCIP indexers).",
            "inputSchema": { "type": "object", "properties": { "repo": repo_prop } }
        },
        {
            "name": "arch_map",
            "description": "Returns a compact architectural map of domains or modules, inter-domain dependency counts, dampened utility hubs, and circular dependency alerts.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "level": { "type": "string", "enum": ["domains", "modules"], "default": "domains" },
                    "scope": { "type": "string" },
                    "repo": repo_prop
                }
            }
        },
        {
            "name": "product_map",
            "description": "Returns a top-down Product & Design map (Features -> Prototypes [Figma/Framer/Claude Artifacts] -> UI Surfaces/Buttons -> Tickets -> Code) when product layers are present.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scope": { "type": "string" },
                    "repo": repo_prop
                }
            }
        },
        {
            "name": "locate",
            "description": "Hybrid FTS5 BM25 + exact symbol lookup across code symbols, UI buttons/screens, prototypes, features, routes, tables, and tickets.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "kind": { "type": "string" },
                    "limit": { "type": "integer", "default": 10 },
                    "repo": repo_prop
                },
                "required": ["query"]
            }
        },
        {
            "name": "context_pack",
            "description": "Returns a deterministic, token-budgeted subgraph around a target symbol including contracts, linked tests, prioritized callers/callees, framework boundaries, human annotations, and (when present) product/prototype/ticket context.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": { "type": "string" },
                    "intent": { "type": "string", "enum": ["edit", "debug", "refactor"], "default": "edit" },
                    "token_budget": { "type": "integer", "default": 2000 },
                    "repo": repo_prop
                },
                "required": ["target"]
            }
        },
        {
            "name": "impact_analysis",
            "description": "Computes blast radius: static reverse dependencies, exact tests to re-run, git CO_CHANGES_WITH warnings, and (when present) impacted UI buttons, design prototypes, features, and tickets.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "targets": { "type": "array", "items": { "type": "string" } },
                    "max_depth": { "type": "integer", "default": 3 },
                    "repo": repo_prop
                },
                "required": ["targets"]
            }
        },
        {
            "name": "trace_flow",
            "description": "Traces a focused vertical execution flow from an entry point (function, handler, or route) down to downstream callees and DB/event boundaries.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "entry_point": { "type": "string" },
                    "max_depth": { "type": "integer", "default": 6 },
                    "repo": repo_prop
                },
                "required": ["entry_point"]
            }
        },
        {
            "name": "trace_ux",
            "description": "End-to-end Design/Prototype -> UI Button/Screen -> Frontend Handler -> HTTP Route -> Backend Service -> DB Table/Event vertical trace, including linked E2E tests.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "max_depth": { "type": "integer", "default": 8 },
                    "repo": repo_prop
                },
                "required": ["query"]
            }
        },
        {
            "name": "ticket_context",
            "description": "Resolves any ticket ID (Jira/Linear/Lark Bitable/GitHub/custom) or natural-language query via FTS5, returning ticket metadata, diff-hunk-linked code symbols, features, UI elements, and prototypes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "repo": repo_prop
                },
                "required": ["query"]
            }
        },
        {
            "name": "design_drift",
            "description": "Reports design-to-code drift across Figma, Framer, Claude Artifacts, and local prototypes: stale implementations, unlinked UI surfaces, and unimplemented prototypes.",
            "inputSchema": { "type": "object", "properties": { "repo": repo_prop } }
        },
        {
            "name": "feature_coverage",
            "description": "Reports per-feature code, UI, prototype, unit test, E2E test, ticket, and feature-flag coverage plus unmapped UI controls and orphaned flags.",
            "inputSchema": { "type": "object", "properties": { "repo": repo_prop } }
        },
        {
            "name": "graph_diff",
            "description": "Diffs the current live graph against a saved snapshot and reports added/removed edges and circular dependencies.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "base_snapshot": { "type": "string" },
                    "repo": repo_prop
                },
                "required": ["base_snapshot"]
            }
        },
        {
            "name": "annotate",
            "description": "Pins an architectural note or ADR onto a node or domain and syncs it to .codegraph/annotations.yaml so future context_pack calls include it.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target_id": { "type": "string" },
                    "body": { "type": "string" },
                    "kind": { "type": "string", "default": "note" },
                    "author": { "type": "string", "default": "agent" },
                    "repo": repo_prop
                },
                "required": ["target_id", "body"]
            }
        },
        {
            "name": "upsert_concept",
            "description": "Creates or updates a commit-verified agent semantic concept or requirement in .codegraph/knowledge.yaml under Provenance::AgentInferred. Requires valid source_file, line, and verified_commit anchors; disabled in --read-only mode.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "kind": { "type": "string", "enum": ["concept", "requirement"], "default": "concept" },
                    "name": { "type": "string" },
                    "summary": { "type": "string" },
                    "rationale": { "type": "string" },
                    "source_file": { "type": "string" },
                    "line": { "type": "integer", "minimum": 1 },
                    "verified_commit": { "type": "string" },
                    "author": { "type": "string", "default": "agent" },
                    "repo": repo_prop
                },
                "required": ["name", "summary", "source_file", "line", "verified_commit"]
            }
        },
        {
            "name": "link_nodes",
            "description": "Creates or updates a commit-verified semantic link between two graph nodes in .codegraph/knowledge.yaml under Provenance::AgentInferred. Requires valid source_file, line, and verified_commit anchors; disabled in --read-only mode.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "src_id": { "type": "string" },
                    "dst_id": { "type": "string" },
                    "kind": { "type": "string", "default": "RATIONALE_FOR" },
                    "rationale": { "type": "string" },
                    "source_file": { "type": "string" },
                    "line": { "type": "integer", "minimum": 1 },
                    "verified_commit": { "type": "string" },
                    "author": { "type": "string", "default": "agent" },
                    "repo": repo_prop
                },
                "required": ["src_id", "dst_id", "source_file", "line", "verified_commit"]
            }
        },
        {
            "name": "full_graph_overview",
            "description": "Returns a token-bounded whole-repository topology overview: domains with cohesion & top symbols, inter-domain edge weights, utility hubs, cycle count, and top-degree symbols.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "max_nodes": { "type": "integer", "default": 150 },
                    "scope": { "type": "string" },
                    "repo": repo_prop
                }
            }
        },
        {
            "name": "sequence_trace",
            "description": "Traces ordered cross-layer swimlane interactions (Prototype -> UI -> Frontend -> HTTP Route -> Service -> DB Table -> Event) from an entry point or UI control.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "max_depth": { "type": "integer", "default": 8 },
                    "repo": repo_prop
                },
                "required": ["query"]
            }
        },
        {
            "name": "data_erd_map",
            "description": "Returns all SQL/ORM tables (with exact readers & writers) and pub/sub event channels (with exact publishers & subscribers).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "repo": repo_prop
                }
            }
        }
    ])
}

pub fn mcp_prompts_manifest() -> Value {
    json!([
        {
            "name": "orient_repo",
            "description": "Quickly orient in an unfamiliar repository using capabilities and arch_map before reading raw files.",
            "arguments": [
                { "name": "repo", "description": "Optional repository path or repo_id", "required": false }
            ]
        },
        {
            "name": "safe_edit_plan",
            "description": "Gather deterministic contracts, blast radius, and required tests before editing a target symbol.",
            "arguments": [
                { "name": "target", "description": "Symbol name or node ID to edit", "required": true }
            ]
        },
        {
            "name": "trace_bug",
            "description": "Trace execution and database/event boundaries from an entry point to diagnose a bug.",
            "arguments": [
                { "name": "entry_point", "description": "Function, route, or handler name", "required": true }
            ]
        },
        {
            "name": "ux_audit",
            "description": "Audit end-to-end UX flows, prototype drift, and feature E2E coverage when product layers exist.",
            "arguments": [
                { "name": "query", "description": "UI button label, screen, or feature name", "required": false }
            ]
        }
    ])
}

pub fn mcp_resources_manifest() -> Value {
    json!([
        {
            "uri": "codegraph://repos",
            "name": "Registered Device Repositories",
            "description": "All CodeGraph-indexed repositories on this device and the active workspace.",
            "mimeType": "application/json"
        },
        {
            "uri": "codegraph://capabilities",
            "name": "Active Repository Capabilities",
            "description": "Dynamically detected languages, UI layer, prototypes, tickets, and product manifest.",
            "mimeType": "application/json"
        },
        {
            "uri": "codegraph://arch-map",
            "name": "Compact Domain Architecture Map",
            "description": "Top-level domains, inter-domain dependencies, utility hubs, and cycle alerts.",
            "mimeType": "application/json"
        },
        {
            "uri": "codegraph://product-map",
            "name": "Product & Design Map",
            "description": "Features, prototypes, UI controls, and linked tickets (when present).",
            "mimeType": "application/json"
        }
    ])
}

/// Multi-repository MCP session supporting one global MCP server serving multiple distinct
/// projects on the same device without cross-contamination.
pub struct McpSession {
    pub default_repo: PathBuf,
    pub active_repo: PathBuf,
    pub roots: Vec<PathBuf>,
    pub read_only: bool,
    pub storage_mode: StorageMode,
    pub codegraph_home: PathBuf,
    pub custom_db: Option<PathBuf>,
    stores: HashMap<PathBuf, GraphStore>,
}

impl McpSession {
    pub fn new(
        default_repo: PathBuf,
        read_only: bool,
        storage_mode: StorageMode,
        codegraph_home: PathBuf,
        custom_db: Option<PathBuf>,
    ) -> Self {
        let canon = default_repo.canonicalize().unwrap_or(default_repo);
        Self {
            default_repo: canon.clone(),
            active_repo: canon.clone(),
            roots: vec![canon],
            read_only,
            storage_mode,
            codegraph_home,
            custom_db,
            stores: HashMap::new(),
        }
    }

    /// Updates active workspace roots from MCP `roots/list` URIs (`file://...`).
    pub fn set_roots_from_uris(&mut self, uris: &[String]) {
        let parsed: Vec<PathBuf> = uris
            .iter()
            .filter_map(|u| parse_file_uri(u).or_else(|| Some(PathBuf::from(u))))
            .map(|p| p.canonicalize().unwrap_or(p))
            .filter(|p| p.is_dir())
            .collect();
        if !parsed.is_empty() {
            self.active_repo = parsed[0].clone();
            self.roots = parsed;
        }
    }

    fn resolve_target_repo(&self, args: &Value) -> PathBuf {
        if let Some(repo_arg) = args.get("repo").and_then(|v| v.as_str()) {
            if !repo_arg.trim().is_empty() {
                return resolve_repo_reference(repo_arg, &self.active_repo, &self.codegraph_home);
            }
        }
        self.active_repo.clone()
    }

    fn open_or_get_store(&mut self, repo_root: &Path) -> Result<(PathBuf, &mut GraphStore)> {
        let canon = repo_root
            .canonicalize()
            .unwrap_or_else(|_| repo_root.to_path_buf());
        let custom_db = if canon == self.default_repo {
            self.custom_db.as_deref()
        } else {
            None
        };
        let identity = build_repo_identity(&canon, custom_db, self.storage_mode, &self.codegraph_home);

        if !self.stores.contains_key(&canon) {
            let mut store = GraphStore::open(&identity.db_path)?;
            ensure_repo_bootstrapped(&identity, &mut store, &self.codegraph_home)?;
            self.stores.insert(canon.clone(), store);
        }

        let store = self
            .stores
            .get_mut(&canon)
            .expect("store inserted above");
        Ok((canon, store))
    }

    pub fn handle_request(&mut self, req: &Value) -> Option<Value> {
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

        // Handle client-sent root update notifications cleanly
        if method == "notifications/roots/list_changed" {
            if let Some(roots_arr) = req
                .get("params")
                .and_then(|p| p.get("roots"))
                .and_then(|r| r.as_array())
            {
                let uris: Vec<String> = roots_arr
                    .iter()
                    .filter_map(|r| r.get("uri").and_then(|u| u.as_str()).map(|s| s.to_string()))
                    .collect();
                self.set_roots_from_uris(&uris);
            }
            return None;
        }

        if id.is_none() && method.starts_with("notifications/") {
            return None;
        }

        let id_val = id.unwrap_or(Value::Null);

        match method {
            "initialize" => {
                // Opportunistically capture rootUri / workspaceFolders if client sends them
                if let Some(params) = req.get("params") {
                    let mut uris = Vec::new();
                    if let Some(folders) = params.get("workspaceFolders").and_then(|v| v.as_array()) {
                        for f in folders {
                            if let Some(u) = f.get("uri").and_then(|v| v.as_str()) {
                                uris.push(u.to_string());
                            }
                        }
                    }
                    if let Some(u) = params.get("rootUri").and_then(|v| v.as_str()) {
                        uris.push(u.to_string());
                    }
                    if !uris.is_empty() {
                        self.set_roots_from_uris(&uris);
                    }
                }
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "result": initialize_result()
                }))
            }
            "roots/set" => {
                let uris: Vec<String> = req
                    .get("params")
                    .and_then(|p| p.get("roots"))
                    .and_then(|r| r.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|item| {
                                item.as_str()
                                    .or_else(|| item.get("uri").and_then(|u| u.as_str()))
                                    .map(|s| s.to_string())
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.set_roots_from_uris(&uris);
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "result": {
                        "active_repo_id": compute_repo_id(&self.active_repo),
                        "active_repo_root": self.active_repo.to_string_lossy(),
                        "roots": self.roots.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>()
                    }
                }))
            }
            "tools/list" | "prompts/list" | "prompts/get" | "resources/list" => {
                handle_static_mcp_method(method, id_val, req)
            }
            "resources/read" => {
                let uri = req
                    .get("params")
                    .and_then(|p| p.get("uri"))
                    .and_then(|u| u.as_str())
                    .unwrap_or("");
                Some(format_resource_read_response(id_val, uri, self.read_resource(uri)))
            }
            "tools/call" => {
                let params = req.get("params").cloned().unwrap_or(Value::Null);
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));

                let result = if name == "list_repos" {
                    Ok(json!({
                        "freshness": { "sync_ms": 0 },
                        "repo_context": repo_context_json(&self.active_repo),
                        "data": {
                            "active_repo_id": compute_repo_id(&self.active_repo),
                            "active_repo_root": self.active_repo.to_string_lossy(),
                            "session_roots": self.roots.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>(),
                            "registered_repos": list_registered_repos(&self.codegraph_home)
                        }
                    }))
                } else {
                    let target_repo = self.resolve_target_repo(&args);
                    let read_only = self.read_only;
                    match self.open_or_get_store(&target_repo) {
                        Ok((canon_repo, store)) => {
                            dispatch_tool_call_with_opts(&canon_repo, store, name, &args, read_only)
                        }
                        Err(e) => Err(e),
                    }
                };

                Some(format_tool_call_response(id_val, result))
            }
            _ => Some(method_not_found_response(id_val, method)),
        }
    }

    fn read_resource(&mut self, uri: &str) -> Result<String> {
        if uri == "codegraph://repos" {
            return Ok(serde_json::to_string_pretty(&json!({
                "active_repo_id": compute_repo_id(&self.active_repo),
                "active_repo_root": self.active_repo.to_string_lossy(),
                "registered_repos": list_registered_repos(&self.codegraph_home)
            }))?);
        }
        let target = self.active_repo.clone();
        let home = self.codegraph_home.clone();
        let (canon, store) = self.open_or_get_store(&target)?;
        read_resource_for_store(&canon, store, uri, &home)
    }
}

fn build_prompt_response(name: &str, args: &Value) -> Result<Value> {
    let text = match name {
        "orient_repo" => {
            let repo_hint = args
                .get("repo")
                .and_then(|v| v.as_str())
                .map(|r| format!(" for repo `{r}`"))
                .unwrap_or_default();
            format!(
                "Orient in the codebase{repo_hint} using CodeGraph: call `capabilities` first to detect active layers, then call `arch_map` (level='domains') and only open specific files returned by `locate`."
            )
        }
        "safe_edit_plan" => {
            let target = args.get("target").and_then(|v| v.as_str()).unwrap_or("<symbol>");
            format!(
                "Before editing `{target}`, call `context_pack(target='{target}', intent='edit')` and `impact_analysis(targets=['{target}'])`. Review all contracts, annotations/ADRs, impacted UI/prototypes, and required tests before modifying code."
            )
        }
        "trace_bug" => {
            let entry = args
                .get("entry_point")
                .and_then(|v| v.as_str())
                .unwrap_or("<entry_point>");
            format!(
                "Investigate the bug starting at `{entry}`: call `trace_flow(entry_point='{entry}')` and `context_pack(target='{entry}', intent='debug')` to inspect downstream services, SQL tables, and events."
            )
        }
        "ux_audit" => {
            let q = args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("primary checkout action");
            format!(
                "Run a Product & UX audit: call `product_map`, `design_drift`, `feature_coverage`, and `trace_ux(query='{q}')` to verify prototype alignment and E2E test coverage."
            )
        }
        _ => anyhow::bail!("unknown prompt `{name}`"),
    };
    Ok(json!({
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": text }
        }]
    }))
}

fn repo_context_json(repo_root: &Path) -> Value {
    let canon = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    json!({
        "repo_id": compute_repo_id(&canon),
        "repo_name": canon.file_name().and_then(|s| s.to_str()).unwrap_or("repo"),
        "repo_root": canon.to_string_lossy()
    })
}

fn initialize_result() -> Value {
    json!({
        "protocolVersion": "2024-11-05",
        "capabilities": {
            "tools": {},
            "prompts": {},
            "resources": {}
        },
        "serverInfo": {
            "name": "codegraph-mcp",
            "version": env!("CARGO_PKG_VERSION")
        }
    })
}

fn handle_static_mcp_method(method: &str, id_val: Value, req: &Value) -> Option<Value> {
    match method {
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": { "tools": mcp_tools_manifest() }
        })),
        "prompts/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": { "prompts": mcp_prompts_manifest() }
        })),
        "prompts/get" => {
            let params = req.get("params").cloned().unwrap_or(Value::Null);
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match build_prompt_response(name, &args) {
                Ok(res) => Some(json!({ "jsonrpc": "2.0", "id": id_val, "result": res })),
                Err(e) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "error": { "code": -32602, "message": e.to_string() }
                })),
            }
        }
        "resources/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": { "resources": mcp_resources_manifest() }
        })),
        _ => None,
    }
}

fn read_resource_for_store(
    repo_root: &Path,
    store: &GraphStore,
    uri: &str,
    codegraph_home: &Path,
) -> Result<String> {
    match uri {
        "codegraph://repos" => Ok(serde_json::to_string_pretty(&json!({
            "active_repo_id": compute_repo_id(&repo_root.canonicalize().unwrap_or_else(|_| repo_root.to_path_buf())),
            "active_repo_root": repo_root.to_string_lossy(),
            "registered_repos": list_registered_repos(codegraph_home)
        }))?),
        "codegraph://capabilities" => {
            let cap = probe_capabilities(repo_root, store)?;
            Ok(serde_json::to_string_pretty(&cap)?)
        }
        "codegraph://arch-map" => {
            let map = arch_map(store, "domains", None)?;
            Ok(serde_json::to_string_pretty(&map)?)
        }
        "codegraph://product-map" => {
            let map = product_map(store, None)?;
            Ok(serde_json::to_string_pretty(&map)?)
        }
        _ => anyhow::bail!("unknown resource URI `{uri}`"),
    }
}

fn format_resource_read_response(id_val: Value, uri: &str, res: Result<String>) -> Value {
    match res {
        Ok(text) => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {
                "contents": [{
                    "uri": uri,
                    "mimeType": "application/json",
                    "text": text
                }]
            }
        }),
        Err(e) => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "error": { "code": -32602, "message": e.to_string() }
        }),
    }
}

fn format_tool_call_response(id_val: Value, result: Result<Value>) -> Value {
    match result {
        Ok(payload) => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {
                "content": [{
                    "type": "text",
                    "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                }],
                "structuredContent": payload
            }
        }),
        Err(e) => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {
                "isError": true,
                "content": [{
                    "type": "text",
                    "text": format!("error: {e}")
                }]
            }
        }),
    }
}

fn method_not_found_response(id_val: Value, method: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id_val,
        "error": {
            "code": -32601,
            "message": format!("method not found: {method}")
        }
    })
}

/// Backward-compatible single-store JSON-RPC 2.0 MCP request handler sharing dispatch with `McpSession`.
pub fn handle_jsonrpc_request(
    repo_root: &Path,
    store: &mut GraphStore,
    req: &Value,
) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

    if id.is_none() && method.starts_with("notifications/") {
        return None;
    }

    let id_val = id.unwrap_or(Value::Null);

    match method {
        "initialize" => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": initialize_result()
        })),
        "tools/list" | "prompts/list" | "prompts/get" | "resources/list" => {
            handle_static_mcp_method(method, id_val, req)
        }
        "resources/read" => {
            let uri = req
                .get("params")
                .and_then(|p| p.get("uri"))
                .and_then(|u| u.as_str())
                .unwrap_or("");
            let home = default_codegraph_home();
            Some(format_resource_read_response(
                id_val,
                uri,
                read_resource_for_store(repo_root, store, uri, &home),
            ))
        }
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(Value::Null);
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let res = dispatch_tool_call_with_opts(repo_root, store, name, &args, false);
            Some(format_tool_call_response(id_val, res))
        }
        _ => Some(method_not_found_response(id_val, method)),
    }
}

fn dispatch_tool_call_with_opts(
    repo_root: &Path,
    store: &mut GraphStore,
    name: &str,
    args: &Value,
    read_only: bool,
) -> Result<Value> {
    if name == "list_repos" {
        let home = default_codegraph_home();
        return Ok(json!({
            "freshness": { "sync_ms": 0 },
            "repo_context": repo_context_json(repo_root),
            "data": {
                "active_repo_id": compute_repo_id(&repo_root.canonicalize().unwrap_or_else(|_| repo_root.to_path_buf())),
                "active_repo_root": repo_root.to_string_lossy(),
                "registered_repos": list_registered_repos(&home)
            }
        }));
    }

    let sync = sync_dirty_files(repo_root, store)?;
    if sync.files_indexed > 0 || sync.files_deleted > 0 {
        if let Err(e) = run_adaptive_enrichment(repo_root, store, None) {
            eprintln!("[codegraph-mcp] warning: enrichment failed after dirty sync: {e}");
        }
    }

    let freshness = json!({
        "git_head": sync.git_head,
        "dirty_files_reindexed": sync.files_indexed,
        "files_deleted": sync.files_deleted,
        "sync_ms": sync.elapsed_ms
    });

    let data: Value = match name {
        "capabilities" => serde_json::to_value(probe_capabilities(repo_root, store)?)?,
        "arch_map" => {
            let level = args.get("level").and_then(|v| v.as_str()).unwrap_or("domains");
            let scope = args.get("scope").and_then(|v| v.as_str());
            serde_json::to_value(arch_map(store, level, scope)?)?
        }
        "product_map" => {
            let scope = args.get("scope").and_then(|v| v.as_str());
            serde_json::to_value(product_map(store, scope)?)?
        }
        "locate" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let kind = args.get("kind").and_then(|v| v.as_str()).map(NodeKind::parse);
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
            serde_json::to_value(store.locate(query, kind.as_ref(), limit)?)?
        }
        "context_pack" => {
            let target = args.get("target").and_then(|v| v.as_str()).unwrap_or("");
            let intent = ContextIntent::parse(
                args.get("intent").and_then(|v| v.as_str()).unwrap_or("edit"),
            );
            let budget = args
                .get("token_budget")
                .and_then(|v| v.as_u64())
                .unwrap_or(2000) as usize;
            serde_json::to_value(context_pack(store, target, intent, budget)?)?
        }
        "impact_analysis" => {
            let targets: Vec<String> = args
                .get("targets")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let max_depth = args.get("max_depth").and_then(|v| v.as_i64()).unwrap_or(3);
            serde_json::to_value(impact_analysis(store, &targets, max_depth)?)?
        }
        "trace_flow" => {
            let entry = args
                .get("entry_point")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let max_depth = args.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(6) as usize;
            serde_json::to_value(trace_flow(store, entry, max_depth)?)?
        }
        "trace_ux" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let max_depth = args.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(8) as usize;
            serde_json::to_value(trace_ux(store, query, max_depth)?)?
        }
        "ticket_context" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            serde_json::to_value(ticket_context(store, query)?)?
        }
        "design_drift" => serde_json::to_value(compute_design_drift(store)?)?,
        "feature_coverage" => serde_json::to_value(feature_coverage(store)?)?,
        "graph_diff" => {
            let base = args
                .get("base_snapshot")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            serde_json::to_value(graph_diff_with_health(store, base)?)?
        }
        "annotate" => {
            if read_only {
                anyhow::bail!("MCP server is running in --read-only mode; `annotate` is disabled");
            }
            let raw_target = args.get("target_id").and_then(|v| v.as_str()).unwrap_or("");
            let target_id = resolve_annotation_target(store, raw_target);
            let body = args.get("body").and_then(|v| v.as_str()).unwrap_or("");
            let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("note");
            let author = args.get("author").and_then(|v| v.as_str()).unwrap_or("agent");
            let now = unix_now();
            let ann = Annotation {
                id: format!("ann-{}-{now}", target_id.replace([':', '/'], "_")),
                target_id,
                author: author.to_string(),
                kind: kind.to_string(),
                body: body.to_string(),
                updated_at: now,
            };
            store.upsert_annotation(&ann)?;
            let yaml_path = repo_root.join(".codegraph/annotations.yaml");
            let count = store.export_annotations_yaml(&yaml_path)?;
            json!({ "saved": ann, "total_annotations": count })
        }
        "upsert_concept" => {
            if read_only {
                anyhow::bail!("MCP server is running in --read-only mode; `upsert_concept` is disabled");
            }
            let id = args.get("id").and_then(|v| v.as_str());
            let kind = args.get("kind").and_then(|v| v.as_str());
            let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let summary = args.get("summary").and_then(|v| v.as_str()).unwrap_or("");
            let rationale = args.get("rationale").and_then(|v| v.as_str());
            let source_file = args.get("source_file").and_then(|v| v.as_str()).unwrap_or("");
            let line = args.get("line").and_then(|v| v.as_i64()).unwrap_or(0);
            let verified_commit = args
                .get("verified_commit")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let author = args.get("author").and_then(|v| v.as_str());
            let concept = upsert_agent_concept(
                repo_root,
                store,
                id,
                kind,
                name,
                summary,
                rationale,
                source_file,
                line,
                verified_commit,
                author,
            )?;
            serde_json::to_value(concept)?
        }
        "link_nodes" => {
            if read_only {
                anyhow::bail!("MCP server is running in --read-only mode; `link_nodes` is disabled");
            }
            let src_id = args.get("src_id").and_then(|v| v.as_str()).unwrap_or("");
            let dst_id = args.get("dst_id").and_then(|v| v.as_str()).unwrap_or("");
            let kind = args.get("kind").and_then(|v| v.as_str());
            let rationale = args.get("rationale").and_then(|v| v.as_str());
            let source_file = args.get("source_file").and_then(|v| v.as_str()).unwrap_or("");
            let line = args.get("line").and_then(|v| v.as_i64()).unwrap_or(0);
            let verified_commit = args
                .get("verified_commit")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let author = args.get("author").and_then(|v| v.as_str());
            let link = upsert_agent_link(
                repo_root,
                store,
                src_id,
                dst_id,
                kind,
                rationale,
                source_file,
                line,
                verified_commit,
                author,
            )?;
            serde_json::to_value(link)?
        }
        "full_graph_overview" => {
            let max_nodes = args
                .get("max_nodes")
                .and_then(|v| v.as_u64())
                .unwrap_or(150) as usize;
            let scope = args.get("scope").and_then(|v| v.as_str());
            serde_json::to_value(full_graph_overview(store, max_nodes, scope)?)?
        }
        "sequence_trace" => {
            let query = args
                .get("query")
                .or_else(|| args.get("entry_point"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let max_depth = args.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(8) as usize;
            serde_json::to_value(sequence_trace(store, query, max_depth)?)?
        }
        "data_erd_map" => serde_json::to_value(data_erd_map(store)?)?,
        _ => anyhow::bail!("unknown tool `{name}`"),
    };

    Ok(json!({
        "freshness": freshness,
        "repo_context": repo_context_json(repo_root),
        "data": data
    }))
}

pub fn run_stdio_mcp_server(session: &mut McpSession) -> Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("parse error: {e}") }
                });
                writeln!(stdout, "{}", serde_json::to_string(&err_resp)?)?;
                stdout.flush()?;
                continue;
            }
        };
        if let Some(resp) = session.handle_request(&req) {
            writeln!(stdout, "{}", serde_json::to_string(&resp)?)?;
            stdout.flush()?;
        }
    }
    Ok(())
}

pub struct McpHttpHandle {
    pub addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
}

impl McpHttpHandle {
    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
    }
}

/// Starts a Streamable HTTP JSON-RPC 2.0 MCP server (`POST /mcp`, `GET /mcp/health`)
/// for remote, containerized, and open-source Python/DeepSeek/OpenHands harnesses.
pub fn run_http_mcp_server(session: McpSession, host: &str, port: u16) -> Result<()> {
    let listener = TcpListener::bind(format!("{host}:{port}"))?;
    let addr = listener.local_addr()?;
    eprintln!(
        "codegraph MCP Streamable HTTP server listening on http://{addr}/mcp (default repo: {})",
        session.default_repo.display()
    );
    let shared = Arc::new(Mutex::new(session));
    let shutdown = Arc::new(AtomicBool::new(false));
    mcp_http_loop(listener, shared, shutdown)
}

pub fn spawn_ephemeral_mcp_http_server(session: McpSession) -> Result<McpHttpHandle> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?;
    let shared = Arc::new(Mutex::new(session));
    let shutdown = Arc::new(AtomicBool::new(false));
    let sd = Arc::clone(&shutdown);
    thread::spawn(move || {
        let _ = mcp_http_loop(listener, shared, sd);
    });
    Ok(McpHttpHandle { addr, shutdown })
}

fn mcp_http_loop(
    listener: TcpListener,
    session: Arc<Mutex<McpSession>>,
    shutdown: Arc<AtomicBool>,
) -> Result<()> {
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
        let sess = Arc::clone(&session);
        thread::spawn(move || {
            let _ = handle_mcp_http_conn(stream, &sess);
        });
    }
    Ok(())
}

fn handle_mcp_http_conn(mut stream: TcpStream, session: &Arc<Mutex<McpSession>>) -> Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));

    // Scope BufReader over `&mut stream` to avoid `try_clone()` socket duplication
    // races on Windows (Winsock2 WSAECONNRESET / error 10054).
    let (method, path, body) = {
        let mut reader = BufReader::new(&mut stream);
        let mut req_line = String::new();
        if reader.read_line(&mut req_line)? == 0 {
            return Ok(());
        }
        let parts: Vec<&str> = req_line.split_whitespace().collect();
        if parts.len() < 2 {
            drop(reader);
            let res = write_http_json(&mut stream, 400, &json!({ "error": "malformed request" }));
            finish_mcp_http_connection(stream);
            return res;
        }
        let method = parts[0].to_string();
        let path = parts[1].split('?').next().unwrap_or(parts[1]).to_string();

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
        let mut body = vec![0u8; content_len.min(2 * 1024 * 1024)];
        if !body.is_empty() {
            reader.read_exact(&mut body)?;
        }
        (method, path, body)
    };

    let res = if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n";
        stream.write_all(resp.as_bytes())?;
        stream.flush()?;
        Ok(())
    } else if method == "GET" && (path == "/mcp/health" || path == "/health") {
        let guard = session.lock().map_err(|_| anyhow::anyhow!("session lock poisoned"))?;
        let repos = list_registered_repos(&guard.codegraph_home);
        write_http_json(
            &mut stream,
            200,
            &json!({
                "status": "ok",
                "service": "codegraph-mcp-http",
                "version": env!("CARGO_PKG_VERSION"),
                "read_only": guard.read_only,
                "active_repo": repo_context_json(&guard.active_repo),
                "registered_repos_count": repos.len()
            }),
        )
    } else if method == "POST" && (path == "/mcp" || path == "/") {
        match serde_json::from_slice::<Value>(&body) {
            Ok(rpc) => {
                let mut guard = session.lock().map_err(|_| anyhow::anyhow!("session lock poisoned"))?;
                match guard.handle_request(&rpc) {
                    Some(resp) => write_http_json(&mut stream, 200, &resp),
                    None => {
                        let resp = "HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n";
                        stream.write_all(resp.as_bytes())?;
                        stream.flush()?;
                        Ok(())
                    }
                }
            }
            Err(e) => write_http_json(
                &mut stream,
                400,
                &json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("parse error: {e}") }
                }),
            ),
        }
    } else {
        write_http_json(&mut stream, 404, &json!({ "error": "not found; POST /mcp or GET /mcp/health" }))
    };

    finish_mcp_http_connection(stream);
    res
}

fn finish_mcp_http_connection(mut stream: TcpStream) {
    let _ = stream.shutdown(Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let mut drain = [0u8; 64];
    while let Ok(n) = stream.read(&mut drain) {
        if n == 0 {
            break;
        }
    }
}

fn write_http_json(stream: &mut TcpStream, status: u16, val: &Value) -> Result<()> {
    let bytes = serde_json::to_vec(val)?;
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    let mut payload = Vec::with_capacity(head.len() + bytes.len());
    payload.extend_from_slice(head.as_bytes());
    payload.extend_from_slice(&bytes);
    stream.write_all(&payload)?;
    stream.flush()?;
    Ok(())
}

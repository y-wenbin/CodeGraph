//! The MCP server: what each client has open, and the messages of the protocol. Runs over stdio here, and over
//! HTTP in `mcp_http`.

use crate::arguments::Arguments;
use crate::mcp_catalog::{instructions, project_resource, prompt, prompts, repos, resources};
use crate::tool_answer::{resource_text, ToolAnswer};
use crate::tool_schemas::{input_schema, TOOLS};
use crate::tools::{repo_context, run_tool};
use crate::workspace::{
    build_repo_identity, compute_repo_id, find_repo_root, open_repo, parse_file_uri, RepoRoot, StorageMode,
};
use anyhow::{anyhow, Result};
use cartographer_store::GraphStore;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Where a client's roots come from. A later variant outranks an earlier one, in whatever order the
/// messages arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RootsFrom {
    WorkingDir,
    Initialize,
    Client,
}

/// What one client has open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub active_repo: PathBuf,
    pub roots: Vec<PathBuf>,
    from: RootsFrom,
    can_list_roots: bool,
    should_ask_roots: bool,
    /// Number of `roots/list` requests so far, because each needs its own id
    roots_requests: u32,
}

impl Workspace {
    fn new(repo: PathBuf) -> Self {
        Self {
            roots: vec![repo.clone()],
            active_repo: repo,
            from: RootsFrom::WorkingDir,
            can_list_roots: false,
            should_ask_roots: false,
            roots_requests: 0,
        }
    }

    fn roots_request_id(&self) -> String {
        format!("cartographer-roots-{}", self.roots_requests)
    }

    /// Fails when none of `uris` is a project; the roots then stay as they are.
    fn set_roots(&mut self, uris: &[String], from: RootsFrom) -> Result<()> {
        if from < self.from {
            return Ok(());
        }
        let mut roots: Vec<PathBuf> = Vec::new();
        let mut problem = None;
        for uri in uris {
            let path = parse_file_uri(uri).unwrap_or_else(|| PathBuf::from(uri));
            match RepoRoot::locate(&path) {
                Ok(root) if roots.iter().any(|r| r == root.as_path()) => {}
                Ok(root) => roots.push(root.as_path().to_path_buf()),
                Err(e) => problem = Some(e),
            }
        }
        match (roots.first(), problem) {
            (Some(first), _) => {
                self.active_repo = first.clone();
                self.roots = roots;
                self.from = from;
                Ok(())
            }
            (None, Some(e)) => Err(e),
            (None, None) => Ok(()),
        }
    }
}

type SharedStore = Arc<Mutex<Option<GraphStore>>>;

/// A request that panicked leaves nothing half-done here: databases roll back by themselves.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One MCP server for every project on the device.
pub struct McpSession {
    pub default_repo: PathBuf,
    /// The workspace of the stdio client, and the one that new HTTP clients start with
    pub workspace: Workspace,
    pub read_only: bool,
    pub storage_mode: StorageMode,
    pub cartographer_home: PathBuf,
    pub custom_db: Option<PathBuf>,
    /// Each project has its own lock, so that a long first index only blocks its own project
    stores: Mutex<HashMap<PathBuf, SharedStore>>,
}

impl McpSession {
    /// `default_repo` is only checked when a tool needs it: many apps start their servers in `/`.
    pub fn new(
        default_repo: PathBuf,
        read_only: bool,
        storage_mode: StorageMode,
        cartographer_home: PathBuf,
        custom_db: Option<PathBuf>,
    ) -> Self {
        let root = find_repo_root(&default_repo);
        Self {
            default_repo: root.clone(),
            workspace: Workspace::new(root),
            read_only,
            storage_mode,
            cartographer_home,
            custom_db,
            stores: Mutex::default(),
        }
    }

    fn with_store<T>(
        &self,
        root: &RepoRoot,
        work: impl FnOnce(&mut GraphStore) -> Result<T>,
    ) -> Result<T> {
        let path = root.as_path();
        let shared = Arc::clone(lock(&self.stores).entry(path.to_path_buf()).or_default());
        let mut store = lock(&shared);
        if store.is_none() {
            let custom_db = self.custom_db.as_deref().filter(|_| path == self.default_repo);
            let identity =
                build_repo_identity(root, custom_db, self.storage_mode, &self.cartographer_home);
            *store = Some(open_repo(&identity, &self.cartographer_home)?.0);
        }
        work(store.as_mut().expect("opened above"))
    }

    pub fn handle_jsonrpc_request(&mut self, req: &Value) -> Option<Value> {
        let mut workspace = self.workspace.clone();
        let answer = self.handle_message(&mut workspace, req);
        self.workspace = workspace;
        answer
    }

    /// Answers a JSON-RPC message or batch. `None` when there is nothing to answer.
    pub fn handle_message(&self, workspace: &mut Workspace, message: &Value) -> Option<Value> {
        match message {
            Value::Array(batch) if !batch.is_empty() => {
                let answers: Vec<Value> =
                    batch.iter().filter_map(|m| self.handle_single(workspace, m)).collect();
                (!answers.is_empty()).then_some(Value::Array(answers))
            }
            _ => self.handle_single(workspace, message),
        }
    }

    /// The question to put to a client that announced its roots or a change of them.
    fn take_roots_request(&mut self) -> Option<Value> {
        let workspace = &mut self.workspace;
        std::mem::take(&mut workspace.should_ask_roots).then(|| {
            workspace.roots_requests += 1;
            json!({ "jsonrpc": "2.0", "id": workspace.roots_request_id(), "method": "roots/list" })
        })
    }

    fn handle_single(&self, workspace: &mut Workspace, req: &Value) -> Option<Value> {
        let id = req.get("id").cloned();
        let Some(method) = req.get("method").and_then(Value::as_str) else {
            let is_answer = req.get("result").is_some() || req.get("error").is_some();
            if is_answer {
                if id.as_ref().is_some_and(|id| *id == workspace.roots_request_id()) {
                    let _ = workspace.set_roots(&root_uris(&req["result"]), RootsFrom::Client);
                }
                return None;
            }
            return Some(error_response(id.unwrap_or(Value::Null), -32600, "invalid request"));
        };

        let Some(id_val) = id else {
            let is_change = method == "notifications/roots/list_changed";
            let uris = root_uris(&req["params"]);
            if is_change && !uris.is_empty() {
                let _ = workspace.set_roots(&uris, RootsFrom::Client);
            } else if is_change || method == "notifications/initialized" {
                workspace.should_ask_roots = workspace.can_list_roots;
            }
            return None;
        };

        let params = &req["params"];
        let result = match method {
            "initialize" => {
                workspace.can_list_roots = params["capabilities"].get("roots").is_some();
                let folders = params["workspaceFolders"].as_array().into_iter().flatten();
                let uris: Vec<String> = [&params["rootUri"]]
                    .into_iter()
                    .chain(folders.map(|f| &f["uri"]))
                    .filter_map(|uri| uri.as_str().map(str::to_string))
                    .collect();
                let _ = workspace.set_roots(&uris, RootsFrom::Initialize);
                Ok(server_info())
            }
            "ping" => Ok(json!({})),
            "roots/set" => workspace.set_roots(&root_uris(params), RootsFrom::Client).map(|()| {
                json!({
                    "active_repo_id": compute_repo_id(&workspace.active_repo),
                    "active_repo_root": workspace.active_repo,
                    "roots": workspace.roots
                })
            }),
            "tools/list" => Ok(json!({ "tools": *TOOLS })),
            "tools/call" => Ok(tool_result(self.call_tool(workspace, params))),
            "prompts/list" => Ok(json!({ "prompts": prompts() })),
            "prompts/get" => prompt(params["name"].as_str().unwrap_or(""), &params["arguments"]),
            "resources/list" => Ok(json!({ "resources": resources() })),
            "resources/read" => {
                let uri = params["uri"].as_str().unwrap_or("");
                self.read_resource(workspace, uri)
                    .map(|text| json!({ "contents": [{ "uri": uri, "mimeType": "application/json", "text": text }] }))
            }
            _ => return Some(error_response(id_val, -32601, &format!("method not found: {method}"))),
        };
        Some(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id_val, "result": result }),
            Err(e) => error_response(id_val, -32602, &e.to_string()),
        })
    }

    fn call_tool(&self, workspace: &Workspace, params: &Value) -> Result<ToolAnswer> {
        let name = params["name"].as_str().unwrap_or("");
        let schema = input_schema(name).ok_or_else(|| anyhow!("unknown tool `{name}`"))?;
        let args = Arguments::read(name, schema, &params["arguments"])?;
        if name == "list_repos" {
            let mut data = repos(&workspace.active_repo, &self.cartographer_home);
            data["session_roots"] = json!(workspace.roots);
            return Ok(ToolAnswer {
                tool: name.to_string(),
                reasons: args.reasons,
                freshness: json!({ "sync_ms": 0 }),
                repo_context: repo_context(&workspace.active_repo),
                data,
                ..ToolAnswer::default()
            });
        }
        let root = RepoRoot::from_reference(args.text("repo"), &workspace.active_repo, &self.cartographer_home)?;
        self.with_store(&root, |store| run_tool(root.as_path(), store, name, args, self.read_only))
    }

    fn read_resource(&self, workspace: &Workspace, uri: &str) -> Result<String> {
        if uri == "cartographer://repos" {
            return resource_text(&repos(&workspace.active_repo, &self.cartographer_home));
        }
        let root = RepoRoot::locate(&workspace.active_repo)?;
        self.with_store(&root, |store| project_resource(root.as_path(), store, uri))
    }
}

/// The URIs in `{ "roots": [...] }`, given as `{ "uri": "..." }` or as plain strings.
fn root_uris(params: &Value) -> Vec<String> {
    let roots = params["roots"].as_array().into_iter().flatten();
    roots.filter_map(|r| r.as_str().or_else(|| r["uri"].as_str())).map(str::to_string).collect()
}

pub(crate) fn error_response(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn server_info() -> Value {
    json!({
        "protocolVersion": "2024-11-05",
        "capabilities": { "tools": {}, "prompts": {}, "resources": {} },
        "serverInfo": { "name": "the-cartographer", "version": env!("CARGO_PKG_VERSION") },
        "instructions": instructions()
    })
}

/// The only way out for the answer of a tool, so its limit holds for all of them.
fn tool_result(answer: Result<ToolAnswer>) -> Value {
    match answer {
        Ok(answer) => json!({ "content": [{ "type": "text", "text": answer.into_text() }] }),
        Err(e) => json!({ "isError": true, "content": [{ "type": "text", "text": format!("error: {e}") }] }),
    }
}

pub fn run_stdio_mcp_server(session: &mut McpSession) -> Result<()> {
    let mut stdout = std::io::stdout();
    for line in std::io::stdin().lock().split(b'\n') {
        let line = line?;
        if line.trim_ascii().is_empty() {
            continue;
        }
        let answer = match serde_json::from_slice(&line) {
            Ok(message) => session.handle_jsonrpc_request(&message),
            Err(e) => Some(error_response(Value::Null, -32700, &format!("parse error: {e}"))),
        };
        for message in answer.into_iter().chain(session.take_roots_request()) {
            writeln!(stdout, "{message}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

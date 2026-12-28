//! Projects on disk that are served the way an agent sees them: through one MCP session.

use cartographer_cli::mcp::McpSession;
use cartographer_cli::pipeline::run_adaptive_enrichment;
use cartographer_cli::workspace::StorageMode;
use cartographer_graph::{Evidence, NewConcept};
use cartographer_parser::index_repository;
use cartographer_store::{Edge, EdgeKind, GraphStore, NodeKind};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use tempfile::{tempdir, TempDir};

pub struct Project {
    dir: TempDir,
    pub root: PathBuf,
    pub session: McpSession,
}

impl Project {
    pub fn empty() -> Self {
        Self::new::<&str>(&[])
    }

    pub fn new<T: AsRef<[u8]>>(files: &[(&str, T)]) -> Self {
        Self::named("repo", files)
    }

    pub fn named<T: AsRef<[u8]>>(name: &str, files: &[(&str, T)]) -> Self {
        let dir = tempdir().unwrap();
        let root = dir.path().join(name);
        for (path, text) in files {
            write(&root, path, text);
        }
        Self::open(dir, root)
    }

    /// A copy of `fixtures/<name>`
    pub fn fixture(name: &str) -> Self {
        let dir = tempdir().unwrap();
        let root = dir.path().join(name);
        copy_dir(&workspace_root().join("fixtures").join(name), &root);
        Self::open(dir, root)
    }

    fn open(dir: TempDir, root: PathBuf) -> Self {
        fs::create_dir_all(&root).unwrap();
        let root = canonical(&root);
        let home = dir.path().join("home");
        let session = McpSession::new(root.clone(), false, StorageMode::Local, home, None);
        Self { dir, root, session }
    }

    /// Another client of the same project, with its own connection
    pub fn second_session(&self, read_only: bool) -> McpSession {
        McpSession::new(self.root.clone(), read_only, StorageMode::Local, self.dir.path().join("home"), None)
    }

    pub fn write(&self, path: &str, text: impl AsRef<[u8]>) {
        write(&self.root, path, text);
    }

    pub fn call(&mut self, tool: &str, arguments: Value) -> Value {
        call(&mut self.session, tool, arguments)
    }

    /// The whole answer, or the text of the error
    pub fn ask(&mut self, tool: &str, arguments: Value) -> Result<Value, String> {
        answer(&self.call(tool, arguments))
    }

    /// The `data` of an answer that must not be an error
    pub fn data(&mut self, tool: &str, arguments: Value) -> Value {
        self.ask(tool, arguments).unwrap()["data"].take()
    }

    /// The answer to a message of the protocol
    pub fn request(&mut self, method: &str, params: Value) -> Value {
        self.session.handle_jsonrpc_request(&message(method, params)).unwrap()
    }

    pub fn id_of(&mut self, name: &str) -> String {
        let hits = self.store().locate(name, None, 20).unwrap();
        hits.iter().find(|h| h.node.name == name).unwrap().node.id.clone()
    }

    /// Brings the index up to date, as every tool call does
    pub fn sync(&mut self) -> Value {
        self.ask("capabilities", json!({})).unwrap()["freshness"].take()
    }

    /// The database that the session uses, after bringing it up to date
    pub fn store(&mut self) -> GraphStore {
        self.sync();
        GraphStore::open(&self.root.join(".cartographer/graph.db")).unwrap()
    }

    pub fn git(&self, args: &[&str]) -> String {
        git(&self.root, args)
    }

    pub fn commit(&self, message: &str) -> String {
        commit(&self.root, message)
    }
}

pub fn message(method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })
}

pub fn tool_call(tool: &str, arguments: Value) -> Value {
    message("tools/call", json!({ "name": tool, "arguments": arguments }))
}

pub fn call(session: &mut McpSession, tool: &str, arguments: Value) -> Value {
    session.handle_jsonrpc_request(&tool_call(tool, arguments)).unwrap()
}

pub fn answer(response: &Value) -> Result<Value, String> {
    let result = &response["result"];
    let text = result["content"][0]["text"].as_str().unwrap_or_else(|| panic!("no text in {response}"));
    if result["isError"] == true {
        return Err(text.to_string());
    }
    Ok(serde_json::from_str(text).unwrap_or_else(|e| panic!("{e} in {text}")))
}

pub fn tool_names() -> Vec<String> {
    let list = Project::empty().request("tools/list", json!({}));
    list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
}

/// A concept about the first line of `file`, in a folder without git
pub fn concept<'a>(name: &'a str, summary: &'a str, file: &'a str) -> NewConcept<'a> {
    let evidence = Evidence { source_file: file, line: 1, verified_commit: "NO_GIT", ..Evidence::default() };
    NewConcept { name, summary, evidence, ..NewConcept::default() }
}

/// A new index of `root` that shares nothing with an existing one
pub fn fresh_index(root: &Path) -> GraphStore {
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(root, &mut store, false).unwrap();
    run_adaptive_enrichment(root, &mut store, None).unwrap();
    store
}

pub fn rows(store: &GraphStore, sql: &str) -> BTreeSet<String> {
    let mut stmt = store.conn().prepare(sql).unwrap();
    let found = stmt.query_map([], |r| r.get(0)).unwrap();
    found.collect::<Result<_, _>>().unwrap()
}

/// `src -> dst` for every edge of these kinds
pub fn edges(store: &GraphStore, kinds: &[EdgeKind]) -> BTreeSet<String> {
    let all = store.list_edges().unwrap().into_iter();
    all.filter(|e| kinds.contains(&e.kind)).map(|e| format!("{} -> {}", e.src_id, e.dst_id)).collect()
}

pub fn names(store: &GraphStore, kind: NodeKind) -> BTreeSet<String> {
    store.list_nodes_by_kind(&kind).unwrap().into_iter().map(|n| n.name).collect()
}

pub fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// The codes of what an answer says about itself
pub fn codes(data: &Value) -> Vec<&str> {
    data["reasons"].as_array().unwrap().iter().map(|r| r["code"].as_str().unwrap()).collect()
}

/// The entries of a list that is written by file, as an agent has to read them: with what stands beside `symbols` for
/// all of them, and the id that the instructions tell it to put together.
pub fn listed(list: &Value) -> Vec<Value> {
    let mut entries = Vec::new();
    for group in list.as_array().unwrap_or_else(|| panic!("no list: {list}")) {
        for symbol in group["symbols"].as_array().unwrap_or_else(|| panic!("not by file: {group}")) {
            let mut entry = group.clone();
            let fields = entry.as_object_mut().unwrap();
            fields.remove("symbols");
            fields.extend(symbol.as_object().unwrap().clone());
            let text = |key: &str| entry[key].as_str().unwrap_or_default();
            let (kind, file) = (text("kind"), text("file"));
            let id = match (text("id"), text("scope")) {
                ("", _) if ["file", "ui_surface"].contains(&kind) => format!("{kind}::{file}"),
                ("", _) if ["table", "route", "event", "ticket"].contains(&kind) => format!("{kind}::{}", text("name")),
                ("", "") => format!("{kind}::{file}::{}", text("name")),
                ("", scope) => format!("{kind}::{file}::{scope}::{}", text("name")),
                (id, _) => id.to_string(),
            };
            let location = format!("{file}:{}", entry["line"]);
            entry["node_id"] = id.into();
            entry["location"] = location.into();
            entries.push(entry);
        }
    }
    entries
}

/// How many entries a list has, also of one that is written by file
pub fn entries(list: &Value) -> u64 {
    let items = list.as_array().map_or(&[][..], Vec::as_slice);
    items.iter().map(|item| item.get("symbols").map_or(1, |symbols| symbols.as_array().unwrap().len() as u64)).sum()
}

/// One field of every entry of a list that is written by file
pub fn listed_field(list: &Value, field: &str) -> Vec<String> {
    listed(list).iter().map(|entry| entry[field].as_str().unwrap_or_else(|| panic!("no {field}: {entry}")).to_string()).collect()
}

/// The names in a list of an answer
pub fn column<'a>(data: &'a Value, list: &str, field: &str) -> Vec<&'a str> {
    data[list].as_array().unwrap().iter().filter_map(|entry| entry[field].as_str()).collect()
}

/// The lines that only one side has, marked `-` and `+`
pub fn difference(expected: &BTreeSet<String>, actual: &BTreeSet<String>) -> String {
    let missing = expected.difference(actual).map(|line| format!("- {line}\n"));
    missing.chain(actual.difference(expected).map(|line| format!("+ {line}\n"))).collect()
}

pub fn is_link(edge: &Edge) -> bool {
    matches!(
        edge.kind,
        EdgeKind::Calls | EdgeKind::Imports | EdgeKind::Extends | EdgeKind::Implements | EdgeKind::Tests
    )
}

/// `CALLS src -> dst PROVENANCE confidence` for the links that do not only say what contains what
pub fn links(store: &GraphStore) -> Vec<String> {
    let edges = store.list_edges().unwrap().into_iter().filter(is_link);
    edges
        .map(|e| format!("{} {} -> {} {} {:.2}", e.kind.as_str(), e.src_id, e.dst_id, e.provenance.as_str(), e.confidence))
        .collect()
}

pub fn write(root: &Path, path: &str, text: impl AsRef<[u8]>) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn git(root: &Path, args: &[&str]) -> String {
    let who = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "protocol.file.allow=always",
        "-c",
        "core.autocrlf=false",
    ];
    let out = Command::new("git").args(who).args(args).current_dir(root).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// The hash of a commit with everything in it
pub fn commit(root: &Path, message: &str) -> String {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "--allow-empty", "-m", message]);
    git(root, &["rev-parse", "HEAD"])
}

pub fn canonical(path: &Path) -> PathBuf {
    let path = path.canonicalize().unwrap();
    #[cfg(windows)]
    if let Some(stripped) = path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        if !stripped.starts_with("UNC\\") {
            return PathBuf::from(stripped);
        }
    }
    path
}

/// Asked when the test runs, like [`program`]: `env!` names the folder of the build, which is another one after
/// `target` was copied.
pub fn workspace_root() -> PathBuf {
    canonical(&Path::new(&std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../.."))
}

/// The built `the-cartographer`. Older versions of cargo name it only to the compiler.
pub fn program() -> PathBuf {
    std::env::var_os("CARGO_BIN_EXE_the-cartographer").map_or_else(|| env!("CARGO_BIN_EXE_the-cartographer").into(), PathBuf::from)
}

pub fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            copy_dir(&path, &target);
        } else if !name.starts_with("graph.db") {
            fs::copy(&path, target).unwrap();
        }
    }
}

/// Without a permission for anyone. `None` for root, who reads everything.
#[cfg(unix)]
pub fn lock_file(path: &Path) -> Option<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
    fs::read(path).is_err().then_some(())
}

#[cfg(unix)]
pub fn unlock_file(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap();
}

/// The command line, with nothing of the user's own settings but `env`: exit code, output and errors
pub fn cartographer(root: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String, String) {
    let out = Command::new(program())
        .args(args)
        .current_dir(root)
        .env("CARTOGRAPHER_HOME", root.parent().unwrap().join("home"))
        .envs(env.iter().copied())
        .output()
        .unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr))
}

/// A device with its own home folder, for what depends on more than one project
pub struct Device {
    dir: TempDir,
}

impl Device {
    pub fn new() -> Self {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("home")).unwrap();
        Self { dir }
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        canonical(self.dir.path()).join(rel)
    }

    pub fn home(&self) -> PathBuf {
        self.path("home/.cartographer")
    }

    /// A project of one file with the function `x`
    pub fn project(&self, rel: &str) -> PathBuf {
        let root = self.path(rel);
        write(&root, "x.ts", "export function x() {}\n");
        root
    }

    pub fn session(&self, repo: &Path) -> McpSession {
        McpSession::new(repo.to_path_buf(), false, StorageMode::Local, self.home(), None)
    }

    pub fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut cmd = Command::new(program());
        cmd.args(args)
            .current_dir(cwd)
            .env("HOME", self.path("home"))
            .env("USERPROFILE", self.path("home"))
            .env("CARTOGRAPHER_HOME", self.home())
            .env_remove("CARTOGRAPHER_REPO")
            .env_remove("CARTOGRAPHER_STORAGE")
            .env_remove("CODEGRAPH_HOME")
            .env_remove("CODEGRAPH_REPO")
            .env_remove("CODEGRAPH_STORAGE")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd
    }

    pub fn run(&self, cwd: &Path, args: &[&str]) -> Output {
        self.command(cwd, args).output().unwrap()
    }

    /// The messages that `the-cartographer mcp` answers with
    pub fn mcp(&self, cwd: &Path, args: &[&str], messages: &[Value]) -> Vec<Value> {
        let mut child = self.command(cwd, &[&["mcp"], args].concat()).stdin(Stdio::piped()).spawn().unwrap();
        let input: String = messages.iter().map(|m| format!("{m}\n")).collect();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    /// Where on the device a graph is stored
    pub fn databases(&self) -> Vec<String> {
        fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, found);
                } else if path.ends_with("graph.db") {
                    found.push(path);
                }
            }
        }
        let root = self.path("");
        let mut found = Vec::new();
        walk(&root, &mut found);
        let relative = |p: &PathBuf| p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let mut found: Vec<String> = found.iter().map(relative).collect();
        found.sort();
        found
    }
}

pub fn uri(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let path = path.trim_start_matches("//?/");
    format!("file://{}{path}", if path.starts_with('/') { "" } else { "/" })
}

/// Asks which project is active, or for `repo`
pub fn capabilities(repo: Option<&str>) -> Value {
    tool_call("capabilities", repo.map_or(json!({}), |r| json!({ "repo": r })))
}

pub fn roots_set(roots: &[&Path]) -> Value {
    let roots: Vec<Value> = roots.iter().map(|r| json!({ "uri": uri(r) })).collect();
    message("roots/set", json!({ "roots": roots }))
}

/// The project that a tool call was answered for
pub fn answered_for(response: &Value) -> PathBuf {
    let answer = answer(response).unwrap();
    let root = answer["repo_context"]["repo_root"].as_str();
    PathBuf::from(root.unwrap_or_else(|| panic!("no project in {answer}")))
}

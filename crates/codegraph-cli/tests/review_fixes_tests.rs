//! One test per bug found in the review of the repo resolver, the HTTP servers and the indexer.

use codegraph_cli::mcp::{spawn_ephemeral_mcp_http_server, McpHttpHandle, McpSession};
use codegraph_cli::pipeline::run_adaptive_enrichment;
use codegraph_cli::pr_walkthrough::generate_pr_walkthrough;
use codegraph_cli::server::{spawn_ephemeral_server, ServerConfig, ServerHandle};
use codegraph_cli::setup::{run_setup, HarnessTarget, InstallScope};
use codegraph_cli::workspace::{
    build_repo_identity, ensure_git_info_exclude, find_repo_root, is_too_broad_to_index,
    list_registered_repos, open_repo, RepoRoot, StorageMode,
};
use codegraph_graph::{load_knowledge_manifest, upsert_agent_concept};
use codegraph_parser::index_repository;
use codegraph_store::{EdgeKind, GraphStore, NodeKind};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};
use tempfile::{tempdir, TempDir};

fn write(root: &Path, rel: &str, content: impl AsRef<[u8]>) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn index(root: &Path) -> GraphStore {
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(root, &mut store, false).unwrap();
    run_adaptive_enrichment(root, &mut store, None).unwrap();
    store
}

/// `src -> dst` for every edge of these kinds
fn edges(store: &GraphStore, kinds: &[EdgeKind]) -> BTreeSet<String> {
    let all = store.list_edges().unwrap().into_iter();
    all.filter(|e| kinds.contains(&e.kind)).map(|e| format!("{} -> {}", e.src_id, e.dst_id)).collect()
}

/// A device with its own home folder, for tests that run the real binary.
struct Device {
    dir: TempDir,
}

impl Device {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("home")).unwrap();
        Self { dir }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(rel)
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_codegraph"));
        cmd.args(args)
            .current_dir(cwd)
            .env("HOME", self.path("home"))
            .env("USERPROFILE", self.path("home"))
            .env("CODEGRAPH_HOME", self.path("home/.codegraph"))
            .env_remove("CODEGRAPH_REPO")
            .env_remove("CODEGRAPH_STORAGE")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd
    }

    fn run(&self, cwd: &Path, args: &[&str]) -> Output {
        self.command(cwd, args).output().unwrap()
    }

    /// The messages that `codegraph mcp` answers with
    fn mcp(&self, cwd: &Path, args: &[&str], messages: &[Value]) -> Vec<Value> {
        let mut cmd = self.command(cwd, &[&["mcp"], args].concat());
        let mut child = cmd.stdin(Stdio::piped()).spawn().unwrap();
        let input: String = messages.iter().map(|m| format!("{m}\n")).collect();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn databases(&self) -> Vec<String> {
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
        let mut found: Vec<String> = found
            .iter()
            .map(|p| p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/"))
            .collect();
        found.sort();
        found
    }
}

fn capabilities(repo: Option<&str>) -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
           "params": {"name": "capabilities", "arguments": repo.map_or(json!({}), |r| json!({"repo": r}))}})
}

fn initialize(params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": 9, "method": "initialize", "params": params})
}

fn roots_set(roots: &[&Path]) -> Value {
    let roots: Vec<Value> = roots.iter().map(|r| json!({"uri": uri(r)})).collect();
    json!({"jsonrpc": "2.0", "id": 8, "method": "roots/set", "params": {"roots": roots}})
}

fn uri(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let path = path.trim_start_matches("//?/");
    format!("file://{}{path}", if path.starts_with('/') { "" } else { "/" })
}

/// The project that a tool call was answered for
fn answered_for(answer: &Value) -> &Path {
    let root = answer["result"]["structuredContent"]["repo_context"]["repo_root"].as_str();
    Path::new(root.unwrap_or_else(|| panic!("no project in {answer}")))
}

fn tool_error(answer: &Value) -> &str {
    assert_eq!(answer["result"]["isError"], true, "{answer}");
    answer["result"]["content"][0]["text"].as_str().unwrap()
}

// ---------- One resolver for every entry point ----------

#[test]
fn every_entry_point_uses_the_enclosing_repo() {
    type EntryPoint = dyn Fn(&Device, &Path);
    let entry_points: [&EntryPoint; 6] = [
        &|d, web| drop(d.run(web, &["index"])),
        &|d, web| drop(d.run(&d.path("home"), &["--repo", web.to_str().unwrap(), "index"])),
        &|d, web| drop(d.command(web, &["index"]).env("CODEGRAPH_REPO", web).output()),
        &|d, web| drop(d.mcp(web, &[], &[capabilities(None)])),
        &|d, web| drop(d.mcp(&d.path("home"), &[], &[capabilities(web.to_str())])),
        &|d, web| {
            let mut hook = d.command(web, &["hook", "session-start"]).stdin(Stdio::piped()).spawn().unwrap();
            hook.stdin.take().unwrap().write_all(json!({"cwd": web}).to_string().as_bytes()).unwrap();
            hook.wait().unwrap();
        },
    ];
    for (i, open) in entry_points.iter().enumerate() {
        let device = Device::new();
        let web = device.path("mono/packages/web");
        write(&web, "a.ts", "export function a() {}\n");
        git(&device.path("mono"), &["init", "-q"]);
        open(&device, &web);
        assert_eq!(device.databases(), ["mono/.codegraph/graph.db"], "entry point {i}");
    }
}

#[test]
fn rejected_folders_are_left_untouched() {
    let device = Device::new();
    let home = device.path("home");
    let repo = device.path("repo");
    write(&home, "notes/a.ts", "export function a() {}\n");
    write(&repo, "a.ts", "export function a() {}\n");
    git(&repo, &["init", "-q"]);

    assert!(!device.run(&home, &["index"]).status.success());
    assert!(!device.run(&repo, &["--repo", home.to_str().unwrap(), "index"]).status.success());
    let above_home = device.path("");
    let missing = device.path("typo/deep");
    for wrong in [home.to_str(), above_home.to_str(), missing.to_str(), Some("/"), Some("no-such-project")] {
        for mode in [&[][..], &["--read-only"][..]] {
            let answers = device.mcp(&repo, mode, &[capabilities(wrong)]);
            tool_error(&answers[0]);
        }
    }
    assert_eq!(device.databases(), Vec::<String>::new());
    assert!(!device.path("typo").exists() && !repo.join("no-such-project").exists());
}

#[test]
fn deleted_projects_are_neither_recreated_nor_ambiguous() {
    let device = Device::new();
    let home = device.path("home/.codegraph");
    let (kept, deleted) = (device.path("work/api"), device.path("old/api"));
    for repo in [&kept, &deleted] {
        write(repo, "a.ts", "export function a() {}\n");
        let root = RepoRoot::locate(repo).unwrap();
        open_repo(&build_repo_identity(&root, None, StorageMode::Local, &home), &home).unwrap();
    }
    let elsewhere = device.path("home");
    let error = RepoRoot::from_reference("api", &elsewhere, &home).unwrap_err().to_string();
    assert!(error.contains("ambiguous"), "{error}");

    fs::remove_dir_all(&deleted).unwrap();
    assert_eq!(RepoRoot::from_reference("api", &elsewhere, &home).unwrap().as_path(), kept);
    fs::remove_dir_all(&kept).unwrap();
    assert!(RepoRoot::from_reference("api", &elsewhere, &home).is_err());
    assert!(!kept.exists());
}

#[test]
fn a_leftover_database_does_not_split_a_repo_but_settings_do() {
    let dir = tempdir().unwrap();
    let mono = dir.path().canonicalize().unwrap().join("mono");
    let web = mono.join("packages/web");
    write(&web, ".codegraph/graph.db", "");
    write(&web, "src/a.ts", "");
    git(&mono, &["init", "-q"]);
    assert_eq!(find_repo_root(&web.join("src")), mono);
    write(&web, ".codegraph/config.yaml", "index: {}\n");
    assert_eq!(find_repo_root(&web.join("src")), web);
    assert!(is_too_broad_to_index(Path::new("/")));
}

#[test]
fn later_messages_do_not_outrank_the_clients_roots() {
    let device = Device::new();
    let [a, b, c] = ["a", "b", "c"].map(|name| {
        let repo = device.path(name);
        write(&repo, "x.ts", "export function x() {}\n");
        repo
    });
    let answered = |messages: &[Value]| {
        let answers = device.mcp(&c, &[], messages);
        answered_for(answers.last().unwrap()).to_path_buf()
    };
    assert_eq!(answered(&[capabilities(None)]), c);
    assert_eq!(answered(&[initialize(json!({"rootUri": uri(&b)})), capabilities(None)]), b);
    let late = [roots_set(&[&a]), initialize(json!({"rootUri": uri(&b)})), capabilities(None)];
    assert_eq!(answered(&late), a);
    assert_eq!(answered(&[roots_set(&[&device.path("home"), &a]), capabilities(None)]), a);

    let wrong = device.mcp(&c, &[], &[roots_set(&[&device.path("missing")]), capabilities(None)]);
    assert_eq!(wrong[0]["error"]["code"], -32602);
    assert_eq!(answered_for(&wrong[1]), c);
}

#[test]
fn stdio_clients_are_asked_for_their_roots() {
    let device = Device::new();
    let (a, c) = (device.path("a"), device.path("c"));
    write(&a, "x.ts", "export function x() {}\n");
    write(&c, "x.ts", "export function x() {}\n");
    let answers = device.mcp(
        &c,
        &[],
        &[
            initialize(json!({"capabilities": {"roots": {"listChanged": true}}})),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": "codegraph-roots-1", "result": {"roots": [{"uri": uri(&a)}]}}),
            capabilities(None),
        ],
    );
    assert_eq!(answers.len(), 3);
    assert_eq!(answers[1]["method"], "roots/list");
    assert_eq!(answered_for(&answers[2]), a);

    let silent = [initialize(json!({})), json!({"jsonrpc": "2.0", "method": "notifications/initialized"})];
    assert_eq!(device.mcp(&c, &[], &silent).len(), 1, "a client without roots is not asked");
}

#[test]
fn parallel_first_uses_are_all_registered() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    let repos: Vec<PathBuf> = (0..24).map(|i| dir.path().join(format!("repo{i}"))).collect();
    std::thread::scope(|scope| {
        for repo in &repos {
            write(repo, "a.ts", "export function a() {}\n");
            let home = &home;
            scope.spawn(move || {
                let root = RepoRoot::locate(repo).unwrap();
                let identity = build_repo_identity(&root, None, StorageMode::Local, home);
                open_repo(&identity, home).unwrap();
            });
        }
    });
    assert_eq!(list_registered_repos(&home).len(), repos.len());
}

#[test]
fn the_git_exclude_file_keeps_its_content() {
    let dir = tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    let exclude = dir.path().join(".git/info/exclude");
    fs::write(&exclude, b"caf\xe9.txt").unwrap();
    assert!(ensure_git_info_exclude(dir.path()).unwrap());
    assert!(!ensure_git_info_exclude(dir.path()).unwrap());
    let content = fs::read(&exclude).unwrap();
    assert!(content.starts_with(b"caf\xe9.txt\n#"), "{}", String::from_utf8_lossy(&content));
}

// ---------- HTTP ----------

struct Response {
    status: u16,
    head: String,
    body: Value,
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        let lines = self.head.lines().filter_map(|l| l.split_once(": "));
        lines.into_iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v)
    }
}

fn request(addr: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)], body: &Value) -> Response {
    let body = if body.is_null() { String::new() } else { body.to_string() };
    let mut head = format!("{method} {path} HTTP/1.1\r\nContent-Length: {}\r\n", body.len());
    if !headers.iter().any(|(k, _)| *k == "Host") {
        head.push_str(&format!("Host: {addr}\r\n"));
    }
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.write_all(format!("{head}\r\n{body}").as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    Response {
        status: head.split(' ').nth(1).unwrap().parse().unwrap(),
        head: head.to_string(),
        body: serde_json::from_str(body).unwrap_or(Value::Null),
    }
}

fn mcp_server(device: &Device, repo: &Path) -> McpHttpHandle {
    let home = device.path("home/.codegraph");
    let session = McpSession::new(repo.to_path_buf(), false, StorageMode::Local, home, None);
    spawn_ephemeral_mcp_http_server(session).unwrap()
}

#[test]
fn other_websites_can_not_use_the_servers() {
    let device = Device::new();
    let repo = device.path("repo");
    write(&repo, "a.ts", "export function a() {}\n");
    let explorer = spawn_ephemeral_server(ServerConfig {
        repo_root: repo.clone(),
        db_path: repo.join(".codegraph/graph.db"),
        ui_dist_dir: None,
        watch_interval_ms: 60_000,
    })
    .unwrap();
    let mcp = mcp_server(&device, &repo);

    for (addr, method, path, body) in [
        (mcp.addr, "POST", "/mcp", capabilities(None)),
        (mcp.addr, "OPTIONS", "/mcp", Value::Null),
        (explorer.addr, "GET", "/api/repos", Value::Null),
        (explorer.addr, "GET", "/api/events", Value::Null),
        (explorer.addr, "POST", "/api/reindex", Value::Null),
    ] {
        for foreign in [
            [("Origin", "https://evil.example")].as_slice(),
            &[("Origin", "chrome-extension://localhost")],
            &[("Origin", "null"), ("Content-Type", "text/plain")],
            &[("Host", "evil.example"), ("Origin", "http://evil.example")],
            &[("Host", "evil.example")],
            &[("Sec-Fetch-Site", "cross-site"), ("Sec-Fetch-Mode", "no-cors")],
        ] {
            let answer = request(addr, method, path, foreign, &body);
            assert_eq!(answer.status, 403, "{method} {path} {foreign:?}");
            assert_eq!(answer.header("Access-Control-Allow-Origin"), None);
        }
    }

    let local = [("Origin", "http://localhost:6274")];
    let answer = request(mcp.addr, "POST", "/mcp", &local, &capabilities(None));
    assert_eq!((answer.status, answered_for(&answer.body)), (200, repo.as_path()));
    assert_eq!(answer.header("Access-Control-Allow-Origin"), Some("http://localhost:6274"));
    assert_eq!(request(mcp.addr, "OPTIONS", "/mcp", &local, &Value::Null).status, 204);
    assert_eq!(request(explorer.addr, "GET", "/api/repos", &[], &Value::Null).status, 200);
    explorer.shutdown();
    mcp.shutdown();
}

#[test]
fn requests_name_exactly_one_host() {
    let device = Device::new();
    let repo = device.path("repo");
    write(&repo, "a.ts", "export function a() {}\n");
    let explorer = explorer(&repo);
    let mcp = mcp_server(&device, &repo);
    let status = |addr: SocketAddr, head: &str| {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream.write_all(format!("{head}\r\n\r\n").as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer.split(' ').nth(1).unwrap_or_default().to_string()
    };
    for (addr, target, ok) in [(explorer.addr, "GET /api/repos", "200"), (mcp.addr, "OPTIONS /mcp", "204")] {
        for (rest, expected) in [
            (" HTTP/1.1\r\nHost: localhost", ok),
            (" HTTP/1.0", ok),
            (" HTTP/1.1", "400"),
            (" HTTP/1.1\r\nHost: localhost\r\nHost: evil.example", "400"),
            (" HTTP/1.1\r\nHost: evil.example\r\nHost: localhost", "400"),
            (" HTTP/1.0\r\nHost: evil.example", "403"),
            ("", "400"),
        ] {
            assert_eq!(status(addr, &format!("{target}{rest}")), expected, "{target}{rest}");
        }
    }
    explorer.shutdown();
    mcp.shutdown();
}

#[test]
fn http_clients_do_not_change_each_others_project() {
    let device = Device::new();
    let [a, b, c] = ["a", "b", "c"].map(|name| {
        let repo = device.path(name);
        write(&repo, "x.ts", "export function x() {}\n");
        repo
    });
    let server = mcp_server(&device, &c);
    let post = |session: Option<&str>, message: &Value| {
        let headers: Vec<_> = session.iter().map(|id| ("Mcp-Session-Id", *id)).collect();
        request(server.addr, "POST", "/mcp", &headers, message)
    };
    let connect = || {
        let answer = post(None, &initialize(json!({})));
        answer.header("Mcp-Session-Id").expect("a session id").to_string()
    };
    let (first, second) = (connect(), connect());
    assert_ne!(first, second);
    assert_eq!(post(Some(&first), &roots_set(&[&a])).status, 200);
    assert_eq!(post(Some(&second), &roots_set(&[&b])).status, 200);
    let project = |session: Option<&str>| answered_for(&post(session, &capabilities(None)).body).to_path_buf();
    assert_eq!(project(Some(&first)), a);
    assert_eq!(project(Some(&second)), b);
    assert_eq!(project(None), c);

    for message in [
        roots_set(&[&a]),
        json!([roots_set(&[&a])]),
        json!([capabilities(None), roots_set(&[&a])]),
        json!([initialize(json!({})), roots_set(&[&a])]),
    ] {
        let answer = post(None, &message);
        assert_eq!(answer.status, 400, "{message}");
        assert_eq!(answer.header("Mcp-Session-Id"), None);
    }
    assert_eq!(post(Some(&second), &json!([roots_set(&[&c])])).status, 200);
    assert_eq!(project(Some(&second)), c);
    assert_eq!(project(None), c);
    let end = request(server.addr, "DELETE", "/mcp", &[("Mcp-Session-Id", &first)], &Value::Null);
    assert_eq!(end.status, 204);
    assert_eq!(post(Some(&first), &capabilities(None)).status, 404);
    server.shutdown();
}

#[test]
fn json_rpc_batches_and_invalid_messages_are_answered_by_the_book() {
    let device = Device::new();
    let repo = device.path("repo");
    write(&repo, "a.ts", "export function a() {}\n");
    let server = mcp_server(&device, &repo);
    let ping = json!({"jsonrpc": "2.0", "id": 4, "method": "tools/list"});
    let note = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let messages = [json!([ping, note, 1]), json!([]), json!("text"), json!([note]), note.clone()];

    let over_stdio = device.mcp(&repo, &[], &messages);
    let over_http: Vec<Response> =
        messages.iter().map(|m| request(server.addr, "POST", "/mcp", &[], m)).collect();
    assert_eq!(over_http.iter().map(|r| r.status).collect::<Vec<_>>(), [200, 200, 200, 202, 202]);
    assert_eq!(over_stdio, over_http.into_iter().map(|r| r.body).filter(|b| !b.is_null()).collect::<Vec<_>>());

    assert_eq!(over_stdio[0][0]["id"], 4);
    assert_eq!(over_stdio[0][1]["error"]["code"], -32600);
    assert_eq!(over_stdio[0].as_array().unwrap().len(), 2);
    assert_eq!(over_stdio[1]["error"]["code"], -32600);
    assert_eq!(over_stdio[2]["error"]["code"], -32600);
    server.shutdown();
}

#[test]
fn source_files_below_catch_all_folders_can_be_opened() {
    let dir = tempdir().unwrap();
    let file = "app/api/[...slug]/route.ts";
    write(dir.path(), file, "export function GET() {}\n");
    write(dir.path(), "../outside.ts", "secret\n");
    let server = spawn_ephemeral_server(ServerConfig {
        repo_root: dir.path().to_path_buf(),
        db_path: dir.path().join(".codegraph/graph.db"),
        ui_dist_dir: None,
        watch_interval_ms: 60_000,
    })
    .unwrap();
    let get = |path: &str| request(server.addr, "GET", &format!("/api/file?path={path}"), &[], &Value::Null);
    assert_eq!(get(file).body["total_lines"], 1);
    assert_eq!(get("app/../../outside.ts").status, 400);
    server.shutdown();
    fs::remove_file(dir.path().join("../outside.ts")).unwrap();
}

fn explorer(repo: &Path) -> ServerHandle {
    spawn_ephemeral_server(ServerConfig {
        repo_root: repo.to_path_buf(),
        db_path: repo.join(".codegraph/graph.db"),
        ui_dist_dir: None,
        watch_interval_ms: 250,
    })
    .unwrap()
}

fn wait_for(what: &str, is_done: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_explorer_never_answers_for_another_project() {
    let device = Device::new();
    let repo = device.path("a");
    write(&repo, "x.ts", "export function x() {}\n");
    let server = explorer(&repo);
    let note = json!({"target_id": "x", "body": "hi"});
    for path in ["/api/annotations?repo=deadbeef", "/api/annotations?repo=a"] {
        assert_eq!(request(server.addr, "POST", path, &[], &note).status, 404, "{path}");
    }
    assert!(!repo.join(".codegraph/annotations.yaml").exists());
    server.shutdown();
}

#[test]
fn the_explorer_shows_what_other_processes_indexed() {
    let device = Device::new();
    let repo = device.path("repo");
    write(&repo, "a.ts", "export function first() {}\n");
    assert!(device.run(&repo, &["index"]).status.success());
    // Its own watcher is too slow to be the one that finds the change
    let server = spawn_ephemeral_server(ServerConfig {
        repo_root: repo.clone(),
        db_path: repo.join(".codegraph/graph.db"),
        ui_dist_dir: None,
        watch_interval_ms: 60_000,
    })
    .unwrap();
    let shows = |name: &str| {
        request(server.addr, "GET", "/api/graph", &[], &Value::Null).body.to_string().contains(name)
    };
    assert!(shows("first") && !shows("second"));
    write(&repo, "a.ts", "export function first() {}\nexport function second() {}\n");
    assert!(device.run(&repo, &["locate", "second"]).status.success());
    assert!(shows("second"));
    server.shutdown();

    let server = explorer(&repo);
    std::thread::sleep(Duration::from_millis(600));
    let revision = server.revision();
    write(&repo, "a.ts", "export function third() {}\n");
    assert!(device.run(&repo, &["locate", "third"]).status.success());
    wait_for("the event for a change that the CLI indexed", || server.revision() > revision);
    server.shutdown();
}

#[test]
fn the_explorer_does_not_bring_a_deleted_project_back() {
    let device = Device::new();
    let repo = device.path("repo");
    write(&repo, "a.ts", "export function a() {}\n");
    let server = explorer(&repo);
    wait_for("the first index", || repo.join(".codegraph/graph.db").exists());
    // The watcher can be writing at this very moment
    wait_for("the deletion", || fs::remove_dir_all(&repo).is_ok() || !repo.exists());
    std::thread::sleep(Duration::from_millis(100));
    let _ = fs::remove_dir_all(&repo);
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(request(server.addr, "GET", "/api/stats", &[], &Value::Null).status, 404);
    assert!(!repo.exists());
    server.shutdown();
}

#[test]
fn a_long_first_index_does_not_block_other_clients() {
    let device = Device::new();
    let (big, small) = (device.path("big"), device.path("small"));
    write(&small, "x.ts", "export function x() {}\n");
    for i in 0..1500 {
        write(&big, &format!("f{i}.ts"), format!("export function f{i}() {{ return g{i}(); }}\nfunction g{i}() {{}}\n"));
    }
    let server = mcp_server(&device, &small);
    let call = |repo: &Path| request(server.addr, "POST", "/mcp", &[], &capabilities(repo.to_str()));
    std::thread::scope(|scope| {
        let first_index = scope.spawn(|| call(&big));
        wait_for("the big index to start", || big.join(".codegraph/graph.db").exists());
        assert_eq!(request(server.addr, "GET", "/mcp/health", &[], &Value::Null).status, 200);
        assert_eq!(answered_for(&call(&small).body), small);
        assert!(!first_index.is_finished(), "too fast to tell; index more files");
        assert_eq!(answered_for(&first_index.join().unwrap().body), big);
    });
    server.shutdown();
}

#[test]
fn a_wrong_default_repo_does_not_stop_the_server() {
    let device = Device::new();
    let repo = device.path("repo");
    write(&repo, "x.ts", "export function x() {}\n");
    let missing = device.path("missing");
    let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
    let messages = [ping, capabilities(None), roots_set(&[&repo]), capabilities(None)];
    for wrong in [missing.to_str().unwrap(), device.path("home").to_str().unwrap()] {
        let answers = device.mcp(&repo, &["--repo", wrong], &messages);
        assert_eq!(answers[0]["result"], json!({}));
        tool_error(&answers[1]);
        assert_eq!(answered_for(&answers[3]), repo);
    }
}

#[test]
fn a_home_folder_in_git_does_not_swallow_the_folders_below_it() {
    let device = Device::new();
    let downloads = device.path("home/Downloads");
    write(&device.path("home"), "secret.ts", "export function secret() {}\n");
    write(&downloads, "x.ts", "export function x() {}\n");
    git(&device.path("home"), &["init", "-q"]);
    let answers = device.mcp(&downloads, &[], &[capabilities(None), capabilities(device.path("home").to_str())]);
    assert_eq!(answered_for(&answers[0]), downloads);
    tool_error(&answers[1]);
    assert_eq!(device.databases(), ["home/Downloads/.codegraph/graph.db"]);
}

#[test]
fn a_damaged_or_unreadable_registry_is_not_lost() {
    let device = Device::new();
    let home = device.path("home/.codegraph");
    let repo = device.path("repo");
    write(&repo, "x.ts", "export function x() {}\n");
    write(&home, "registry.json", r#"{"version":1,"repos":{"a":{"repo_id":"a","repo_root":"/x"}}}"#);
    device.run(&repo, &["index"]);
    assert_eq!(list_registered_repos(&home).len(), 2, "an entry with missing fields stays");

    write(&home, "registry.json", "{ damaged");
    device.run(&repo, &["index"]);
    assert_eq!(list_registered_repos(&home).len(), 1);
    assert_eq!(fs::read_to_string(home.join("registry.json.bak")).unwrap(), "{ damaged");
}

#[cfg(unix)]
#[test]
fn a_lock_file_of_another_user_is_enough() {
    use std::os::unix::fs::PermissionsExt;
    let device = Device::new();
    let home = device.path("home/.codegraph");
    write(&home, "registry.json.lock", "");
    fs::set_permissions(home.join("registry.json.lock"), fs::Permissions::from_mode(0o444)).unwrap();
    let repo = device.path("repo");
    write(&repo, "x.ts", "export function x() {}\n");
    assert!(device.run(&repo, &["index"]).status.success());
    assert_eq!(list_registered_repos(&home).len(), 1);
}

#[test]
fn an_explicit_repo_outranks_the_environment() {
    let device = Device::new();
    let [a, b] = ["a", "b"].map(|name| {
        let repo = device.path(name);
        write(&repo, "x.ts", "export function x() {}\n");
        repo
    });
    let run = |args: &[&str]| device.command(&a, args).env("CODEGRAPH_REPO", &b).output().unwrap();
    run(&["--repo", ".", "index"]);
    assert_eq!(device.databases(), ["a/.codegraph/graph.db"]);
    run(&["index"]);
    assert_eq!(device.databases(), ["a/.codegraph/graph.db", "b/.codegraph/graph.db"]);
}

// ---------- Indexing ----------

const CODE_EDGES: &[EdgeKind] = &[EdgeKind::Calls, EdgeKind::Imports];

#[test]
fn an_interrupted_index_is_completed_by_the_next_one() {
    let device = Device::new();
    let repo = device.path("repo");
    let n = 1200;
    for i in 0..n {
        let next = (i + 1) % n;
        write(&repo, &format!("f{i}.ts"), format!(
            "import {{ g{next} }} from './f{next}';\nexport function g{i}() {{ return g{next}(); }}\n"
        ));
    }
    let expected = edges(&index(&repo), CODE_EDGES);
    assert_eq!(expected.len(), 2 * n);

    let db = repo.join(".codegraph/graph.db");
    for delay_ms in [20, 60, 120, 200] {
        let _ = fs::remove_dir_all(repo.join(".codegraph"));
        let mut first = device.command(&repo, &["index", "--no-git"]).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(delay_ms));
        first.kill().unwrap();
        first.wait().unwrap();
        let saved = if db.exists() { GraphStore::open(&db).unwrap().list_files().unwrap().len() } else { 0 };

        assert!(device.run(&repo, &["index", "--no-git"]).status.success());
        let store = GraphStore::open(&db).unwrap();
        assert_eq!(edges(&store, CODE_EDGES), expected, "killed after {delay_ms} ms with {saved} files");
        assert_eq!(store.stale_cross_file_edges().unwrap(), None);
    }
    // Timing decides where the process stops, so the state in between is also tested directly
    let mut store = GraphStore::open(&db).unwrap();
    let file = store.get_file("f1.ts").unwrap().unwrap();
    let nodes = store.list_nodes_in_file("f1.ts").unwrap();
    store.replace_file_graph(&file, &nodes, &[]).unwrap();
    let token = store.stale_cross_file_edges().unwrap().unwrap();
    assert!(store.replace_cross_file_edges(&token, &[]).unwrap());
    store.replace_file_graph(&file, &nodes, &[]).unwrap();
    index_repository(&repo, &mut store, false).unwrap();
    assert_eq!(edges(&store, CODE_EDGES), expected);
}

#[test]
fn an_upgrade_parses_unchanged_files_again() {
    let dir = tempdir().unwrap();
    write(dir.path(), "cart.h", "namespace shop {\nclass Cart {\npublic:\n  int total() { return 1; }\n};\n}\n");
    let mut store = index(dir.path());
    let symbols = |store: &GraphStore| -> BTreeSet<String> {
        store.list_nodes().unwrap().into_iter().map(|n| n.id).collect()
    };
    let expected = symbols(&store);
    assert_eq!(store.list_nodes_by_kind(&NodeKind::Class).unwrap().len(), 1);

    // What an older version made of the same, unchanged file
    let mut file = store.get_file("cart.h").unwrap().unwrap();
    file.lang = "c".into();
    store.replace_file_graph(&file, &[], &[]).unwrap();
    store.set_meta("extraction_rules", "3").unwrap();
    index_repository(dir.path(), &mut store, false).unwrap();
    assert_eq!(symbols(&store), expected);
    assert_eq!(store.get_file("cart.h").unwrap().unwrap().lang, "cpp");
}

#[test]
fn legacy_encodings_are_indexed_and_binaries_are_not() {
    let dir = tempdir().unwrap();
    write(dir.path(), "latin1.py", b"# caf\xe9\ndef total():\n    return 1\n");
    let utf16: Vec<u8> = "\u{feff}export function wide() {}\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    write(dir.path(), "utf16.ts", utf16);
    write(dir.path(), "clip.ts", b"\x47\x40\x00\x10function fake() {}");
    let store = index(dir.path());
    let names: BTreeSet<String> = store.list_nodes().unwrap().into_iter().map(|n| n.name).collect();
    assert!(names.contains("total") && names.contains("wide"), "{names:?}");
    assert!(!names.contains("fake"), "{names:?}");
}

#[test]
fn a_walkthrough_reads_both_sides_in_the_same_language() {
    let dir = tempdir().unwrap();
    let header = "namespace shop {\nclass Cart {\npublic:\n  int total() { return add(1); }\n  int add(int x) { return x; }\n};\n}\n";
    // The project is a folder inside a larger git repo
    let project = dir.path().join("libs/cart");
    write(&project, "cart.h", header);
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "a"]);
    write(&project, "cart.h", format!("{header}// a comment\n"));
    let walkthrough = generate_pr_walkthrough(&project, &index(&project), "HEAD").unwrap();
    assert_eq!(walkthrough.changed_files, ["cart.h"]);
    let diff = serde_json::to_value(&walkthrough).unwrap()["structural_diff"].clone();
    assert_eq!((&diff["added_edges"], &diff["removed_edges"]), (&json!([]), &json!([])));
}

// ---------- Extraction ----------

#[test]
fn similar_concept_names_do_not_overwrite_each_other() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.ts", "export function a() {}\n");
    let mut store = index(dir.path());
    let mut save = |name: &str, summary: &str| {
        upsert_agent_concept(dir.path(), &mut store, None, None, name, summary, None, "a.ts", 1, "NO_GIT", None).unwrap().id
    };
    let names = [
        "C", "C++", "C#", "🚀 launch", "🔥 launch", "Order: create", "Order create", "🔥", "Rate Limit", "rate-limit",
    ];
    let ids: BTreeSet<String> = names.iter().map(|n| save(n, "first")).collect();
    assert_eq!(ids.len(), names.len(), "{ids:?}");
    assert_eq!(save("C++", "second"), save("C++", "third"));
    assert_eq!(save("C", "x"), "concept::c");
    assert_eq!(load_knowledge_manifest(dir.path()).unwrap().concepts.len(), names.len());

    // An id from an older version stays
    let path = dir.path().join(".codegraph/knowledge.yaml");
    let old = fs::read_to_string(&path).unwrap().replace(&save("Order: create", "x"), "concept::old-id");
    fs::write(&path, old).unwrap();
    assert_eq!(save("Order: create", "y"), "concept::old-id");
}

#[test]
fn decorators_lead_to_their_function() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.py", r#"
@app.get(
    "/multi/{id}",
    response_model=dict,  # a ) in a comment
)
def multi(id): return {}

@app.get("/stacked")
@requires_auth
# why this is here
@cached(ttl=5)
def stacked(): return {}

def factory():
    @app.get("/nested")
    def nested(): return {}
    return nested
"#);
    write(dir.path(), "B.cs", "class B {\n  [Authorize]\n  [HttpGet(\"/cs\")]\n  [Produces(\"text/plain\")]\n  public string Cs() { return \"\"; }\n}\n");
    write(dir.path(), "C.java", "class C {\n  @Auth\n  @GetMapping(\"/java\")\n  @Cached\n  public String java() { return \"\"; }\n}\n");
    let found = edges(&index(dir.path()), &[EdgeKind::ExposesRoute]);
    for (handler, route) in [
        ("a.py::multi", "GET /multi/{id}"),
        ("a.py::stacked", "GET /stacked"),
        ("nested", "GET /nested"),
        ("Cs", "GET /cs"),
        ("java", "GET /java"),
    ] {
        assert!(
            found.iter().any(|e| e.ends_with(&format!("{handler} -> route::{route}"))),
            "{handler} for {route} in {found:#?}"
        );
    }
}

#[test]
fn next_js_routes_are_found_wherever_the_router_finds_them() {
    let dir = tempdir().unwrap();
    for (file, source) in [
        ("app/webhooks/stripe/route.ts", "export async function POST() {}\n"),
        ("app/api/docs/[[...slug]]/route.ts", "export function GET() {}\n"),
        ("apps/web/src/app/(shop)/@modal/cart/route.ts", "export const PUT = withAuth(async () => 1);\n"),
        ("app/api/auth/route.ts", "import { h } from './h';\nexport { h as GET, h as POST };\n"),
        ("app/api/v5/route.ts", "export const { GET, POST } = handlers;\n"),
        ("app/api/private/route.ts", "function DELETE() {}\nexport function helper() {}\n"),
        ("app/_lib/route.ts", "export function GET() {}\n"),
        ("src/route.ts", "export function GET() {}\n"),
        ("ui.ts", "export function load() {\n  fetch('/api/docs');\n  fetch('/api/docs/a/b');\n  fetch('/webhooks/stripe', { method: 'POST' });\n}\n"),
    ] {
        write(dir.path(), file, source);
    }
    let store = index(dir.path());
    let served: BTreeSet<String> = store
        .list_nodes_by_kind(&NodeKind::Route)
        .unwrap()
        .into_iter()
        .map(|n| n.name)
        .collect();
    let expected = [
        "GET /api/auth", "GET /api/docs/*slug?", "GET /api/v5", "POST /api/auth", "POST /api/v5",
        "POST /webhooks/stripe", "PUT /cart",
    ];
    assert_eq!(served, expected.map(String::from).into());
    let calls = store.list_edges_by_kind(&EdgeKind::CallsRoute).unwrap();
    let docs = calls.iter().filter(|e| e.dst_id == "route::GET /api/docs/*slug?").count();
    assert_eq!((calls.len(), docs), (3, 2));
}

#[test]
fn nest_js_and_pages_api_routes_lead_to_their_handlers() {
    let dir = tempdir().unwrap();
    for (file, source) in [
        ("src/orders.controller.ts", "import { Controller, Get, Post } from '@nestjs/common';\n\
            @Controller('orders')\nexport class OrdersController {\n\
            constructor(private readonly db: Db) {}\n\
            @Get(':id')\n  @UseGuards(Auth)\n  findOne() { return 1; }\n\
            @Post()\n  create() { return 2; }\n}\n"),
        ("src/users.controller.ts", "import { Controller, Post } from '@nestjs/common';\n\
            @Controller('users')\nexport class UsersController {\n  @Post()\n  create() {}\n}\n"),
        ("pages/api/carts/[id].ts", "async function handler(req, res) {}\nexport default withAuth(handler);\n"),
        ("pages/api/health.ts", "export default (req, res) => res.json({});\n"),
        ("pages/api/health.test.ts", "export default function t() {}\n"),
        ("ui.ts", "export function load() {\n  fetch('/orders/12');\n  fetch('/api/carts/7', { method: 'DELETE' });\n}\n"),
    ] {
        write(dir.path(), file, source);
    }
    let store = index(dir.path());
    let expected = [
        "file::pages/api/health.ts -> route::ANY /api/health",
        "function::pages/api/carts/[id].ts::handler -> route::ANY /api/carts/:id",
        "method::src/orders.controller.ts::OrdersController::create -> route::POST /orders",
        "method::src/orders.controller.ts::OrdersController::findOne -> route::GET /orders/:id",
        "method::src/users.controller.ts::UsersController::create -> route::POST /users",
    ];
    assert_eq!(edges(&store, &[EdgeKind::ExposesRoute]), expected.map(String::from).into());
    let calls = edges(&store, &[EdgeKind::CallsRoute]);
    assert!(calls.iter().any(|e| e.ends_with("route::GET /orders/:id")), "{calls:?}");
    assert!(calls.iter().any(|e| e.ends_with("route::ANY /api/carts/:id")), "{calls:?}");
}

#[test]
fn truncate_writes_the_table() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.ts", "export function reset() { return db.query('TRUNCATE TABLE orders, carts'); }\n");
    let written = edges(&index(dir.path()), &[EdgeKind::WritesTable]);
    assert_eq!(written.len(), 2, "{written:?}");
}

#[test]
fn global_setup_ignores_the_editor_settings_of_a_repo() {
    let dir = tempdir().unwrap();
    let (home, repo) = (dir.path().join("home"), dir.path().join("repo"));
    fs::create_dir_all(home.join(".cursor")).unwrap();
    fs::create_dir_all(repo.join(".vscode")).unwrap();
    let configured = |scope| -> BTreeSet<String> {
        let report = run_setup(HarnessTarget::Auto, scope, &repo, Some(&home), "codegraph", true).unwrap();
        report.actions.into_iter().map(|a| a.harness).collect()
    };
    assert_eq!(configured(InstallScope::Global), ["cursor".to_string()].into());
    fs::remove_dir(home.join(".cursor")).unwrap();
    run_setup(HarnessTarget::Auto, InstallScope::Global, &repo, Some(&home), "codegraph", false).unwrap();
    assert!(!repo.join(".codegraph").exists(), "a global setup makes no folder a project");
    assert!(configured(InstallScope::Project).contains("vscode"));
}

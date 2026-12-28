//! The server of the Explorer: its HTTP API, its live updates and the UI that it serves.

use crate::support::*;
use cartographer_cli::http::ServerHandle;
use cartographer_cli::pipeline::run_adaptive_enrichment;
use cartographer_cli::server::{spawn_ephemeral_server, ServerConfig};
use cartographer_parser::index_repository;
use cartographer_store::GraphStore;
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

/// The server of the Explorer, which looks for edits every `watch_interval_ms`
pub fn explorer(repo: &Path, watch_interval_ms: u64) -> ServerHandle {
    let config = ServerConfig {
        repo_root: repo.to_path_buf(),
        db_path: repo.join(".cartographer/graph.db"),
        ui_dist_dir: None,
        watch_interval_ms,
    };
    spawn_ephemeral_server(config).unwrap()
}

/// For a project whose index is up to date, with a watcher that stays out of the way
pub fn serve(project: &mut Project) -> ServerHandle {
    project.sync();
    explorer(&project.root, 60_000)
}

pub struct Response {
    pub status: u16,
    pub head: String,
    pub text: String,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut lines = self.head.lines().filter_map(|l| l.split_once(": "));
        lines.find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v)
    }

    /// `null` for a body that is no JSON
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::Null)
    }
}

/// Sends `head` as it is, and reads until the server ends the connection
pub fn exchange(addr: SocketAddr, request: &str) -> Response {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).expect("the server ends the connection without a reset");
    let answer = String::from_utf8_lossy(&answer).into_owned();
    let (head, text) = answer.split_once("\r\n\r\n").unwrap_or_else(|| panic!("{request:.200}: {answer:?}"));
    Response { status: head.split(' ').nth(1).unwrap().parse().unwrap(), head: head.to_string(), text: text.to_string() }
}

/// With a `Host` header, unless `headers` has one
pub fn send(addr: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Response {
    let mut head = format!("{method} {path} HTTP/1.1\r\nContent-Length: {}\r\n", body.len());
    if !headers.iter().any(|(name, _)| *name == "Host") {
        head += &format!("Host: {addr}\r\n");
    }
    for (name, value) in headers {
        head += &format!("{name}: {value}\r\n");
    }
    exchange(addr, &format!("{head}\r\n{body}"))
}

pub fn get(server: &ServerHandle, path: &str) -> Response {
    send(server.addr, "GET", path, &[], "")
}

/// Status and body
pub fn request(server: &ServerHandle, method: &str, path: &str, body: &str) -> (u16, String) {
    let answer = send(server.addr, method, path, &[], body);
    (answer.status, answer.text)
}

pub fn wait_for(what: &str, is_done: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(start.elapsed() < Duration::from_secs(60), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

const PATHS: [&str; 22] = [
    "stats", "repos", "arch", "graph", "snapshots", "diff", "git-refs", "git-diff", "sequence", "data-erd", "module", "capabilities", "product",
    "trace-ux", "ticket", "design-drift", "feature-coverage", "ego", "knowledge", "locate", "impact", "trace",
];

#[test]
fn garbage_parameters_get_an_answer_in_json() {
    let mut project = Project::fixture("product-demo");
    let server = serve(&mut project);
    let queries = [
        "", "?", "?&&==&", "?q=%zz&base=%&id=%f", "?q=%00&id=%00&target=%00&entry=%00&base=%00", "?q=x&id=x&target=x&entry=x&base=--output=/tmp/x",
        "?q=saveOrderRecord&target=saveOrderRecord&entry=saveOrderRecord&id=function::api/orders.ts::saveOrderRecord&depth=-5&limit=-1",
        "?q=saveOrderRecord&target=saveOrderRecord&entry=saveOrderRecord&id=saveOrderRecord&depth=99999999999999999999&limit=0",
        "?q=%27%3B%20DROP%20TABLE%20nodes&kind=%F0%9F%98%80",
    ];
    for path in PATHS.iter().chain(&["health", "file", "annotations", "nothing"]) {
        for query in queries {
            let (status, body) = request(&server, "GET", &format!("/api/{path}{query}"), "");
            assert!([200, 400, 404].contains(&status), "{path}{query}: {status}");
            let body: Value = serde_json::from_str(&body).unwrap_or_else(|e| panic!("{path}{query}: {e}: {body:.200}"));
            assert_eq!(status != 200, body["error"].is_string(), "{path}{query}: {status} {body}");
        }
    }
    for path in ["annotations", "product/link", "knowledge/review"] {
        for body in ["", "{", "null", "[]", "{}", "{\"target_id\":5,\"body\":[]}", "\"\\ud800\""] {
            assert_eq!(request(&server, "POST", &format!("/api/{path}"), body).0, 400, "{path} {body}");
        }
    }
    assert_eq!(request(&server, "DELETE", "/api/annotations", "").0, 404);
    assert!(rows(&project.store(), "SELECT id FROM annotations").is_empty());
    assert_eq!(request(&server, "GET", "/api/stats", "").0, 200);
    server.shutdown();
}

#[test]
fn files_outside_of_the_project_are_not_served() {
    let mut project = Project::new(&[("src/a.ts", "export function inside() {}\n")]);
    let outside = project.root.parent().unwrap().join("secret.ts");
    std::fs::write(&outside, "export const SECRET = 1;\n").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, project.root.join("src/link.ts")).unwrap();
    let server = serve(&mut project);
    let absolute = outside.display().to_string();
    let paths = [
        "../secret.ts", "src/../../secret.ts", "..%2Fsecret.ts", "%2e%2e/secret.ts", "..%5Csecret.ts", "src/link.ts", "./../secret.ts", "src//../../secret.ts",
        absolute.as_str(), "/etc/passwd", "~/secret.ts", "%00../secret.ts", "",
    ];
    for path in paths {
        for url in [format!("/api/file?path={path}"), format!("/{path}"), format!("/assets/{path}")] {
            let (_, body) = request(&server, "GET", &url, "");
            assert!(!body.contains("SECRET") && !body.contains("root:"), "{url}: {body:.200}");
        }
        assert_ne!(request(&server, "GET", &format!("/api/file?path={path}"), "").0, 200, "{path}");
    }
    let (status, body) = request(&server, "GET", "/api/file?path=src/a.ts&start=0&end=99999999999", "");
    assert!(status == 200 && body.contains("inside"), "{status} {body}");
    server.shutdown();
}

#[test]
fn a_note_is_saved_over_http() {
    let mut project = Project::new(&[("a.ts", "export function run() {}\n")]);
    let server = serve(&mut project);
    let note = json!({ "target_id": "run", "body": "Called at night", "kind": "adr", "author": "me" });
    let (status, answer) = request(&server, "POST", "/api/annotations", &note.to_string());
    let answer: Value = serde_json::from_str(&answer).unwrap();
    let saved = &answer["saved"];
    assert_eq!((status, &answer["total"], &saved["target_id"]), (201, &json!(1), &json!("function::a.ts::run")), "{answer}");
    assert_eq!((&saved["body"], &saved["kind"], &saved["author"]), (&note["body"], &note["kind"], &note["author"]), "{answer}");
    let (status, listed) = request(&server, "GET", "/api/annotations?target_id=function::a.ts::run", "");
    assert_eq!((status, serde_json::from_str::<Value>(&listed).unwrap()[0]["id"].clone()), (200, saved["id"].clone()), "{listed}");
    assert!(std::fs::read_to_string(project.root.join(".cartographer/annotations.yaml")).unwrap().contains("Called at night"));

    for refused in [json!({ "target_id": "rnu", "body": "lost" }), json!({ "target_id": "run" }), json!({ "body": "lost" })] {
        let (status, answer) = request(&server, "POST", "/api/annotations", &refused.to_string());
        assert!((400..500).contains(&status) && answer.contains("error"), "{refused}: {status} {answer}");
    }
    server.shutdown();
    assert_eq!(rows(&project.store(), "SELECT body FROM annotations").len(), 1);
}

#[test]
fn source_files_below_catch_all_folders_can_be_opened() {
    let file = "app/api/[...slug]/route.ts";
    let mut project = Project::new(&[(file, "export function GET() {}\n"), ("../outside.ts", "secret\n")]);
    let server = serve(&mut project);
    let get = |path: &str| get(&server, &format!("/api/file?path={path}"));
    assert_eq!(get(file).json()["total_lines"], 1);
    assert_eq!(get("app/../../outside.ts").status, 400);
    server.shutdown();
}

#[test]
fn the_explorer_never_answers_for_another_project() {
    let device = Device::new();
    let repo = device.project("a");
    let server = explorer(&repo, 250);
    let note = json!({"target_id": "x", "body": "hi"});
    for path in ["/api/annotations?repo=deadbeef", "/api/annotations?repo=a"] {
        assert_eq!(request(&server, "POST", path, &note.to_string()).0, 404, "{path}");
    }
    assert!(!repo.join(".cartographer/annotations.yaml").exists());
    server.shutdown();
}

#[test]
fn the_explorer_shows_what_other_processes_indexed() {
    let device = Device::new();
    let repo = device.path("repo");
    write(&repo, "a.ts", "export function first() {}\n");
    assert!(device.run(&repo, &["index"]).status.success());
    // Its own watcher is too slow to be the one that finds the change
    let server = explorer(&repo, 60_000);
    let shows = |name: &str| get(&server, "/api/graph").text.contains(name);
    assert!(shows("first") && !shows("second"));
    write(&repo, "a.ts", "export function first() {}\nexport function second() {}\n");
    assert!(device.run(&repo, &["locate", "second"]).status.success());
    assert!(shows("second"));
    server.shutdown();

    let server = explorer(&repo, 250);
    let revision = || get(&server, "/api/stats").json()["revision"].as_u64().unwrap();
    let before = revision();
    write(&repo, "a.ts", "export function third() {}\n");
    assert!(device.run(&repo, &["locate", "third"]).status.success());
    wait_for("the event for a change that the CLI indexed", || revision() > before);
    server.shutdown();
}

#[test]
fn the_explorer_does_not_bring_a_deleted_project_back() {
    let device = Device::new();
    let repo = device.project("repo");
    let server = explorer(&repo, 250);
    wait_for("the first index", || repo.join(".cartographer/graph.db").exists());
    // Only the refresh that was under way when the project went can still write to it, however long it takes
    let is_back_after = || {
        wait_for("the deletion", || fs::remove_dir_all(&repo).is_ok() || !repo.exists());
        std::thread::sleep(Duration::from_millis(700));
        repo.exists()
    };
    assert!(!(is_back_after() && is_back_after()));
    wait_for("the last deletion", || fs::remove_dir_all(&repo).is_ok() || !repo.exists());
    assert_eq!(get(&server, "/api/stats").status, 404);
    assert!(!repo.exists());
    server.shutdown();
}

/// This repository's own crates, with everything the API can say about them
#[test]
fn every_part_of_the_api_answers_for_a_larger_project() {
    let crates = workspace_root().join("crates");
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("crates.db");
    let mut store = GraphStore::open(&db_path).unwrap();
    index_repository(&crates, &mut store, false).unwrap();
    run_adaptive_enrichment(&crates, &mut store, None).unwrap();
    drop(store);
    let server = spawn_ephemeral_server(ServerConfig { repo_root: crates, db_path, ui_dist_dir: None, watch_interval_ms: 60_000 }).unwrap();
    let read = |path: &str| {
        let answer = get(&server, path);
        assert_eq!(answer.status, 200, "{path}: {}", answer.text);
        answer.json()
    };

    let nodes_total = read("/api/stats")["stats"]["nodes"].as_u64().unwrap();
    assert!(nodes_total >= 250, "{nodes_total}");
    let module = read("/api/arch?level=modules")["domains"][0]["id"].as_str().unwrap().to_string();
    assert!(!read(&format!("/api/module?id={module}"))["nodes"].as_array().unwrap().is_empty());
    let ego = read("/api/ego?id=index_repository&depth=1");
    assert_eq!(ego["center"]["name"], "index_repository");
    assert!(ego["nodes"].as_array().unwrap().len() >= 5);
    assert!(!read("/api/locate?q=GraphStore&limit=5").as_array().unwrap().is_empty());
    assert!(!read("/api/impact?target=index_repository&depth=2")["affected_symbols"].as_array().unwrap().is_empty());
    assert!(read("/api/health")["utility_hubs"].is_array());

    // The ends of an edge are positions in the list of nodes
    let graph = read("/api/graph");
    let nodes = graph["nodes"].as_array().unwrap().len() as u64;
    let edges = graph["edges"].as_array().unwrap();
    assert_eq!(nodes, nodes_total);
    assert!(!edges.is_empty() && edges.iter().all(|e| e[0].as_u64().unwrap() < nodes && e[1].as_u64().unwrap() < nodes));

    // An unknown snapshot is no empty one, which would make everything new
    assert!(read("/api/snapshots")["snapshots"].as_array().unwrap().is_empty());
    assert_eq!(get(&server, "/api/diff?base=missing").status, 404);

    let source = read("/api/file?path=cartographer-store/src/models.rs&start=1&end=20");
    assert_eq!(source["lines"].as_array().unwrap().len(), 20);
    assert_eq!(get(&server, "/api/file?path=../../etc/passwd").status, 400);
    server.shutdown();
}

#[test]
fn a_live_edit_reaches_the_open_page() {
    let mut project = Project::new(&[("src/service.ts", "export function processPayment(amount: number) { return amount > 0; }\n")]);
    project.sync();
    let server = explorer(&project.root, 250);
    let mut events = TcpStream::connect(server.addr).unwrap();
    events.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    events.write_all(b"GET /api/events HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
    let mut events = BufReader::new(events).lines().map(Result::unwrap);
    assert!(events.any(|line| line == "event: connected"));

    let note = json!({ "target_id": "function::src/service.ts::processPayment", "body": "Needs an idempotency token.", "kind": "adr", "author": "human-ui" });
    assert_eq!(request(&server, "POST", "/api/annotations", &note.to_string()).0, 201);
    let pack = project.data("context_pack", json!({ "target": "processPayment", "intent": "edit", "token_budget": 1000 }));
    assert_eq!(column(&pack, "annotations", "body"), ["Needs an idempotency token."], "an agent sees the note at once");

    project.write("src/service.ts", "export function processPayment(amount: number) { return amount > 0; }\nexport function liveAddedRefund(id: string) { return id.length > 0; }\n");
    assert!(events.any(|line| line == "event: reindex"));
    wait_for("the new function", || get(&server, "/api/locate?q=liveAddedRefund").json().as_array().is_some_and(|hits| !hits.is_empty()));
    server.shutdown();
}

#[test]
fn a_refused_note_or_link_writes_nothing() {
    let mut project = Project::new(&[("a.ts", "export function run() {}\n")]);
    let server = serve(&mut project);
    let full = json!({ "name": "Night run", "summary": "Runs at night.", "src_id": "file::a.ts", "dst_id": "function::a.ts::run", "source_file": "a.ts", "line": 1, "verified_commit": "NO_GIT", "target_id": "run", "body": "Text" });
    for (tool, needed) in [
        ("annotate", &["target_id", "body"] as &[_]),
        ("upsert_concept", &["name", "summary", "source_file", "line", "verified_commit"]),
        ("link_nodes", &["src_id", "dst_id", "source_file", "line", "verified_commit"]),
    ] {
        let sent = |change: &dyn Fn(&mut Value)| {
            let mut sent = json!(needed.iter().map(|name| (name.to_string(), full[*name].clone())).collect::<serde_json::Map<_, _>>());
            change(&mut sent);
            sent
        };
        assert!(project.ask(tool, json!({})).is_err(), "{tool}");
        for name in needed {
            let without = sent(&|sent| drop(sent.as_object_mut().unwrap().remove(*name)));
            let blank = sent(&|sent| sent[*name] = json!(" "));
            for arguments in [without, blank] {
                let refused = project.ask(tool, arguments.clone()).unwrap_err();
                assert!(refused.contains(&format!("`{name}`")), "{tool} {arguments}: {refused}");
            }
        }
    }
    for body in [json!({ "target_id": "run", "body": " " }), json!({ "target_id": "", "body": "Text" })] {
        assert_eq!(request(&server, "POST", "/api/annotations", &body.to_string()).0, 400, "{body}");
    }
    assert_eq!(request(&server, "POST", "/api/product/link", "{\"feature_id\":\" \",\"symbol\":\"run\"}").0, 400);
    for (target, body) in [("run", " "), ("", "Text")] {
        assert_eq!(cartographer(&project.root, &["annotate", target, "--body", body], &[]).0, 1, "{target:?} {body:?}");
    }
    server.shutdown();
    for file in ["annotations", "knowledge", "product"] {
        assert!(!project.root.join(format!(".cartographer/{file}.yaml")).exists(), "{file}");
    }
}

#[test]
fn the_panel_of_a_file_or_symbol_has_each_of_its_notes_once() {
    let note = |id: &str, target: &str| json!({ "id": id, "target_id": target, "author": "me", "kind": "note", "body": id, "updated_at": 1 });
    let notes = json!([note("file", "file::a.ts"), note("symbol", "function::a.ts::run"), note("short", "run")]).to_string();
    let mut project = Project::new(&[("a.ts", "export function run() {}\n"), (".cartographer/annotations.yaml", &notes)]);
    let server = serve(&mut project);
    for (id, expected) in [("file::a.ts", &["file"] as &[_]), ("function::a.ts::run", &["symbol", "file", "short"])] {
        let panel = get(&server, &format!("/api/ego?id={id}")).json();
        assert_eq!(column(&panel, "annotations", "body"), expected, "{id}");
    }
    server.shutdown();
}

/// Windows drops what a client has not read yet when a connection is reset
#[test]
fn connections_end_without_a_reset() {
    let mut project = Project::new(&[("src/lib.rs", "pub fn ping() -> u32 { 42 }\n")]);
    let server = serve(&mut project);
    let addr = server.addr;
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(move || {
                for _ in 0..10 {
                    let answer = exchange(addr, "GET /api/stats HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    assert_eq!(answer.status, 200);
                }
            });
        }
    });
    server.shutdown();
}

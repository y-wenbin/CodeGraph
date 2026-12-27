//! An incrementally updated index must equal a fresh one, and source code quoted inside string
//! literals must never be indexed as if this repository ran it.
use codegraph_cli::pipeline::run_adaptive_enrichment;
use codegraph_cli::workspace::find_repo_root;
use codegraph_parser::{index_repository, sync_dirty_files};
use codegraph_store::{GraphStore, NodeKind};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use tempfile::{tempdir, TempDir};

const HANDLER: &str = r#"
export function registerRoutes(app: any) {
  app.post("/api/orders", createOrder);
}
export function createOrder(db: any, bus: any) {
  db.query("INSERT INTO orders (id) VALUES (1)");
  bus.emit("order.created");
}
"#;

const RUST_TEST_WITH_FIXTURE: &str = r##"
#[test]
fn indexes_an_express_app() {
    let src = r#"
app.get("/api/ghost", handler);
app.post("/api/orders", handler);
fetch("/api/ghost-call");
db.query("SELECT id FROM ghost_table");
bus.emit("ghost.event");
"#;
    let inline = "app.delete(\"/api/ghost-inline\", handler);";
    // app.put("/api/ghost-comment", handler);
    assert!(!src.is_empty() && !inline.is_empty());
}
"##;

fn repo(files: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    dir
}

fn write(root: &Path, path: &str, text: &str) {
    let abs = root.join(path);
    fs::create_dir_all(abs.parent().unwrap()).unwrap();
    fs::write(abs, text).unwrap();
}

fn sync(root: &Path, store: &mut GraphStore) {
    if sync_dirty_files(root, store).unwrap().needs_enrichment {
        run_adaptive_enrichment(root, store, None).unwrap();
    }
}

fn fresh(root: &Path) -> GraphStore {
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(root, &mut store, false).unwrap();
    run_adaptive_enrichment(root, &mut store, None).unwrap();
    store
}

fn names(store: &GraphStore, kind: NodeKind) -> BTreeSet<String> {
    let nodes = store.list_nodes_by_kind(&kind).unwrap();
    nodes.into_iter().map(|n| n.name).collect()
}

fn rows(store: &GraphStore, sql: &str) -> BTreeSet<String> {
    let mut stmt = store.conn().prepare(sql).unwrap();
    let found = stmt.query_map([], |r| r.get(0)).unwrap();
    found.collect::<Result<_, _>>().unwrap()
}

fn snapshot(store: &GraphStore) -> [BTreeSet<String>; 2] {
    [
        rows(store, "SELECT id || ' @ ' || file_path || ':' || start_line FROM nodes"),
        rows(store, "SELECT src_id || ' ' || kind || ' ' || dst_id || ' ' || provenance || ':' || line FROM edges"),
    ]
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn quoted_source_in_test_fixtures_is_not_indexed_as_real_boundaries() {
    let dir = repo(&[
        ("api/orders.ts", HANDLER),
        ("a_tests/orders_test.rs", RUST_TEST_WITH_FIXTURE),
    ]);
    let store = fresh(dir.path());

    assert_eq!(names(&store, NodeKind::Route), set(&["POST /api/orders"]));
    assert_eq!(names(&store, NodeKind::Table), set(&["orders"]));
    assert_eq!(names(&store, NodeKind::Event), set(&["order.created"]));
    // `a_tests/` sorts first, but the route belongs to the file that serves it
    let route = store.list_nodes_by_kind(&NodeKind::Route).unwrap().remove(0);
    assert_eq!((route.file_path.as_str(), route.start_line), ("api/orders.ts", 3));
}

#[test]
fn a_test_client_calls_routes_and_does_not_serve_them() {
    let test = "import request from \"supertest\";\n\
        test(\"lists\", () => request(app).get(\"/api/orders\").expect(200));\n\
        test(\"unknown\", () => request(app).get(\"/api/missing\").expect(404));\n\
        app.get(\"/api/stub\", stubHandler);\n";
    let server = "export function register(app: any) {\n  app.get(\"/api/orders\", list);\n}\n";
    let dir = repo(&[("api/orders.ts", server), ("a_tests/orders.test.ts", test)]);
    let store = fresh(dir.path());

    let route_edges = rows(&store, "SELECT src_id || ' ' || kind || ' ' || dst_id FROM edges WHERE dst_id LIKE 'route::%'");
    assert_eq!(
        route_edges,
        set(&[
            "function::api/orders.ts::register EXPOSES_ROUTE route::GET /api/orders",
            "file::a_tests/orders.test.ts CALLS_ROUTE route::GET /api/orders",
            "file::a_tests/orders.test.ts CALLS_ROUTE route::GET /api/missing",
            "file::a_tests/orders.test.ts EXPOSES_ROUTE route::GET /api/stub",
        ])
    );
}

#[test]
fn calls_with_real_values_link_to_the_handler_pattern_and_follow_it_through_edits() {
    let orders = "export function register(app: any) {\n  app.get(\"/api/orders/:id\", getOrder);\n}\n";
    let special = "export function registerNew(app: any) {\n  app.get(\"/api/orders/new\", newOrder);\n}\n";
    let client = "export const open = () => fetch(\"/api/orders/new\");\n\
        export const one = (id: string) => fetch(`/api/orders/${id}?full=1`);\n\
        export const drop = (id: string) =>\n  fetch(\"/api/orders/\" + id, {\n    method: \"DELETE\",\n  });\n";
    let dir = repo(&[("api/orders.ts", orders), ("web/client.ts", client)]);
    let root = dir.path();
    let mut live = fresh(root);
    let calls = |store: &GraphStore| {
        rows(store, "SELECT replace(src_id, 'function::web/client.ts::', '') || ' -> ' || substr(dst_id, 8) FROM edges WHERE kind = 'CALLS_ROUTE'")
    };
    let no_delete_handler = "drop -> DELETE /api/orders/${id}";
    let by_pattern = set(&["open -> GET /api/orders/:id", "one -> GET /api/orders/:id", no_delete_handler]);
    assert_eq!(calls(&live), by_pattern);
    assert!(!names(&live, NodeKind::Route).contains("GET /api/orders/new"), "no leftover route nodes");

    // None of these edits touches the caller's file
    write(root, "api/special.ts", special);
    sync(root, &mut live);
    assert_eq!(
        calls(&live),
        set(&["open -> GET /api/orders/new", "one -> GET /api/orders/:id", no_delete_handler])
    );
    assert_eq!(snapshot(&live), snapshot(&fresh(root)), "after adding a more specific handler");

    fs::remove_file(root.join("api/special.ts")).unwrap();
    sync(root, &mut live);
    assert_eq!(calls(&live), by_pattern);
    assert_eq!(snapshot(&live), snapshot(&fresh(root)), "after removing it");

    fs::remove_file(root.join("api/orders.ts")).unwrap();
    sync(root, &mut live);
    assert_eq!(
        calls(&live),
        set(&["open -> GET /api/orders/new", "one -> GET /api/orders/${id}?full=1", no_delete_handler])
    );
    assert_eq!(snapshot(&live), snapshot(&fresh(root)), "after removing every handler");

    write(root, "api/orders.ts", orders);
    sync(root, &mut live);
    assert_eq!(calls(&live), by_pattern);
    assert_eq!(snapshot(&live), snapshot(&fresh(root)), "after bringing it back");
}

#[test]
fn sql_words_in_prose_and_imports_are_not_tables() {
    let dir = repo(&[(
        "web/list.ts",
        r#"
import { select } from "d3-selection";
export function load(db: any) {
  toast("Select a value from the list");
  db.query("SELECT id FROM public.users");
  db.query('UPDATE "carts" SET total = 1');
}
"#,
    )]);
    assert_eq!(names(&fresh(dir.path()), NodeKind::Table), set(&["carts", "users"]));
}

#[test]
fn incremental_sync_matches_a_fresh_index_after_every_edit() {
    let caller = "export function pay() { return fetch(\"/api/orders\", { method: \"POST\" }); }\n";
    let writer = "// TODO(ENG-9001): batch\nexport function refund(db: any) { db.query(\"DELETE FROM orders\"); }\n";
    let dir = repo(&[("api/orders.ts", HANDLER), ("web/pay.ts", caller), ("api/refund.ts", writer)]);
    let root = dir.path();
    let mut live = fresh(root);

    let renamed = HANDLER.replace("/api/orders", "/api/purchases");
    let edits: [(&str, &str, Option<&str>); 7] = [
        ("rename the route", "api/orders.ts", Some(&renamed)),
        ("restore the route", "api/orders.ts", Some(HANDLER)),
        ("touch only the caller", "web/pay.ts", Some("\nexport function pay() { return fetch(\"/api/orders\", { method: \"POST\" }); }\n")),
        ("drop the ticket comment", "api/refund.ts", Some("export function refund(db: any) { db.query(\"DELETE FROM orders\"); }\n")),
        ("delete the handler", "api/orders.ts", None),
        ("bring the handler back", "api/orders.ts", Some(HANDLER)),
        ("delete the caller", "web/pay.ts", None),
    ];
    for (what, path, text) in edits {
        match text {
            Some(text) => write(root, path, text),
            None => fs::remove_file(root.join(path)).unwrap(),
        }
        sync(root, &mut live);
        assert_eq!(snapshot(&live), snapshot(&fresh(root)), "after: {what}");
    }
}

#[test]
fn databases_from_older_extraction_rules_are_rebuilt_once() {
    let dir = repo(&[("api/orders.ts", HANDLER)]);
    let mut store = fresh(dir.path());
    // What an older version left behind: a bogus route, with every file marked as done
    store
        .conn()
        .execute_batch(
            "UPDATE nodes SET id = 'route::GET /api/ghost', name = 'GET /api/ghost' WHERE kind = 'route';
             UPDATE edges SET dst_id = 'route::GET /api/ghost' WHERE kind = 'EXPOSES_ROUTE';
             DELETE FROM meta WHERE key = 'extraction_rules';",
        )
        .unwrap();

    sync(dir.path(), &mut store);
    assert_eq!(names(&store, NodeKind::Route), set(&["POST /api/orders"]));
    // Otherwise the file watcher would enrich forever
    assert!(!sync_dirty_files(dir.path(), &mut store).unwrap().needs_enrichment);
}

#[test]
fn a_folder_outside_any_repo_never_resolves_to_the_home_directory() {
    let home = tempdir().unwrap();
    let project = home.path().join("notes/demo");
    fs::create_dir_all(home.path().join(".codegraph")).unwrap();
    fs::create_dir_all(&project).unwrap();
    // The only test in this binary that reads HOME
    std::env::set_var("HOME", home.path());
    std::env::remove_var("CODEGRAPH_HOME");
    assert_eq!(find_repo_root(&project).canonicalize().unwrap(), project.canonicalize().unwrap());

    fs::create_dir_all(home.path().join("notes/.git")).unwrap();
    let notes = home.path().join("notes").canonicalize().unwrap();
    assert_eq!(find_repo_root(&project).canonicalize().unwrap(), notes);
}

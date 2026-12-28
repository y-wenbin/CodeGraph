//! An index that is updated, upgraded, interrupted or shared between processes ends up the same as a new one,
//! and keeps what other sources added to it.

use crate::support::*;
use cartographer_cli::pipeline::run_adaptive_enrichment;
use cartographer_graph::{sync_design_from_file, upsert_agent_concept};
use cartographer_parser::{index_repository, sync_dirty_files};
use cartographer_store::{Edge, EdgeKind, FileRecord, GraphStore, Node, NodeKind, Provenance, SCHEMA_VERSION};
use serde_json::json;
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;
use std::time::Duration;
use tempfile::tempdir;

/// What `the-cartographer index` does
fn index_with_git(root: &Path, store: &mut GraphStore) {
    index_repository(root, store, true).unwrap();
    run_adaptive_enrichment(root, store, None).unwrap();
}

fn stored_file(store: &GraphStore, path: &str) -> FileRecord {
    store.list_files().unwrap().into_iter().find(|file| file.path == path).unwrap()
}

/// What every query does first
fn sync(root: &Path, store: &mut GraphStore) {
    if sync_dirty_files(root, store).unwrap().needs_enrichment {
        run_adaptive_enrichment(root, store, None).unwrap();
    }
}

fn graph(store: &GraphStore) -> [BTreeSet<String>; 3] {
    [
        rows(store, "SELECT id || ' ' || kind || ' ' || file_path || ':' || start_line || ' ' || signature || docstring || summary FROM nodes"),
        rows(store, "SELECT src_id || ' ' || kind || ' ' || dst_id || ' ' || provenance || ':' || line FROM edges"),
        rows(store, "SELECT caller_id || ' ' || target_name || ':' || line || ' ' || reason FROM unresolved_calls"),
    ]
}

const FIGMA: &str = "https://www.figma.com/design/abc123/Checkout";

#[test]
fn every_edit_gives_the_graph_of_a_new_index() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let button = "import { submitOrder } from './orders';\nimport tokens from './tokens.json';\n\
                  export function Checkout() {\n  if (isFeatureEnabled('new_checkout')) {}\n  \
                  return <button onClick={submitOrder} data-testid=\"pay\">Pay</button>;\n}\n";
    write(root, "tokens.json", r##"{"color": {"brand": {"value": "#fff"}}}"##);
    write(root, "Checkout.tsx", button);
    write(root, "orders.ts", "// TODO(ENG-7): retry\nexport function submitOrder() { return 1; }\n");
    write(root, "admin.ts", "export function admin() { return isFeatureEnabled('new_checkout'); }\n");
    write(root, "a.ts", format!("// {FIGMA}\nexport function a() {{}}\n"));
    write(root, "z.ts", format!("// {FIGMA}\nexport function z() {{}}\n"));
    write(root, "concepts.ts", "export function c() {}\n");
    let story = format!("import {{ a }} from './a';\nexport default {{ component: a }};\nexport const url = '{FIGMA}';\n");
    write(root, "a.stories.ts", &story);
    let mut live = fresh_index(root);
    upsert_agent_concept(root, &mut live, concept("Retry", "x", "concepts.ts")).unwrap();
    assert_eq!(edges(&live, &[EdgeKind::Triggers]).len(), 1);

    let edits: &[(&str, &str, Option<String>)] = &[
        ("another file uses the flag", "admin.ts", Some("export function admin() {\n  return isFeatureEnabled('new_checkout');\n}\n".into())),
        ("handler and ticket's function renamed", "orders.ts", Some("// TODO(ENG-7): retry\nexport function placeOrder() { return 1; }\n".into())),
        ("handler is back", "orders.ts", Some("// TODO(ENG-7): retry\nexport function submitOrder() { return 2; }\n".into())),
        ("handler moved to another file", "orders2.ts", Some("export function placeOrder() {}\n".into())),
        ("handler's file edited, same functions", "orders.ts", Some("\n\n// TODO(ENG-7): retry\nexport function submitOrder() { return 3; }\n".into())),
        ("last file with the design edited", "z.ts", Some(format!("\n\n// {FIGMA}\nexport function z() {{}}\n"))),
        ("first file with the design edited", "a.ts", Some("export function a() {}\n".into())),
        ("design used earlier again", "a.ts", Some(format!("\n// {FIGMA}\nexport function a() {{}}\n"))),
        ("route and flag in one function", "z.ts", Some("app.get('/z', () => isFeatureEnabled('beta'));\n# ENG-7 in z\n// ENG-7 in z\n".into())),
        ("ticket used earlier", "admin.ts", Some("// ENG-7 in admin\nexport function admin() {\n  return isFeatureEnabled('beta');\n}\n".into())),
        ("flag used earlier", "a.ts", Some(format!("// {FIGMA}\nexport function a() {{ return isFeatureEnabled('beta'); }}\n"))),
        ("earlier flag gone", "a.ts", Some("export function a() {}\n".into())),
        ("screen edited", "Checkout.tsx", Some(format!("{button}\nexport const x = 1;\n"))),
        ("story without its design", "a.stories.ts", Some(story.replace(FIGMA, ""))),
        ("story with its design", "a.stories.ts", Some(story.clone())),
        ("file with the design first gone", "a.ts", Some("export function a() { return 2; }\n".into())),
        ("story deleted", "a.stories.ts", None),
        ("design renamed", "a.ts", Some(format!("// {FIGMA}-2\nexport function a() {{}}\n"))),
        ("file deleted", "orders.ts", None),
        ("route also served elsewhere", "orders3.ts", Some("app.get('/z', function served() {});\n".into())),
        ("one of two handlers edited", "z.ts", Some("app.get('/z', () => 2);\n".into())),
        ("concepts deleted", ".cartographer/knowledge.yaml", None),
        ("any edit", "concepts.ts", Some("export function c() { return 1; }\n".into())),
    ];
    for (what, path, text) in edits {
        match text {
            Some(text) => write(root, path, text),
            None => fs::remove_file(root.join(path)).unwrap(),
        }
        sync(root, &mut live);
        if *what != "concepts deleted" {
            assert_eq!(graph(&live), graph(&fresh_index(root)), "after: {what}");
        }
    }
    // Rows of replaced nodes don't pile up in the search index
    let count = |table: &str| rows(&live, &format!("SELECT CAST(count(*) AS TEXT) FROM {table}"));
    assert_eq!(count("nodes_fts"), count("nodes"));
}

/// Links that depend on more than the text of the file that makes them
#[test]
fn links_through_another_file_follow_every_edit() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    const SAVE: &str = "export function save() {}\n";
    const APP: &str = "import { save } from './orders';\napp.post('/orders', auth, save);\n";
    write(root, "app.ts", APP);
    write(root, "orders.ts", SAVE);
    write(root, "go.mod", "module example.com/shop\n");
    write(root, "store/store.go", "package store\n\nfunc Open() {}\n");
    write(root, "main.go", "package main\n\nimport \"example.com/shop/store\"\n\nfunc main() { store.Open() }\n");
    let mut live = fresh_index(root);
    let route = "route::POST /orders";
    let handled = |store: &GraphStore| edges(store, &[EdgeKind::ExposesRoute]).contains(&format!("function::orders.ts::save -> {route}"));
    let opened = |store: &GraphStore| rows(store, "SELECT provenance FROM edges WHERE dst_id LIKE '%::Open' AND kind = 'CALLS'");
    assert!(handled(&live), "{:?}", edges(&live, &[EdgeKind::ExposesRoute]));
    assert_eq!(opened(&live), BTreeSet::from(["AST_EXTRACTED".to_string()]));

    let edits: &[(&str, Option<&str>, bool, usize)] = &[
        ("orders.ts", Some("// moved\nexport function save() {}\n"), true, 1),
        ("orders.ts", Some("export function keep() {}\n"), false, 1),
        ("orders.ts", Some(SAVE), true, 1),
        ("app.ts", Some("import { save } from './orders';\nfunction routes(save) { app.post('/orders', save); }\n"), false, 1),
        ("app.ts", Some(APP), true, 1),
        ("orders.ts", None, false, 1),
        ("orders.ts", Some(SAVE), true, 1),
        // The same path is then another module's
        ("go.mod", Some("module example.com/other\n"), true, 0),
        ("go.mod", Some("module example.com/shop\n"), true, 1),
    ];
    for (file, text, is_handled, links) in edits {
        match text {
            Some(text) => write(root, file, text),
            None => fs::remove_file(root.join(file)).unwrap(),
        }
        sync(root, &mut live);
        assert_eq!((handled(&live), opened(&live).len()), (*is_handled, *links), "{file}: {text:?}");
        for (live, fresh) in graph(&live).iter().zip(graph(&fresh_index(root))) {
            assert_eq!(live.symmetric_difference(&fresh).collect::<Vec<_>>(), [""; 0], "{file}: {text:?}");
        }
    }
}

#[test]
fn manifests_and_prototypes_are_noticed_without_a_code_change() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write(root, "Pay.tsx", "export function Pay() {\n  isFeatureEnabled('beta');\n  return <button data-testid=\"pay\">Pay</button>;\n}\n");
    write(root, "pay.ts", "// TODO(ENG-7): retry\n// https://design.example.com/pay\nexport function pay() {}\n");
    write(root, "other.ts", "export function other() {}\n");
    let mut live = fresh_index(root);
    assert!(!sync_dirty_files(root, &mut live).unwrap().needs_enrichment);

    let feature = |id: &str, rest: &str| format!("version: 1\nfeatures:\n  - id: {id}\n    name: Pay\n{rest}");
    let details = "    flags: [beta, gamma]\n    tickets: [ENG-7, ENG-8]\n    designs: [{name: Pay, url: 'https://x.example/d'}]\n    \
                   specs: [{title: Spec, url: 'https://x.example/s'}]\n    selectors: {symbols: [pay]}\n";
    const PRODUCT: &str = ".cartographer/product.yaml";
    const CONFIG: &str = ".cartographer/config.yaml";
    let page = "<title>Pay</title><button data-testid=\"pay\">Pay</button>";
    let edits: &[(&str, Option<String>)] = &[
        (PRODUCT, Some(feature("pay", ""))),
        (PRODUCT, Some(feature("pay", details))),
        ("pay.ts", Some("// https://design.example.com/pay\nexport function pay() {}\n".into())),
        ("other.ts", Some("// TODO(ENG-8): later\nexport function other() { return isFeatureEnabled('gamma'); }\n".into())),
        ("other.ts", Some("export function other() {}\n".into())),
        (PRODUCT, Some(feature("checkout", "    flags: [beta]\n"))),
        (PRODUCT, None),
        ("prototypes/pay.html", Some(page.into())),
        ("prototypes/pay.html", Some(page.replace("<title>Pay", "<title>Pay 2"))),
        ("ui/pay.artifact.html", Some(page.into())),
        ("prototypes/pay.html", None),
        ("tokens.json", Some(r##"{"brand": {"value": "#fff"}}"##.into())),
        ("tokens.json", None),
        (CONFIG, Some("designs:\n  custom_url_patterns: [{provider: acme, host_contains: design.example.com}]\n".into())),
        ("sketches/pay.html", Some(page.into())),
        (CONFIG, Some("designs: {prototype_dirs: [sketches]}\n".into())),
        (CONFIG, None),
    ];
    for (step, (path, text)) in edits.iter().enumerate() {
        let before = graph(&live);
        match text {
            Some(text) => write(root, path, text),
            None => fs::remove_file(root.join(path)).unwrap(),
        }
        sync(root, &mut live);
        assert!(!sync_dirty_files(root, &mut live).unwrap().needs_enrichment, "step {step}: {path}");
        assert_eq!(graph(&live), graph(&fresh_index(root)), "step {step}: {path}");
        if *path != "sketches/pay.html" {
            assert_ne!(graph(&live), before, "step {step}: {path}");
        }
    }
}

#[test]
fn an_upgrade_keeps_what_other_sources_added() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write(root, "a.ts", "export function a() { return b(); }\nexport function b() {}\n");
    git(root, &["init", "-q"]);
    commit(root, "ENG-1 add a");
    let mut store = GraphStore::open_in_memory().unwrap();
    index_with_git(root, &mut store);
    write(root, "synced.json", json!({"prototypes": [
        {"id": "f1", "provider": "figma", "name": "Cart", "linked_symbols": ["a"]}
    ]}).to_string());
    sync_design_from_file(root, &mut store, &root.join("synced.json")).unwrap();
    let call = store.list_edges().unwrap().into_iter().find(|e| e.kind == EdgeKind::Calls).unwrap();
    store.upsert_edges(&[Edge { provenance: Provenance::CompilerVerified, ..call.clone() }]).unwrap();

    let extras = "SELECT src_id || ' ' || provenance || ' ' || dst_id FROM edges \
                  WHERE provenance IN ('DESIGN_SYNC', 'COMPILER_VERIFIED', 'GIT_OBSERVED')";
    let expected = rows(&store, extras);
    assert_eq!(expected.len(), 5, "{expected:?}");
    let git_columns = "SELECT git_churn || ' ' || (last_modified_ts > 0) FROM files";
    assert_eq!(rows(&store, git_columns), BTreeSet::from(["1 1".to_string()]));

    store.set_meta("extraction_rules", "1").unwrap();
    sync(root, &mut store);
    assert_eq!(rows(&store, extras), expected);
    assert_eq!(rows(&store, git_columns), BTreeSet::from(["1 1".to_string()]));

    // The compiler has not read the new text
    write(root, "a.ts", "export function a() { return b() + 1; }\nexport function b() {}\n");
    sync(root, &mut store);
    assert!(rows(&store, "SELECT provenance FROM edges WHERE kind = 'CALLS'").contains("AST_EXTRACTED"));
}

#[test]
fn an_interrupted_upgrade_continues_and_an_older_version_does_not_undo_it() {
    let dir = tempdir().unwrap();
    for name in ["a", "b", "c"] {
        write(dir.path(), &format!("{name}.ts"), format!("export function {name}() {{}}\n"));
    }
    let mut store = fresh_index(dir.path());
    let expected = graph(&store);
    let rules: u32 = store.get_meta("extraction_rules").unwrap().unwrap().parse().unwrap();
    let done = stored_file(&store, "a.ts");
    let nodes = store.list_nodes_in_file("a.ts").unwrap();

    store.set_meta("extraction_rules", "1").unwrap();
    store.apply_extraction_rules(rules).unwrap();
    store.replace_file_graph(&done, &nodes, &[]).unwrap();
    // Stopped here. Two files are left.
    assert_eq!(sync_dirty_files(dir.path(), &mut store).unwrap().files_indexed, 2);
    run_adaptive_enrichment(dir.path(), &mut store, None).unwrap();
    assert_eq!(graph(&store)[0], expected[0]);

    store.set_meta("extraction_rules", &(rules + 1).to_string()).unwrap();
    assert_eq!(sync_dirty_files(dir.path(), &mut store).unwrap().files_indexed, 0);
    assert_eq!(store.get_meta("extraction_rules").unwrap(), Some((rules + 1).to_string()));
}

#[test]
fn work_stays_pending_until_all_of_it_is_done() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.ts", "app.get('/a', a);\nexport function a() {}\n");
    write(dir.path(), "b.ts", "export function b() {}\n");
    let mut store = GraphStore::open_in_memory().unwrap();
    assert!(index_repository(dir.path(), &mut store, false).unwrap().needs_enrichment);

    // Another process saves a file while this one enriches
    let pending = store.pending_enrichment().unwrap();
    write(dir.path(), "b.ts", "export function b() { return 1; }\n");
    sync_dirty_files(dir.path(), &mut store).unwrap();
    store.finish_enrichment(&pending).unwrap();
    assert!(store.is_enrichment_pending().unwrap());
    sync(dir.path(), &mut store);
    assert!(!store.is_enrichment_pending().unwrap());

    // The process stops after a file was deleted
    fs::remove_file(dir.path().join("b.ts")).unwrap();
    assert!(sync_dirty_files(dir.path(), &mut store).unwrap().needs_enrichment);
    assert!(sync_dirty_files(dir.path(), &mut store).unwrap().needs_enrichment);

    // Edges resolved from old files are not saved
    let file = stored_file(&store, "a.ts");
    store.replace_file_graph(&file, &[], &[]).unwrap();
    let token = store.stale_cross_file_edges().unwrap().unwrap();
    store.replace_file_graph(&file, &[], &[]).unwrap();
    assert!(!store.replace_cross_file_edges(&token, &[], &[]).unwrap());
    assert!(store.stale_cross_file_edges().unwrap().is_some());

    // A broken manifest is reported once, and not on every query
    write(dir.path(), ".cartographer/design.json", "{");
    write(dir.path(), "a.ts", "export function a() {}\n");
    sync_dirty_files(dir.path(), &mut store).unwrap();
    assert!(run_adaptive_enrichment(dir.path(), &mut store, None).is_err());
    assert!(!sync_dirty_files(dir.path(), &mut store).unwrap().needs_enrichment);
}

#[test]
fn git_history_is_read_later_if_the_first_index_stopped_before_it() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.ts", "app.get('/a', a);\nexport function a() {}\n");
    git(dir.path(), &["init", "-q"]);
    commit(dir.path(), "ENG-1 add a");
    let mut store = fresh_index(dir.path());
    assert_eq!(stored_file(&store, "a.ts").git_churn, 0);
    store.set_meta("git_signals_pending", "1").unwrap();
    sync(dir.path(), &mut store);
    assert_eq!(stored_file(&store, "a.ts").git_churn, 1);

    // Tickets belong to code, not to the routes and tables found in it
    let mut complete = GraphStore::open_in_memory().unwrap();
    index_with_git(dir.path(), &mut complete);
    let first = edges(&complete, &[EdgeKind::TrackedBy]);
    index_with_git(dir.path(), &mut complete);
    assert_eq!(edges(&complete, &[EdgeKind::TrackedBy]), first);
}

#[test]
fn processes_wait_for_each_other() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("graph.db");
    std::thread::scope(|scope| {
        for writer in 0..6 {
            let db = &db;
            scope.spawn(move || {
                for i in 0..15 {
                    let mut store = GraphStore::open(db).unwrap();
                    let tx = store.conn_mut().transaction().unwrap();
                    let count: i64 = tx.query_row("SELECT count(*) FROM meta", [], |r| r.get(0)).unwrap();
                    std::thread::sleep(Duration::from_millis(1));
                    tx.execute("INSERT INTO meta(key, value) VALUES (?1, ?2)", [format!("{writer}/{i}"), count.to_string()])
                        .unwrap();
                    tx.commit().unwrap();
                }
            });
        }
    });
    let store = GraphStore::open(&db).unwrap();
    let saved = rows(&store, "SELECT value FROM meta WHERE key LIKE '%/%'");
    assert_eq!(saved.len(), 90, "every count was seen by one writer only");
}

// ---- Routes and their callers

const HANDLER: &str = r#"
export function registerRoutes(app: any) {
  app.post("/api/orders", createOrder);
}
export function createOrder(db: any, bus: any) {
  db.query("INSERT INTO orders (id) VALUES (1)");
  bus.emit("order.created");
}
"#;

#[test]
fn calls_with_real_values_link_to_the_handler_pattern_and_follow_it_through_edits() {
    let orders = "export function register(app: any) {\n  app.get(\"/api/orders/:id\", getOrder);\n}\n";
    let special = "export function registerNew(app: any) {\n  app.get(\"/api/orders/new\", newOrder);\n}\n";
    let client = "export const open = () => fetch(\"/api/orders/new\");\n\
        export const one = (id: string) => fetch(`/api/orders/${id}?full=1`);\n\
        export const drop = (id: string) =>\n  fetch(\"/api/orders/\" + id, {\n    method: \"DELETE\",\n  });\n";
    let project = Project::new(&[("api/orders.ts", orders), ("web/client.ts", client)]);
    let root = &project.root;
    let mut live = fresh_index(root);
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
    assert_eq!(graph(&live), graph(&fresh_index(root)), "after adding a more specific handler");

    fs::remove_file(root.join("api/special.ts")).unwrap();
    sync(root, &mut live);
    assert_eq!(calls(&live), by_pattern);
    assert_eq!(graph(&live), graph(&fresh_index(root)), "after removing it");

    fs::remove_file(root.join("api/orders.ts")).unwrap();
    sync(root, &mut live);
    assert_eq!(
        calls(&live),
        set(&["open -> GET /api/orders/new", "one -> GET /api/orders/${id}?full=1", no_delete_handler])
    );
    assert_eq!(graph(&live), graph(&fresh_index(root)), "after removing every handler");

    write(root, "api/orders.ts", orders);
    sync(root, &mut live);
    assert_eq!(calls(&live), by_pattern);
    assert_eq!(graph(&live), graph(&fresh_index(root)), "after bringing it back");

    // Which of the two answers depends on the order they are registered in
    write(root, "api/by_slug.ts", orders.replace("register(", "registerSlugs(").replace(":id", ":slug"));
    sync(root, &mut live);
    assert_eq!(
        calls(&live),
        set(&["open -> GET /api/orders/new", "one -> GET /api/orders/${id}?full=1", no_delete_handler])
    );
    assert_eq!(graph(&live), graph(&fresh_index(root)), "after adding an equal handler");
}

#[test]
fn incremental_sync_matches_a_fresh_index_after_every_edit() {
    let caller = "export function pay() { return fetch(\"/api/orders\", { method: \"POST\" }); }\n";
    let writer = "// TODO(ENG-9001): batch\nexport function refund(db: any) { db.query(\"DELETE FROM orders\"); }\n";
    let project = Project::new(&[("api/orders.ts", HANDLER), ("web/pay.ts", caller), ("api/refund.ts", writer)]);
    let root = &project.root;
    let mut live = fresh_index(root);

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
        assert_eq!(graph(&live), graph(&fresh_index(root)), "after: {what}");
    }
}

#[test]
fn databases_from_older_extraction_rules_are_rebuilt_once() {
    let project = Project::new(&[("api/orders.ts", HANDLER)]);
    let mut store = fresh_index(&project.root);
    // What an older version left behind: a bogus route, with every file marked as done
    store
        .conn()
        .execute_batch(
            "UPDATE nodes SET id = 'route::GET /api/ghost', name = 'GET /api/ghost' WHERE kind = 'route';
             UPDATE edges SET dst_id = 'route::GET /api/ghost' WHERE kind = 'EXPOSES_ROUTE';
             DELETE FROM meta WHERE key = 'extraction_rules';",
        )
        .unwrap();

    sync(&project.root, &mut store);
    assert_eq!(names(&store, NodeKind::Route), set(&["POST /api/orders"]));
    // Otherwise the file watcher would enrich forever
    assert!(!sync_dirty_files(&project.root, &mut store).unwrap().needs_enrichment);
}

// ---- Interrupted, upgraded and odd files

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
    let expected = edges(&fresh_index(&repo), CODE_EDGES);
    assert_eq!(expected.len(), 2 * n);

    let db = repo.join(".cartographer/graph.db");
    for delay_ms in [20, 60, 120, 200] {
        let _ = fs::remove_dir_all(repo.join(".cartographer"));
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
    let file = stored_file(&store, "f1.ts");
    let nodes = store.list_nodes_in_file("f1.ts").unwrap();
    store.replace_file_graph(&file, &nodes, &[]).unwrap();
    let token = store.stale_cross_file_edges().unwrap().unwrap();
    assert!(store.replace_cross_file_edges(&token, &[], &[]).unwrap());
    store.replace_file_graph(&file, &nodes, &[]).unwrap();
    index_repository(&repo, &mut store, false).unwrap();
    assert_eq!(edges(&store, CODE_EDGES), expected);
}

#[test]
fn an_upgrade_parses_unchanged_files_again() {
    let dir = tempdir().unwrap();
    write(dir.path(), "cart.h", "namespace shop {\nclass Cart {\npublic:\n  int total() { return 1; }\n};\n}\n");
    let mut store = fresh_index(dir.path());
    let symbols = |store: &GraphStore| -> BTreeSet<String> {
        store.list_nodes().unwrap().into_iter().map(|n| n.id).collect()
    };
    let expected = symbols(&store);
    assert_eq!(store.list_nodes_by_kind(&NodeKind::Class).unwrap().len(), 1);

    // What an older version made of the same, unchanged file
    let mut file = stored_file(&store, "cart.h");
    file.lang = "c".into();
    store.replace_file_graph(&file, &[], &[]).unwrap();
    store.set_meta("extraction_rules", "3").unwrap();
    index_repository(dir.path(), &mut store, false).unwrap();
    assert_eq!(symbols(&store), expected);
    assert_eq!(stored_file(&store, "cart.h").lang, "cpp");
}

#[test]
fn legacy_encodings_are_indexed_and_binaries_are_not() {
    let dir = tempdir().unwrap();
    write(dir.path(), "latin1.py", b"# caf\xe9\ndef total():\n    return 1\n");
    let utf16: Vec<u8> = "\u{feff}export function wide() {}\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    write(dir.path(), "utf16.ts", utf16);
    write(dir.path(), "clip.ts", b"\x47\x40\x00\x10function fake() {}");
    let store = fresh_index(dir.path());
    let names: BTreeSet<String> = store.list_nodes().unwrap().into_iter().map(|n| n.name).collect();
    assert!(names.contains("total") && names.contains("wide"), "{names:?}");
    assert!(!names.contains("fake"), "{names:?}");
}

/// `files` had no `enriched_hash`, and there was no `file_refs`
#[test]
fn a_database_of_schema_2_is_migrated_without_a_loss() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("graph.db");
    let id = "fn::src/app.ts::start";
    let mut store = GraphStore::open(&db).unwrap();
    let file = FileRecord {
        path: "src/app.ts".into(),
        lang: "typescript".into(),
        content_hash: "abc123".into(),
        mtime_ns: 100,
        loc: 20,
        git_churn: 3,
        last_modified_ts: 1700000000,
    };
    let node = Node::new(id, NodeKind::Function, "start", "src/app.ts::start", "src/app.ts", 1, 10);
    store.replace_file_graph(&file, &[node], &[]).unwrap();
    store
        .conn()
        .execute_batch(
            "DROP TABLE file_refs;
             CREATE TABLE files_v2 (
                 path TEXT PRIMARY KEY,
                 lang TEXT NOT NULL,
                 content_hash TEXT NOT NULL,
                 mtime_ns INTEGER NOT NULL DEFAULT 0,
                 loc INTEGER NOT NULL DEFAULT 0,
                 git_churn INTEGER NOT NULL DEFAULT 0,
                 last_modified_ts INTEGER NOT NULL DEFAULT 0
             );
             INSERT INTO files_v2 SELECT path, lang, content_hash, mtime_ns, loc, git_churn, last_modified_ts FROM files;
             DROP TABLE files;
             ALTER TABLE files_v2 RENAME TO files;",
        )
        .unwrap();
    store.set_meta("schema_version", "2").unwrap();
    drop(store);

    let store = GraphStore::open(&db).unwrap();
    assert_eq!(store.get_meta("schema_version").unwrap(), Some(SCHEMA_VERSION.to_string()));
    let files = store.list_files().unwrap();
    assert_eq!((files.len(), files[0].path.as_str(), files[0].git_churn), (1, "src/app.ts", 3));
    assert_eq!(store.list_file_enriched_hashes().unwrap()["src/app.ts"], "");
    assert_eq!(store.list_file_refs().unwrap().len(), 0);
    assert!(store.get_node(id).unwrap().is_some());
}

/// Above 200 files, an update only resolves the calls that the edit can have changed
#[test]
fn an_edit_in_a_larger_project_links_untouched_callers() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for i in 0..205 {
        write(root, &format!("src/pad_{i}.ts"), format!("export function pad_{i}() {{ return {i}; }}\n"));
    }
    write(root, "src/tax.ts", "export function computeUniqueTax(cents: number) { return cents; }\n");
    write(root, "src/checkout.ts", "import { computeUniqueTax, futureDiscount } from './tax';\nexport function checkoutTotal() { return computeUniqueTax(100) + futureDiscount(100); }\n");
    let mut live = GraphStore::open_in_memory().unwrap();
    index_repository(root, &mut live, false).unwrap();

    write(root, "src/tax.ts", "export function futureDiscount(cents: number) { return 10; }\n");
    sync_dirty_files(root, &mut live).unwrap();
    let ids: HashSet<String> = live.list_nodes().unwrap().into_iter().map(|n| n.id).collect();
    let all = live.list_edges().unwrap();
    assert!(all.iter().all(|e| ids.contains(&e.src_id) && ids.contains(&e.dst_id)), "every link has both of its ends");
    let calls = edges(&live, &[EdgeKind::Calls]);
    assert!(calls.contains("function::src/checkout.ts::checkoutTotal -> function::src/tax.ts::futureDiscount"), "{calls:?}");
}

#[test]
fn an_extension_that_languages_share_is_told_by_the_content() {
    let project = Project::new(&[
        ("ios/Bridge.m", "#import <Foundation/Foundation.h>\n@interface NativeBridge : NSObject\n- (void)sendEvent:(NSString *)name;\n@end\n"),
        ("stats/computeStats.m", "function [meanVal, stdVal] = computeStats(vec)\n    meanVal = mean(vec);\n    stdVal = std(vec);\nend\n"),
        ("include/Engine.h", "namespace core {\nclass AudioEngine {\npublic:\n  void processFrame();\n};\n}\n"),
    ]);
    let store = fresh_index(&project.root);
    // Objective-C is not supported
    assert_eq!(rows(&store, "SELECT path || ' ' || lang FROM files"), set(&["include/Engine.h cpp", "stats/computeStats.m matlab"]));
    assert!(names(&store, NodeKind::Class).contains("AudioEngine"));
}

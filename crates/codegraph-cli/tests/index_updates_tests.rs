//! An index that is updated, upgraded, interrupted or shared between processes must end up the same as
//! a new one, and must keep what other sources added to it.

use codegraph_cli::pipeline::run_adaptive_enrichment;
use codegraph_cli::pr_walkthrough::generate_pr_walkthrough;
use codegraph_graph::{sync_design_from_file, upsert_agent_concept};
use codegraph_parser::{index_repository, sync_dirty_files};
use codegraph_store::{Edge, EdgeKind, GraphStore, Provenance};
use serde_json::json;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use tempfile::tempdir;

fn write(root: &Path, rel: &str, content: impl AsRef<[u8]>) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// What `codegraph index` does
fn index_into(root: &Path, store: &mut GraphStore, with_git: bool) {
    index_repository(root, store, with_git).unwrap();
    run_adaptive_enrichment(root, store, None).unwrap();
}

/// What every query does first
fn sync(root: &Path, store: &mut GraphStore) {
    if sync_dirty_files(root, store).unwrap().needs_enrichment {
        run_adaptive_enrichment(root, store, None).unwrap();
    }
}

fn index(root: &Path, with_git: bool) -> GraphStore {
    let mut store = GraphStore::open_in_memory().unwrap();
    index_into(root, &mut store, with_git);
    store
}

fn rows(store: &GraphStore, sql: &str) -> BTreeSet<String> {
    let mut stmt = store.conn().prepare(sql).unwrap();
    let found = stmt.query_map([], |r| r.get(0)).unwrap();
    found.collect::<Result<_, _>>().unwrap()
}

fn graph(store: &GraphStore) -> [BTreeSet<String>; 2] {
    [
        rows(store, "SELECT id || ' ' || kind || ' ' || file_path || ':' || start_line || ' ' || signature || docstring || summary FROM nodes"),
        rows(store, "SELECT src_id || ' ' || kind || ' ' || dst_id || ' ' || provenance || ':' || line FROM edges"),
    ]
}

fn edges(store: &GraphStore, kind: &str) -> BTreeSet<String> {
    rows(store, &format!("SELECT src_id || ' -> ' || dst_id FROM edges WHERE kind = '{kind}'"))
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
    let mut live = index(root, false);
    upsert_agent_concept(root, &mut live, None, None, "Retry", "x", None, "concepts.ts", 1, "NO_GIT", None).unwrap();
    assert_eq!(edges(&live, "TRIGGERS").len(), 1);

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
        ("concepts deleted", ".codegraph/knowledge.yaml", None),
        ("any edit", "concepts.ts", Some("export function c() { return 1; }\n".into())),
    ];
    for (what, path, text) in edits {
        match text {
            Some(text) => write(root, path, text),
            None => fs::remove_file(root.join(path)).unwrap(),
        }
        sync(root, &mut live);
        if *what != "concepts deleted" {
            assert_eq!(graph(&live), graph(&index(root, false)), "after: {what}");
        }
    }
    // Rows of replaced nodes don't pile up in the search index
    let count = |table: &str| rows(&live, &format!("SELECT CAST(count(*) AS TEXT) FROM {table}"));
    assert_eq!(count("nodes_fts"), count("nodes"));
}

#[test]
fn manifests_and_prototypes_are_noticed_without_a_code_change() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write(root, "Pay.tsx", "export function Pay() {\n  isFeatureEnabled('beta');\n  return <button data-testid=\"pay\">Pay</button>;\n}\n");
    write(root, "pay.ts", "// TODO(ENG-7): retry\n// https://design.example.com/pay\nexport function pay() {}\n");
    write(root, "other.ts", "export function other() {}\n");
    let mut live = index(root, false);
    assert!(!sync_dirty_files(root, &mut live).unwrap().needs_enrichment);

    let feature = |id: &str, rest: &str| format!("version: 1\nfeatures:\n  - id: {id}\n    name: Pay\n{rest}");
    let details = "    flags: [beta, gamma]\n    tickets: [ENG-7, ENG-8]\n    designs: [{name: Pay, url: 'https://x.example/d'}]\n    \
                   specs: [{title: Spec, url: 'https://x.example/s'}]\n    selectors: {symbols: [pay]}\n";
    const PRODUCT: &str = ".codegraph/product.yaml";
    const CONFIG: &str = ".codegraph/config.yaml";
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
        assert_eq!(graph(&live), graph(&index(root, false)), "step {step}: {path}");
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
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "ENG-1 add a"]);
    let mut store = index(root, true);
    write(root, "synced.json", json!({"prototypes": [
        {"id": "f1", "provider": "figma", "name": "Cart", "linked_symbols": ["a"]}
    ]}).to_string());
    sync_design_from_file(&mut store, &root.join("synced.json")).unwrap();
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
    let mut store = index(dir.path(), false);
    let expected = graph(&store);
    let rules: u32 = store.get_meta("extraction_rules").unwrap().unwrap().parse().unwrap();
    let done = store.get_file("a.ts").unwrap().unwrap();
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
    let file = store.get_file("a.ts").unwrap().unwrap();
    store.replace_file_graph(&file, &[], &[]).unwrap();
    let token = store.stale_cross_file_edges().unwrap().unwrap();
    store.replace_file_graph(&file, &[], &[]).unwrap();
    assert!(!store.replace_cross_file_edges(&token, &[]).unwrap());
    assert!(store.stale_cross_file_edges().unwrap().is_some());

    // A broken manifest is reported once, and not on every query
    write(dir.path(), ".codegraph/design.json", "{");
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
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "ENG-1 add a"]);
    let mut store = index(dir.path(), false);
    assert_eq!(store.get_file("a.ts").unwrap().unwrap().git_churn, 0);
    store.set_meta("git_signals_pending", "1").unwrap();
    sync(dir.path(), &mut store);
    assert_eq!(store.get_file("a.ts").unwrap().unwrap().git_churn, 1);

    // Tickets belong to code, not to the routes and tables found in it
    let complete = index(dir.path(), true);
    let first = edges(&complete, "TRACKED_BY");
    let mut again = complete;
    index_into(dir.path(), &mut again, true);
    assert_eq!(edges(&again, "TRACKED_BY"), first);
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

#[test]
fn a_walkthrough_reads_old_files_like_the_index_does() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let utf16 = |text: &str| -> Vec<u8> {
        format!("\u{feff}{text}").encode_utf16().flat_map(u16::to_le_bytes).collect()
    };
    let wide = "export function a() { return b(); }\nexport function b() {}\n";
    // C++ only shows after the part of a file that decides
    let header = format!("{}\nint add(int x) {{ return x; }}\nnamespace shop {{ class Cart {{}}; }}\n", "// c\n".repeat(2000));
    write(root, "wide.ts", utf16(wide));
    write(root, "late.h", &header);
    #[cfg(unix)]
    write(root, "odd\t\"name\".ts", wide);
    git(root, &["init", "-q"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "a"]);
    write(root, "wide.ts", utf16(&format!("{wide}// c\n")));
    write(root, "late.h", format!("{header}// c\n"));
    #[cfg(unix)]
    write(root, "odd\t\"name\".ts", format!("{wide}// c\n"));

    let walkthrough = generate_pr_walkthrough(root, &index(root, false), "HEAD").unwrap();
    let expected: &[&str] =
        if cfg!(unix) { &["late.h", "odd\t\"name\".ts", "wide.ts"] } else { &["late.h", "wide.ts"] };
    assert_eq!(walkthrough.changed_files, expected);
    let diff = serde_json::to_value(&walkthrough).unwrap()["structural_diff"].clone();
    assert_eq!((&diff["added_edges"], &diff["removed_edges"]), (&json!([]), &json!([])));
}

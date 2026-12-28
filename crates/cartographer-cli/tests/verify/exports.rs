//! What leaves the graph comes back unchanged, and files that people edit are not overwritten.

use crate::support::*;
use cartographer_graph::{
    append_product_link, export_offline_html_to_path, knowledge::load_annotations, load_knowledge_manifest,
    product_manifest::load_product_manifest, project_file_problems, render_offline_html, save_knowledge_manifest,
};
use cartographer_store::GraphStore;
use serde_json::json;
use std::fs;

const A: &str = "export function run() {}\nexport function all() { run(); }\n";

fn list(rows: impl IntoIterator<Item = String>) -> Vec<String> {
    rows.into_iter().collect()
}

#[test]
fn a_snapshot_differs_only_by_what_changed_since() {
    let mut project = Project::new(&[("a.ts", A)]);
    project.store().save_snapshot("before", "HEAD").unwrap();
    let diff = |project: &mut Project| project.data("graph_diff", json!({ "base_snapshot": "before" }))["diff"].take();
    let same = diff(&mut project);
    assert_eq!((&same["added_edges"], &same["removed_edges"]), (&json!([]), &json!([])));

    project.write("a.ts", "export function run() {}\nexport function all() {}\nexport function last() { run(); }\n");
    let changed = diff(&mut project);
    let calls = |side: &str| -> Vec<String> {
        let edges = changed[side].as_array().unwrap().iter().filter(|e| e["kind"] == "CALLS");
        edges.map(|e| format!("{} -> {}", e["src_id"].as_str().unwrap(), e["dst_id"].as_str().unwrap())).collect()
    };
    assert_eq!(calls("added_edges"), ["function::a.ts::last -> function::a.ts::run"]);
    assert_eq!(calls("removed_edges"), ["function::a.ts::all -> function::a.ts::run"]);
    project.write("a.ts", A);
    assert_eq!(diff(&mut project), same);
}

#[test]
fn notes_survive_the_loss_of_the_database() {
    let mut project = Project::new(&[("a.ts", A)]);
    let body = "Größe: \"quoted\"\n- line two # no comment\n\u{1F600}";
    project.data("annotate", json!({ "target_id": "run", "body": body }));
    let concept = project.data("upsert_concept", json!({
        "name": "Runs: all", "summary": body, "why": "because: x", "rejected": "- y", "source_file": "a.ts", "line": 1, "verified_commit": "NO_GIT"
    }));
    let saved = |store: &GraphStore| rows(store, "SELECT json_array(id, target_id, author, kind, body, updated_at) FROM annotations");
    let notes = saved(&project.store());
    let knowledge = load_knowledge_manifest(&project.root).unwrap();
    assert_eq!((notes.len(), knowledge.concepts[0].id.as_str()), (1, concept["id"].as_str().unwrap()));

    save_knowledge_manifest(&project.root, &knowledge).unwrap();
    assert_eq!(load_knowledge_manifest(&project.root).unwrap().concepts, knowledge.concepts);
    for file in ["graph.db", "graph.db-wal", "graph.db-shm"] {
        let _ = fs::remove_file(project.root.join(".cartographer").join(file));
    }
    let mut session = project.second_session(false);
    let pack = answer(&call(&mut session, "context_pack", json!({ "target": "run" }))).unwrap();
    assert_eq!(pack["data"]["annotations"][0]["body"], body);
    let store = GraphStore::open(&project.root.join(".cartographer/graph.db")).unwrap();
    assert_eq!(saved(&store), notes);
    assert_eq!(list(rows(&store, "SELECT summary FROM nodes WHERE kind = 'concept'")), [body]);
}

fn page(feature: &str, title: &str) -> String {
    let feature = json!([{ "id": feature, "name": feature, "description": feature, "selectors": { "symbols": ["run"] } }]);
    let mut project = Project::new(&[("a.ts", A), (".cartographer/product.yaml", &json!({ "version": 1, "features": feature }).to_string())]);
    render_offline_html(&project.store(), title).unwrap()
}

#[test]
fn texts_of_the_graph_can_not_end_the_script_of_a_page() {
    let evil = "</script><script>alert(1)</script>";
    let script_ends = |html: &str| html.matches("</script").count();
    let html = page(evil, evil);
    assert!(html.contains("alert(1)"));
    assert_eq!(script_ends(&html), script_ends(&page("plain", "plain")));
}

#[test]
fn quotes_in_ids_are_escaped_in_a_page() {
    let html = page("f\" onclick=\"alert(1)", "plain");
    let escape = html.lines().find(|line| line.starts_with("function esc(")).unwrap();
    assert!(escape.contains("&quot;"), "{escape}");
}

/// One reference from line 2 to `run`, as a SCIP indexer writes it
const SCIP: &str = r#"{ "documents": [{ "relative_path": "a.ts", "occurrences": [
    { "range": [0, 16, 19], "symbol": "run", "symbol_roles": 1 },
    { "range": [1, 24, 27], "symbol": "run" }] }] }"#;

fn verified(project: &mut Project) -> Vec<String> {
    links(&project.store()).into_iter().filter(|link| link.contains("COMPILER_VERIFIED")).collect()
}

#[test]
fn scip_confirms_the_links_it_knows() {
    let mut project = Project::new(&[("a.ts", A), (".cartographer/scip.json", SCIP)]);
    assert_eq!(verified(&mut project), ["CALLS function::a.ts::all -> function::a.ts::run COMPILER_VERIFIED 1.00"]);
}

#[test]
fn an_old_scip_index_confirms_nothing_in_a_changed_file() {
    let mut project = Project::new(&[("a.ts", A), (".cartographer/scip.json", SCIP)]);
    project.sync();
    project.write("a.ts", format!("export function first() {{}}\nexport function second() {{}}\n{A}"));
    assert_eq!(verified(&mut project), [""; 0]);
}

#[test]
fn notes_from_others_are_kept() {
    let mut project = Project::new(&[("a.ts", A)]);
    project.data("annotate", json!({ "target_id": "run", "body": "mine" }));
    let path = project.root.join(".cartographer/annotations.yaml");
    let pulled = "- id: ann-theirs\n  target_id: function::a.ts::all\n  author: them\n  kind: note\n  body: theirs\n  updated_at: 1\n";
    fs::write(&path, fs::read_to_string(&path).unwrap() + pulled).unwrap();
    project.data("annotate", json!({ "target_id": "all", "body": "mine too" }));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("theirs"), "{text}");
}

#[test]
fn a_broken_annotations_file_is_kept() {
    let broken = "- id: ann-1\n  body: important\n<<<<<<< HEAD\n";
    let mut project = Project::new(&[("a.ts", A), (".cartographer/annotations.yaml", broken)]);
    let _ = project.ask("annotate", json!({ "target_id": "run", "body": "new" }));
    let text = fs::read_to_string(project.root.join(".cartographer/annotations.yaml")).unwrap();
    assert!(text.contains("important"), "{text}");
}

#[test]
fn the_notes_of_the_graph_are_those_of_the_file() {
    let mut project = Project::new(&[("a.ts", A)]);
    project.data("annotate", json!({ "target_id": "run", "body": "first" }));
    let path = project.root.join(".cartographer/annotations.yaml");
    let bodies = |project: &mut Project| list(rows(&project.store(), "SELECT body FROM annotations"));
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("first", "edited")).unwrap();
    assert_eq!(bodies(&mut project), ["edited"]);

    fs::write(&path, format!("{text}<<<<<<< HEAD\n")).unwrap();
    let answer = project.ask("context_pack", json!({ "target": "run" })).unwrap();
    assert!(answer["freshness"]["notes_error"].as_str().unwrap().contains("annotations.yaml"), "{answer}");
    assert!(answer["warning"].as_str().unwrap().contains("notes_error"), "{answer}");
    assert_eq!(answer["data"]["annotations"][0]["body"], "edited", "the last notes that could be read");
    let refused = project.ask("annotate", json!({ "target_id": "run", "body": "new" })).unwrap_err();
    assert!(refused.contains("annotations.yaml"), "{refused}");
    assert_eq!(project_file_problems(&project.root).len(), 1);

    fs::write(&path, "# none yet\n").unwrap();
    assert_eq!(bodies(&mut project), [""; 0]);
}

/// A key that this version doesn't know belongs to another version, or to the person who added it
#[test]
fn unknown_keys_survive_a_rewrite() {
    let concept = json!({ "id": "concept::note", "name": "Note", "summary": "Text", "source_file": "a.ts", "line": 1, "verified_commit": "NO_GIT", "reviewers": ["mia"] });
    let feature = json!({ "id": "f", "name": "F", "selectors": { "events": ["paid"] }, "designs": [{ "name": "D", "url": "u", "frame": 7 }], "tier": "gold" });
    let mut project = Project::new(&[
        ("a.ts", A),
        (".cartographer/knowledge.yaml", &json!({ "version": 1, "team": "core", "concepts": [concept] }).to_string()),
        (".cartographer/annotations.yaml", "- { id: old, target_id: 'function::a.ts::run', author: 12, kind: note, body: 1.10, updated_at: 1, color: red }\n"),
        (".cartographer/product.yaml", &json!({ "features": [feature], "locale": "de" }).to_string()),
    ]);
    project.data("annotate", json!({ "target_id": "run", "body": "new" }));
    project.data("upsert_concept", json!({ "name": "Note", "summary": "Other text", "source_file": "a.ts", "line": 1, "verified_commit": "NO_GIT" }));
    append_product_link(&project.root, "f", "F", Some("run"), None, None).unwrap();

    let knowledge = json!(load_knowledge_manifest(&project.root).unwrap());
    assert_eq!((&knowledge["team"], &knowledge["concepts"][0]["reviewers"]), (&json!("core"), &json!(["mia"])));
    assert_eq!(knowledge["concepts"][0]["summary"], "Other text");
    let notes = json!(load_annotations(&project.root).unwrap());
    let old = notes.as_array().unwrap().iter().find(|n| n["id"] == "old").unwrap();
    assert_eq!((&old["color"], &old["body"], &old["author"]), (&json!("red"), &json!("1.10"), &json!("12")));
    let product = json!(load_product_manifest(&project.root).unwrap());
    let feature = &product["features"][0];
    assert_eq!((&product["locale"], &feature["tier"]), (&json!("de"), &json!("gold")));
    assert_eq!((&feature["selectors"]["events"], &feature["designs"][0]["frame"]), (&json!(["paid"]), &json!(7)));
    assert_eq!(feature["selectors"]["symbols"], json!(["run"]));
}

#[test]
fn broken_project_files_are_reported_and_kept() {
    for file in ["product.yaml", "config.yaml", "knowledge.yaml"] {
        let broken = "designs: [\n<<<<<<< HEAD\n";
        let mut project = Project::new(&[("a.ts", A), (&format!(".cartographer/{file}"), broken)]);
        let _ = project.ask("capabilities", json!({}));
        let freshness = project.sync();
        assert!(freshness["enrichment_error"].as_str().unwrap().contains(file), "{file}: {freshness}");
        assert!(project_file_problems(&project.root)[0].contains(file));
        assert!(append_product_link(&project.root, "f", "F", None, None, None).is_err() == (file == "product.yaml"));
        assert_eq!(fs::read_to_string(project.root.join(".cartographer").join(file)).unwrap(), broken);
    }
}

#[test]
fn a_scip_reference_is_only_a_call_where_the_source_calls() {
    let b = "import { run } from './a';\nexport const handler = () => { use(run); };\nexport function go() { return run; }\n";
    let scip = r#"{ "documents": [
        { "relative_path": "a.ts", "occurrences": [{ "range": [0, 16, 19], "symbol": "x a.ts/run().", "symbol_roles": 1 }] },
        { "relative_path": "b.ts", "occurrences": [
            { "range": [0, 9, 12], "symbol": "x a.ts/run().", "symbol_roles": 2 },
            { "range": [2, 30, 33], "symbol": "x a.ts/run()." }] }] }"#;
    let mut project = Project::new(&[("a.ts", A), ("b.ts", b), (".cartographer/scip.json", scip)]);
    let sql = "SELECT kind || ' ' || src_id || ' ' || dst_id FROM edges WHERE provenance = 'COMPILER_VERIFIED'";
    let expected = ["IMPORTS file::b.ts function::a.ts::run", "USES function::b.ts::go function::a.ts::run"];
    assert_eq!(list(rows(&project.store(), sql)), expected);
}

/// Without the database it isn't known what the files were, but the names on the lines still tell
#[test]
fn an_old_scip_index_confirms_nothing_in_a_new_graph() {
    let moved = format!("export function first() {{}}\nexport function second() {{}}\n{A}");
    let mut project = Project::new(&[("a.ts", moved.as_str()), (".cartographer/scip.json", SCIP)]);
    assert_eq!(verified(&mut project), [""; 0]);

    // An index that holds the texts it was made from needs no guess
    let read = |text: &str| SCIP.replacen("\"relative_path\"", &format!("\"text\": {}, \"relative_path\"", json!(text)), 1);
    for (text, links) in [(A, 1), ("export function run() {}\n", 0)] {
        let mut project = Project::new(&[("a.ts", A), (".cartographer/scip.json", &read(text))]);
        assert_eq!(verified(&mut project).len(), links, "{text}");
    }
}

#[test]
fn an_exported_page_stands_alone() {
    let mut project = Project::fixture("product-demo");
    let store = project.store();
    let out = project.root.parent().unwrap().join("nested/report.html");
    let report = export_offline_html_to_path(&store, "product-demo", &out).unwrap();
    assert!((5_001..150_000).contains(&report.bytes), "{}", report.bytes);
    assert!(!out.with_extension("html.tmp").exists());

    let html = fs::read_to_string(&out).unwrap();
    assert!(html.starts_with("<!doctype html>") && html.contains("</html>"));
    for outside in ["<script src=", "<link ", "elk-worker"] {
        assert!(!html.contains(outside), "{outside}");
    }
    for name in ["orders", "order.created", "Express Checkout"] {
        assert!(html.contains(name), "{name}");
    }
}

#[test]
fn a_page_of_a_project_that_is_only_code_is_small() {
    let html = render_offline_html(&Project::fixture("polyglot/rust").store(), "rust-fixture").unwrap();
    assert!(html.len() < 120_000 && html.contains("evaluate_rank"), "{}", html.len());
}

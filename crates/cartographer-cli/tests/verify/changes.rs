//! Upgrades of a database, the check for changed files, history from git, traces, limits and names.

use crate::forward::{drift, dump};
use crate::parity::page_data;
use crate::support::*;
use cartographer_graph::{export_offline_html_to_path, generate_bounded_markdown_report};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

const A: &str = "export function first() {}\n";

fn functions(project: &mut Project) -> Vec<String> {
    rows(&project.store(), "SELECT name FROM nodes WHERE kind = 'function'").into_iter().collect()
}

// ---- Upgrades

#[test]
fn a_database_of_an_older_schema_becomes_like_a_new_one() {
    let mut project = Project::fixture("polyglot");
    let store = project.store();
    store.conn().execute("INSERT INTO annotations SELECT 'n1', id, 'me', 'note', 'keep', 1 FROM nodes WHERE kind = 'function' LIMIT 1", []).unwrap();
    drop(store);
    let id = rows(&project.store(), "SELECT id FROM nodes WHERE kind = 'function' ORDER BY id LIMIT 1").pop_first().unwrap();
    project.data("annotate", json!({ "target_id": id, "body": "keep me" }));
    let mut store = project.store();
    store.save_snapshot("before", "HEAD").unwrap();
    store
        .conn()
        .execute_batch(
            "ALTER TABLE files DROP COLUMN disk_stamp;
             DELETE FROM meta WHERE key = 'extraction_rules';
             DELETE FROM edges WHERE kind = 'CALLS';
             UPDATE nodes SET signature = 'old';
             UPDATE meta SET value = '3' WHERE key = 'schema_version';",
        )
        .unwrap();
    drop(store);
    // As a new process does
    let mut session = project.second_session(false);
    let pack = answer(&call(&mut session, "context_pack", json!({ "target": id }))).unwrap();
    assert_eq!(pack["data"]["annotations"][0]["body"], "keep me");
    assert_eq!(difference(&dump(&project.store()), &dump(&fresh_index(&project.root))), "");
    let diff = project.data("graph_diff", json!({ "base_snapshot": "before" }));
    assert_eq!((&diff["diff"]["added_edges"], &diff["diff"]["removed_edges"]), (&json!([]), &json!([])));
}

// ---- The check for changed files

fn set_modified(path: &Path, time: SystemTime) {
    fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
}

#[test]
fn a_touch_reads_nothing_again() {
    let mut project = Project::new(&[("a.ts", A), ("b.ts", "export function second() {}\n")]);
    project.sync();
    let before = dump(&project.store());
    for time in [SystemTime::UNIX_EPOCH, SystemTime::now() + Duration::from_secs(86_400 * 400), SystemTime::now()] {
        set_modified(&project.root.join("a.ts"), time);
        let freshness = project.sync();
        assert_eq!((&freshness["dirty_files_reindexed"], &freshness["enrichment"]), (&json!(0), &json!("current")), "{freshness}");
    }
    assert_eq!(difference(&before, &dump(&project.store())), "");
}

#[test]
fn a_clock_that_runs_wrong_hides_no_edit() {
    let mut project = Project::new(&[("a.ts", A)]);
    let path = project.root.join("a.ts");
    let day = Duration::from_secs(86_400);
    for (i, time) in [SystemTime::now() + 300 * day, SystemTime::now() - 300 * day, SystemTime::UNIX_EPOCH, SystemTime::UNIX_EPOCH].into_iter().enumerate() {
        project.write("a.ts", format!("export function name{i}() {{}}\n"));
        set_modified(&path, time);
        assert_eq!(functions(&mut project), [format!("name{i}")]);
    }
}

/// Same size and same time for both
#[test]
fn two_files_that_trade_places_are_noticed() {
    let mut project = Project::new(&[("a.ts", "export function one() {}\n"), ("b.ts", "export function two() {}\n")]);
    let [a, b, c] = ["a.ts", "b.ts", "c.ts"].map(|name| project.root.join(name));
    set_modified(&a, SystemTime::UNIX_EPOCH);
    set_modified(&b, SystemTime::UNIX_EPOCH);
    project.sync();
    fs::rename(&a, &c).unwrap();
    fs::rename(&b, &a).unwrap();
    fs::rename(&c, &b).unwrap();
    let ids: Vec<_> = rows(&project.store(), "SELECT id FROM nodes WHERE kind = 'function'").into_iter().collect();
    assert_eq!(ids, ["function::a.ts::two", "function::b.ts::one"]);
}

#[test]
fn another_branch_and_back_is_like_a_new_index() {
    let mut project = Project::fixture("polyglot");
    project.git(&["init", "-q", "-b", "main"]);
    project.commit("start");
    project.sync();
    let before = dump(&project.store());
    project.git(&["checkout", "-q", "-b", "other"]);
    let checkout = fs::read_to_string(project.root.join("ts/src/checkout.ts")).unwrap();
    project.write("ts/src/checkout.ts", checkout.replace("validateOrder", "isOrderValid"));
    fs::rename(project.root.join("python/app"), project.root.join("python/shop")).unwrap();
    fs::remove_file(project.root.join("rust/src/scorer.rs")).unwrap();
    project.write("ts/src/more.ts", "import { isOrderValid } from './checkout';\nexport function more() { isOrderValid({} as any); }\n");
    project.commit("other");
    let mut drifts: Vec<_> = drift(&mut project, "other branch").into_iter().collect();
    for step in ["main", "other", "main"] {
        project.git(&["checkout", "-q", step]);
        drifts.extend(drift(&mut project, step));
    }
    assert!(drifts.is_empty(), "{}", drifts.join("\n"));
    assert_eq!(difference(&before, &dump(&project.store())), "");
}

#[test]
fn a_folder_and_a_file_that_trade_places_are_noticed() {
    let mut project = Project::new(&[("a.ts", A), ("lib/b.ts", "export function second() {}\n")]);
    project.sync();
    fs::remove_dir_all(project.root.join("lib")).unwrap();
    project.write("lib", "not a folder");
    fs::remove_file(project.root.join("a.ts")).unwrap();
    project.write("a.ts/index.ts", "export function third() {}\n");
    assert_eq!(functions(&mut project), ["third"]);
}

#[test]
fn a_changed_ignore_file_counts_at_once() {
    let mut project = Project::new(&[("a.ts", A), ("gen/b.ts", "export function second() {}\n")]);
    project.git(&["init", "-q"]);
    assert_eq!(functions(&mut project), ["first", "second"]);
    project.write(".gitignore", "gen/\n");
    assert_eq!(functions(&mut project), ["first"]);
    project.write(".gitignore", "");
    assert_eq!(functions(&mut project), ["first", "second"]);
}

/// A snapshot is the graph of now, like every other answer
#[test]
fn a_snapshot_from_the_command_line_is_up_to_date() {
    let project = Project::new(&[("a.ts", "export function run() {}\nexport function all() {}\n")]);
    assert_eq!(cartographer(&project.root, &["index"], &[]).0, 0);
    project.write("a.ts", "export function run() {}\nexport function all() { run(); }\n");
    assert_eq!(cartographer(&project.root, &["snapshot", "now"], &[]).0, 0);
    let diff: Value = serde_json::from_str(&cartographer(&project.root, &["diff", "now"], &[]).1).unwrap();
    assert_eq!(diff["diff"]["added_edges"], json!([]), "nothing changed since the snapshot");
}

#[cfg(unix)]
#[test]
fn the_command_line_names_a_file_that_it_could_not_read() {
    let project = Project::new(&[("a.ts", A), ("b.ts", "import { first } from './a';\nexport function second() { first(); }\n")]);
    assert_eq!(cartographer(&project.root, &["index"], &[]).0, 0);
    project.write("a.ts", "export function renamed() {}\n");
    let path = project.root.join("a.ts");
    let Some(()) = lock_file(&path) else { return };
    let (_, out, err) = cartographer(&project.root, &["context", "function::a.ts::first"], &[]);
    unlock_file(&path);
    assert!(err.contains("a.ts") || out.contains("not_refreshed"), "{out}\n{err}");
}

// ---- Git

/// A repository with a renamed file, a file with an umlaut and one ticket per commit
fn history() -> Project {
    let project = Project::new(&[("src/a.ts", A), ("src/Größe.ts", "export function size() {}\n")]);
    project.git(&["init", "-q", "-b", "main"]);
    project.commit("ENG-1 start");
    project.write("src/a.ts", "export function first() { return 1; }\n");
    project.write("src/Größe.ts", "export function size() { return 1; }\n");
    project.commit("ENG-2 change both");
    project.git(&["mv", "src/a.ts", "src/moved.ts"]);
    project.commit("ENG-3 move");
    project.write("src/moved.ts", "export function first() { return 2; }\n");
    project.write("src/Größe.ts", "export function size() { return 2; }\n");
    project.commit("ENG-4 change both again");
    project
}

const FROM_GIT: &str = "SELECT kind || ' ' || src_id || ' ' || dst_id || ' ' || confidence FROM edges WHERE provenance = 'GIT_OBSERVED'
     UNION ALL SELECT 'churn ' || path || ' ' || git_churn FROM files";

/// What git says in the graph and in a walkthrough, with these settings of the user
fn mined(env: &[(&str, &str)], config: &str) -> (Vec<String>, String) {
    let project = history();
    let file = project.root.parent().unwrap().join("gitconfig");
    fs::write(&file, config).unwrap();
    let env: Vec<_> = env.iter().copied().chain([("GIT_CONFIG_GLOBAL", file.to_str().unwrap())]).collect();
    let (code, _, err) = cartographer(&project.root, &["index"], &env);
    assert_eq!(code, 0, "{config}: {err}");
    let (code, text, err) = cartographer(&project.root, &["pr-walkthrough", "--base", "HEAD~2", "--format", "md"], &env);
    assert_eq!(code, 0, "{config}: {err}");
    // The hashes of commits depend on the clock
    let [base, head] = ["HEAD~2", "HEAD"].map(|commit| project.git(&["rev-parse", commit]));
    let store = cartographer_store::GraphStore::open(&project.root.join(".cartographer/graph.db")).unwrap();
    (rows(&store, FROM_GIT).into_iter().collect(), text.replace(&base[..7], "BASE").replace(&head[..7], "HEAD"))
}

fn same_as_without_settings(env: &[(&str, &str)], config: &str) {
    let plain = mined(&[], "");
    assert!(plain.0.iter().any(|l| l.contains("function::src/Größe.ts::size ticket::ENG-4")), "{:#?}", plain.0);
    assert_eq!(mined(env, config), plain, "{config} {env:?}");
}

#[test]
fn the_users_git_settings_change_nothing() {
    same_as_without_settings(
        &[("LC_ALL", "de_DE.UTF-8"), ("LANG", "tr_TR.UTF-8"), ("GIT_DIFF_OPTS", "--unified=9"), ("GIT_PAGER", "false"), ("PAGER", "false")],
        "[core]\n quotePath = true\n pager = false\n[color]\n ui = always\n diff = always\n[diff]\n renames = copies\n noprefix = true\n mnemonicPrefix = true\n algorithm = histogram\n context = 7\n interHunkContext = 9\n submodule = log\n wordRegex = .\n[log]\n decorate = full\n showSignature = true\n showRoot = false\n date = relative\n abbrevCommit = false\n follow = true\n diffMerges = combined\n[format]\n pretty = fuller\n",
    );
}

#[test]
fn an_external_diff_is_not_run() {
    same_as_without_settings(&[("GIT_EXTERNAL_DIFF", "false")], "[diff]\n external = false\n");
}

#[test]
fn own_prefixes_in_diffs_change_nothing() {
    same_as_without_settings(&[], "[diff]\n srcPrefix = old/\n dstPrefix = new/\n");
}

#[test]
fn an_order_file_that_is_missing_changes_nothing() {
    same_as_without_settings(&[], "[diff]\n orderFile = /nowhere/order\n");
}

#[test]
fn an_attributes_file_of_the_user_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("attributes");
    fs::write(&file, "* -diff\n").unwrap();
    let path = file.to_string_lossy().replace('\\', "/");
    same_as_without_settings(&[], &format!("[core]\n attributesFile = {path}\n"));
}

/// As in a git hook, which runs with these set
#[test]
fn another_repository_in_the_environment_is_not_used() {
    let other = Project::new(&[("x.ts", A)]);
    other.git(&["init", "-q"]);
    other.commit("OTHER-9 elsewhere");
    let dir = other.root.join(".git");
    same_as_without_settings(&[("GIT_DIR", dir.to_str().unwrap()), ("GIT_WORK_TREE", other.root.to_str().unwrap())], "");
}

#[test]
fn a_ticket_belongs_to_the_file_that_was_changed() {
    let mut project = Project::new(&[("a.ts", A), ("b.md", "text\n")]);
    project.git(&["init", "-q"]);
    project.commit("start");
    // In the diff this line reads `+++ b/a.ts`
    project.write("b.md", "text\n++ b/a.ts\n@@ -1 +1 @@\n");
    project.write("c.py", "x = '''\n++ b/a.ts\n@@ -1 +1 @@\n'''\n");
    project.commit("ENG-5 only documents");
    let tracked = rows(&project.store(), "SELECT src_id || ' ' || dst_id FROM edges WHERE kind = 'TRACKED_BY'");
    assert!(tracked.iter().all(|link| !link.contains("a.ts")), "{tracked:?}");
}

/// Elsewhere than on Windows it is a letter like any other
#[cfg(unix)]
#[test]
fn a_backslash_in_a_name_is_not_a_folder() {
    let mut project = Project::new(&[("a\\b.ts", A), ("a/b.ts", "export function second() {}\n")]);
    let found: Vec<_> = rows(&project.store(), "SELECT id FROM nodes WHERE kind = 'function'").into_iter().collect();
    assert_eq!(found, ["function::a/b.ts::second", "function::a\\b.ts::first"]);
}

#[cfg(unix)]
#[test]
fn odd_file_names_have_their_history() {
    let names = ["plain.ts", "a b.ts", "ü.ts", "quo\"te.ts", "tab\there.ts", "日本.ts"];
    let mut project = Project::new(&names.map(|name| (name, A)));
    project.git(&["init", "-q"]);
    project.commit("ENG-6 all of them");
    let store = project.store();
    let churn = rows(&store, "SELECT path || ' ' || git_churn FROM files");
    assert_eq!(churn, names.iter().map(|name| format!("{name} 1")).collect());
    let tracked = rows(&store, "SELECT DISTINCT file_path FROM nodes JOIN edges ON src_id = nodes.id WHERE edges.kind = 'TRACKED_BY' AND nodes.kind = 'function'");
    assert_eq!(tracked, names.iter().map(|name| name.to_string()).collect());
}

// ---- Traces

fn step_names(data: &Value) -> Vec<String> {
    // Names, or ids where a name is not enough
    let name = |end: &Value| end.as_str().unwrap().rsplit("::").next().unwrap().to_string();
    if let Some(messages) = data["messages"].as_array() {
        return messages.iter().map(|m| format!("{} {}", name(&m["from"]), name(&m["to"]))).collect();
    }
    listed(&data["steps"]).iter().map(|step| format!("{} {}", name(&step["from"]), name(&step["name"]))).collect()
}

const TRACES: [(&str, &str); 3] = [("trace_flow", "entry_point"), ("trace_ux", "query"), ("sequence_trace", "query")];

#[test]
fn a_trace_has_every_call_on_the_way() {
    let mut project = Project::new(&[(
        "a.ts",
        "export function start() { left(); right(); }\nexport function left() { end(); }\nexport function right() { end(); left(); }\nexport function end() {}\n",
    )]);
    for (tool, argument) in TRACES {
        let data = project.data(tool, json!({ argument: "start" }));
        let mut steps = step_names(&data);
        steps.sort();
        assert_eq!(steps, ["left end", "right end", "right left", "start left", "start right"], "{tool}");
        assert_eq!((&data["status"], codes(&data).len()), (&json!("complete"), 0), "{tool}: {data}");
    }
}

#[test]
fn a_call_back_is_in_a_trace() {
    let mut project = Project::new(&[("a.ts", "export function ping() { pong(); }\nexport function pong() { ping(); }\n")]);
    for (tool, argument) in TRACES {
        let data = project.data(tool, json!({ argument: "ping" }));
        assert_eq!(step_names(&data), ["ping pong", "pong ping"], "{tool}: {data}");
    }
}

/// At depth 2, `third` calls `first`, which the trace has already
#[test]
fn a_trace_that_leaves_out_a_call_at_its_end_is_partial() {
    let mut project = Project::new(&[(
        "a.ts",
        "export function first() { second(); }\nexport function second() { third(); }\nexport function third() { first(); }\n",
    )]);
    for (tool, argument) in TRACES {
        let data = project.data(tool, json!({ argument: "first", "max_depth": 2 }));
        assert_eq!(step_names(&data), ["first second", "second third"], "{tool}");
        assert_eq!((&data["status"], codes(&data)), (&json!("partial"), vec!["depth_limit_reached"]), "{tool}: {data}");
    }
}

#[test]
fn the_depth_of_a_trace_cuts_where_it_says() {
    let chain: String = (0..12).map(|i| format!("export function s{i}() {{ s{}(); }}\n", i + 1)).collect();
    let mut project = Project::new(&[("a.ts", &format!("{chain}export function s12() {{}}\n"))]);
    for (tool, argument) in TRACES {
        for (depth, status) in [(1, "partial"), (11, "partial"), (12, "complete"), (500, "complete")] {
            let data = project.data(tool, json!({ argument: "s0", "max_depth": depth }));
            assert_eq!((step_names(&data).len(), &data["status"]), (depth.min(12), &json!(status)), "{tool} {depth}");
        }
    }
}

/// 60 callers make a helper, but a table and a route stay what they are
#[test]
fn a_trace_crosses_a_route_and_ends_at_every_table() {
    let callers: String = (0..60).map(|i| format!("export function c{i}(db: any) {{ log(); db.query('SELECT * FROM orders'); }}\n")).collect();
    let mut project = Project::new(&[
        ("api/log.ts", "export function log() { deep(); }\nexport function deep() {}\n"),
        ("api/all.ts", &format!("import {{ log }} from './log';\n{callers}")),
        (
            "api/orders.ts",
            "import { log } from './log';\nexport function save(db: any) { log(); db.query('INSERT INTO orders VALUES (1)'); }\nexport function register(app: any) { app.post('/api/orders', (req: any) => { save(req.db); }); }\n",
        ),
        ("web/Page.tsx", "export function pay() { fetch('/api/orders', { method: 'POST' }); }\nexport function Page() { return <button onClick={pay}>Pay</button>; }\n"),
    ]);
    for (tool, argument) in TRACES {
        let data = project.data(tool, json!({ argument: "pay" }));
        let steps = step_names(&data).join(", ");
        assert!(steps.contains("register save") && steps.contains("save orders"), "{tool}: {steps}\n{data}");
        if tool == "trace_ux" {
            continue;
        }
        assert!(!steps.contains("deep"), "{tool}: {steps}");
        assert_eq!((codes(&data), &data["skipped_helpers"]), (vec!["shared_helpers_skipped"], &json!(1)), "{tool}: {data}");
        assert_eq!(listed(&data["skipped_helper_examples"])[0]["name"], "log", "{tool}");
    }
}

/// `app.post('/api/orders', save)` says what handles the route
#[test]
fn a_trace_that_stops_at_a_route_does_not_call_itself_complete() {
    let mut project = Project::new(&[
        ("api/orders.ts", "export function save(req: any) { req.db.query('INSERT INTO orders VALUES (1)'); }\napp.post('/api/orders', save);\n"),
        ("web/pay.ts", "export function pay() { fetch('/api/orders', { method: 'POST' }); }\n"),
    ]);
    for (tool, argument) in TRACES {
        let data = project.data(tool, json!({ argument: "pay" }));
        assert!(step_names(&data).join(", ").contains("save orders") || data["status"] == "partial", "{tool}: {data}");
    }
}

// ---- Limits

/// 2,000 functions in a ring, each of which calls the next three
fn ring() -> Project {
    let mut files: Vec<(String, String)> = Vec::new();
    for file in 0..40 {
        let text: String = (0..50)
            .map(|i| file * 50 + i)
            .map(|n| format!("export function ring{n}() {{ {} }}\n", (1..=3).map(|k| format!("ring{}();", (n + k) % 2_000)).collect::<String>()))
            .collect();
        files.push((format!("part{file}/ring.ts"), text));
    }
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    Project::new(&files)
}

#[test]
fn a_page_for_offline_use_says_what_it_leaves_out() {
    let mut project = ring();
    let store = project.store();
    let out = project.root.parent().unwrap().join("page.html");
    let report = json!(export_offline_html_to_path(&store, "ring", &out).unwrap());
    let html = fs::read_to_string(&out).unwrap();
    let data = page_data(&html);
    let nodes = data["nodes"].as_array().unwrap().len() as u64;
    let edges = data["edges"].as_array().unwrap().len() as u64;
    let total = rows(&store, "SELECT id FROM nodes WHERE kind NOT IN ('file', 'module')").len() as u64;
    assert!(nodes == total || data.get("left_out").is_some() || data.get("status").is_some(), "{nodes} of {total} symbols, and the page doesn't say so");
    assert_eq!((&report["nodes_exported"], &report["edges_exported"]), (&json!(nodes), &json!(edges)));
}

#[test]
fn a_small_page_for_offline_use_has_everything() {
    let mut project = Project::fixture("polyglot");
    let store = project.store();
    let out = project.root.parent().unwrap().join("page.html");
    let report = json!(export_offline_html_to_path(&store, "all", &out).unwrap());
    let html = fs::read_to_string(&out).unwrap();
    let data = page_data(&html);
    let nodes = data["nodes"].as_array().unwrap().len();
    assert_eq!(report["nodes_exported"], nodes, "the report counts what the page has");
}

#[test]
fn a_search_from_the_command_line_says_that_there_is_more() {
    let mut project = ring();
    project.sync();
    let (_, out, err) = cartographer(&project.root, &["locate", "ring", "--limit", "5"], &[]);
    // 2,000 functions and the 40 files called `ring.ts`.
    assert!(out.contains("2040") || err.contains("2040"), "{out}\n{err}");
}

#[test]
fn a_report_says_what_it_leaves_out() {
    let mut project = ring();
    let store = project.store();
    let modules = rows(&store, "SELECT id FROM communities WHERE level = 1").len();
    let text = generate_bounded_markdown_report(&store, "ring").unwrap();
    let shown = text.matches("\n### ").count();
    assert!(shown <= 20, "{shown}");
    assert_eq!(shown < modules, text.contains("Not all modules are shown"), "{shown} of {modules}\n{text:.1500}");
}

/// Resources have the same limit as tools
#[test]
fn resources_are_as_short_as_answers() {
    let mut project = ring();
    let uris = ["cartographer://arch-map", "cartographer://product-map", "cartographer://capabilities", "cartographer://repos"];
    for uri in uris {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/read", "params": { "uri": uri } });
        let response = project.session.handle_jsonrpc_request(&request).unwrap();
        let text = response["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(text.len() <= cartographer_graph::MAX_ANSWER_CHARS && serde_json::from_str::<Value>(text).is_ok(), "{uri}: {}", text.len());
    }
}

/// One call in 1,200 brackets. Through the command line, because a test has too small a stack for a debug build.
#[test]
fn a_call_that_is_too_deep_to_read_is_not_dropped_in_silence() {
    let deep = format!("export function low() {{}}\nexport function run() {{ {}low(){}; }}\n", "(".repeat(1_200), ")".repeat(1_200));
    let project = Project::new(&[("a.ts", &deep)]);
    let (code, out, err) = cartographer(&project.root, &["index"], &[]);
    assert_eq!(code, 0, "{err}");
    let store = cartographer_store::GraphStore::open(&project.root.join(".cartographer/graph.db")).unwrap();
    let calls = rows(&store, "SELECT src_id FROM edges WHERE kind = 'CALLS'").len() + rows(&store, "SELECT caller_id FROM unresolved_calls").len();
    let is_named = out.contains("a.ts") || err.contains("a.ts") || !rows(&store, "SELECT value FROM meta WHERE value LIKE '%a.ts%'").is_empty();
    assert!(calls > 0 || is_named, "{out}\n{err}");
}

// ---- Names and arguments

#[test]
fn a_word_that_several_have_is_ambiguous_for_every_tool() {
    let mut project = Project::new(&[("a.ts", "export function saveOrder() {}\nexport function saveUser() {}\nexport function other() {}\n")]);
    for (tool, argument) in [("context_pack", "target"), ("impact_analysis", "targets")].into_iter().chain(TRACES) {
        let name = if argument == "targets" { json!(["save"]) } else { json!("save") };
        let data = project.data(tool, json!({ argument: name }));
        let ids: Vec<_> = data["candidates"].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap()).collect();
        assert_eq!((&data["status"], ids), (&json!("ambiguous"), vec!["function::a.ts::saveUser", "function::a.ts::saveOrder"].into_iter().rev().collect()), "{tool}: {data}");
        assert_eq!(data["candidates_total"], 2, "{tool}");
    }
    for (tool, arguments) in [
        ("annotate", json!({ "target_id": "save", "body": "x" })),
        ("link_nodes", json!({ "src_id": "save", "dst_id": "other", "source_file": "a.ts", "line": 1, "verified_commit": "NO_GIT" })),
        ("link_nodes", json!({ "src_id": "other", "dst_id": "save", "source_file": "a.ts", "line": 1, "verified_commit": "NO_GIT" })),
    ] {
        let answer = project.ask(tool, arguments).map(|a| a["data"]["status"].clone());
        assert!(answer.as_ref().map_or(true, |status| status == "ambiguous"), "{tool}: {answer:?}");
    }
}

#[test]
fn the_same_name_in_two_files_is_told() {
    let mut project = Project::new(&[("a.ts", "export function save() {}\n"), ("b.ts", "export function save() {}\n")]);
    for (tool, argument) in [("context_pack", "target"), ("impact_analysis", "targets")].into_iter().chain(TRACES) {
        let name = if argument == "targets" { json!(["save"]) } else { json!("save") };
        let data = project.data(tool, json!({ argument: name }));
        let told = data["status"] == "ambiguous" || data["match"].to_string().contains("function::b.ts::save");
        assert!(told, "{tool}: {data}");
    }
}

/// What can't be a list of names must not read as "nothing depends on it"
#[test]
fn impact_refuses_targets_that_it_can_not_read() {
    let mut project = Project::fixture("product-demo");
    let good = "function::api/orders.ts::saveOrderRecord";
    for targets in [json!(good), json!([]), json!([5]), json!([good, 5]), json!([good, "nothingLikeIt"]), json!({ "a": good }), Value::Null] {
        let answer = project.ask("impact_analysis", json!({ "targets": targets }));
        let complete = answer.as_ref().is_ok_and(|a| a["data"]["status"] == "complete");
        let all_named = targets == json!(good) && answer.as_ref().is_ok_and(|a| a["data"]["targets"] == json!([good]));
        assert!(!complete || all_named, "{targets}: {answer:?}");
    }
}

/// A number written as a text or with a point is what other programs send
#[test]
fn a_number_that_is_not_understood_is_not_ignored_in_silence() {
    let mut project = ring();
    for number in [json!("3"), json!(3.0)] {
        let answer = project.ask("locate", json!({ "query": "ring", "limit": number }));
        let sent = answer.as_ref().map_or(0, |a| entries(&a["data"]));
        assert!(answer.is_err() || sent == 3, "{number}: {sent} hits");
    }
}

#[test]
fn an_unknown_level_or_intent_is_not_ignored_in_silence() {
    let mut project = Project::fixture("product-demo");
    let domains = project.data("arch_map", json!({}));
    let wrong = project.ask("arch_map", json!({ "level": "modulez" }));
    assert!(wrong.is_err() || wrong.as_ref().unwrap()["data"] != domains, "{wrong:?}");
}

// ---- Impact

#[test]
fn impact_counts_what_its_limit_cuts() {
    let callers: String = (0..30).map(|i| format!("export function user{i}() {{ low(); }}\nfunction testUser{i}() {{ user{i}(); }}\n")).collect();
    let mut project = Project::new(&[("low.ts", "export function low() {}\n"), ("a.test.ts", &format!("import {{ low }} from './low';\n{callers}"))]);
    let all = project.data("impact_analysis", json!({ "targets": ["low"], "limit": 10_000 }));
    let lists = ["affected_symbols", "affected_files", "tests_to_run"];
    for limit in [0, 1, 7] {
        let cut = project.data("impact_analysis", json!({ "targets": ["low"], "limit": limit }));
        assert_eq!((&cut["status"], &cut["totals"]), (&json!("partial"), &all["totals"]), "{limit}: {cut}");
        for list in lists {
            let [sent, whole] = [&cut, &all].map(|data| entries(&data[list]));
            assert_eq!(sent + cut["omitted"][list].as_u64().unwrap_or(0), whole, "{limit} {list}: {cut}");
        }
        assert_eq!(cut["affected_symbols_by_depth"], all["affected_symbols_by_depth"], "{limit}");
    }
}

#[test]
fn a_test_as_far_as_it_says_is_found() {
    let chain: String = (1..=40).map(|i| format!("export function s{i}() {{ s{}(); }}\n", i - 1)).collect();
    let mut project = Project::new(&[("a.ts", &format!("export function s0() {{}}\n{chain}"))]);
    let far = project.data("impact_analysis", json!({ "targets": ["s0"], "max_depth": 1 }))["tests_max_depth"].as_i64().unwrap();
    for (distance, found) in [(far, true), (far + 1, false)] {
        project.write("a.test.ts", format!("import {{ s{0} }} from './a';\nexport function testIt() {{ s{0}(); }}\n", distance - 1));
        let data = project.data("impact_analysis", json!({ "targets": ["s0"], "max_depth": 1 }));
        assert_eq!(listed(&data["tests_to_run"]).len(), usize::from(found), "{distance}: {data}");
        assert_eq!(data["no_tests_reason"]["code"] == "no_test_within_depth", !found, "{data}");
        assert_eq!(data["status"], "partial", "{data}");
    }
}

#[test]
fn members_are_counted_once_and_named_apart() {
    let mut project = Project::new(&[
        ("shop.ts", "export class Shop {\n  open() {}\n  close() {}\n}\nexport function alone() {}\n"),
        ("main.ts", "import { Shop, alone } from './shop';\nexport function run() { const s = new Shop(); s.open(); s.close(); alone(); }\n"),
    ]);
    let class = project.data("impact_analysis", json!({ "targets": ["class::shop.ts::Shop"] }));
    assert_eq!((&class["members_included"], &class["targets"]), (&json!(2), &json!(["class::shop.ts::Shop"])), "{class}");
    // Named with its own member, or twice
    for targets in [json!(["class::shop.ts::Shop", "open"]), json!(["class::shop.ts::Shop", "class::shop.ts::Shop"])] {
        let data = project.data("impact_analysis", json!({ "targets": targets }));
        let symbols = listed_field(&data["affected_symbols"], "node_id");
        assert_eq!(symbols, ["function::main.ts::run"], "{targets}: {data}");
    }
    let file = project.data("impact_analysis", json!({ "targets": ["shop.ts"] }));
    assert_eq!(file["members_included"], 4, "{file}");
}

//! The MCP tools, the HTTP server, the command line, the offline page and the files that people edit
//! tell the same facts.

use crate::limits::{checked, counted};
use crate::server::{get, request, serve};
use crate::support::*;
use cartographer_cli::http::ServerHandle;
use cartographer_graph::policy::load_policy;
use cartographer_graph::{append_product_link, load_knowledge_manifest, render_offline_html, save_knowledge_manifest};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;

const SAVE: &str = "function::api/orders.ts::saveOrderRecord";

/// Tool with its arguments, path of the HTTP API with its parameters, and command line
type Question = (&'static str, Value, &'static str, Vec<(&'static str, &'static str)>, Vec<&'static str>);

fn questions(symbol: &'static str, ticket: &'static str) -> Vec<Question> {
    vec![
        ("arch_map", json!({}), "arch", vec![], vec!["arch"]),
        ("arch_map", json!({ "level": "modules" }), "arch", vec![("level", "modules")], vec!["arch", "--level", "modules"]),
        ("product_map", json!({}), "product", vec![], vec!["product"]),
        ("capabilities", json!({}), "capabilities", vec![], vec!["capabilities"]),
        ("locate", json!({ "query": "order", "limit": 20 }), "locate", vec![("q", "order"), ("limit", "20")], vec!["locate", "order", "--limit", "20"]),
        ("impact_analysis", json!({ "targets": [symbol], "max_depth": 4, "limit": 50 }), "impact", vec![("target", symbol), ("depth", "4"), ("limit", "50")], vec!["impact", symbol, "--depth", "4", "--limit", "50"]),
        ("trace_flow", json!({ "entry_point": symbol }), "trace", vec![("entry", symbol)], vec!["trace", symbol]),
        ("trace_ux", json!({ "query": symbol }), "trace-ux", vec![("q", symbol)], vec!["trace-ux", symbol]),
        ("sequence_trace", json!({ "query": symbol }), "sequence", vec![("q", symbol)], vec!["sequence", symbol]),
        ("ticket_context", json!({ "query": ticket }), "ticket", vec![("q", ticket)], vec!["ticket", ticket]),
        ("design_drift", json!({}), "design-drift", vec![], vec!["design-drift"]),
        ("feature_coverage", json!({}), "feature-coverage", vec![], vec!["feature-coverage"]),
        ("data_erd_map", json!({}), "data-erd", vec![], vec!["erd"]),
        ("graph_diff", json!({ "base_snapshot": "before" }), "diff", vec![("base", "before")], vec!["diff", "before"]),
    ]
}

fn encoded(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

fn over_http(server: &ServerHandle, path: &str, parameters: &[(&str, &str)]) -> (u16, Value) {
    let query: Vec<_> = parameters.iter().map(|(key, value)| format!("{key}={}", encoded(value))).collect();
    let (status, body) = request(server, "GET", &format!("/api/{path}?{}", query.join("&")), "");
    (status, serde_json::from_str(&body).unwrap_or_else(|e| panic!("{path}: {e}: {body:.200}")))
}

/// Without the empty fields that the MCP tools leave out
fn facts(mut value: Value) -> Value {
    cartographer_graph::drop_empty_fields(&mut value);
    value
}

#[test]
fn tools_http_and_the_command_line_say_the_same() {
    for (fixture, symbol, ticket) in [("product-demo", SAVE, "LARK-88"), ("polyglot", "validateOrder", "none")] {
        let mut project = Project::fixture(fixture);
        project.store().save_snapshot("before", "HEAD").unwrap();
        project.write("extra/more.ts", "export function more() { less(); }\nexport function less() {}\n");
        let server = serve(&mut project);
        for (tool, arguments, path, parameters, command) in questions(symbol, ticket) {
            let answer = project.ask(tool, arguments).unwrap()["data"].take();
            let (status, http) = over_http(&server, path, &parameters);
            let (code, out, err) = cartographer(&project.root, &command, &[]);
            if answer["status"] == "not_found" {
                assert_eq!((tool, status != 200, code != 0), ("ticket_context", true, true), "{http} {out} {err}");
                continue;
            }
            assert_eq!((status, code), (200, 0), "{tool}: {http} {err}");
            assert_eq!(facts(http), answer, "{tool} over HTTP");
            assert_eq!(facts(serde_json::from_str(&out).unwrap()), answer, "{tool} on the command line");
        }
        server.shutdown();
    }
}

#[test]
fn the_context_of_a_symbol_is_the_same_everywhere() {
    let mut project = Project::fixture("product-demo");
    project.data("annotate", json!({ "target_id": SAVE, "body": "keep" }));
    let server = serve(&mut project);
    let pack = project.data("context_pack", json!({ "target": SAVE, "token_budget": 6000 }));
    let (_, ego) = over_http(&server, "ego", &[("id", SAVE)]);
    let (_, out, _) = cartographer(&project.root, &["context", SAVE, "--budget", "6000"], &[]);
    let command: Value = serde_json::from_str(&out).unwrap();
    for list in ["callers", "callees", "tests", "annotations", "target"] {
        assert_eq!(facts(command[list].clone()), pack[list], "{list}");
        assert_eq!(facts(ego["context_pack"][list].clone()), pack[list], "{list} over HTTP");
    }
    server.shutdown();
}

#[test]
fn what_is_not_there_is_refused_everywhere() {
    let mut project = Project::fixture("product-demo");
    let server = serve(&mut project);
    for (path, parameter, command) in [("impact", "target", "impact"), ("trace", "entry", "trace"), ("trace-ux", "q", "trace-ux"), ("sequence", "q", "sequence"), ("ticket", "q", "ticket"), ("ego", "id", "context"), ("diff", "base", "diff")] {
        let (status, body) = over_http(&server, path, &[(parameter, "nothingLikeThis")]);
        assert!(status != 200 && body["error"].as_str().unwrap().contains("nothingLikeThis"), "{path}: {status} {body}");
        let (code, _, err) = cartographer(&project.root, &[command, "nothingLikeThis"], &[]);
        assert!(code != 0 && err.contains("nothingLikeThis"), "{command}: {code} {err}");
    }
    server.shutdown();
}

fn twelve() -> Project {
    let text: String = (0..12).map(|i| format!("export function pay{i}() {{}}\n")).collect();
    Project::new(&[("a.ts", &text)])
}

#[test]
fn a_cut_search_says_how_many_match_everywhere() {
    let mut project = twelve();
    let answer = project.ask("locate", json!({ "query": "pay", "limit": 5 })).unwrap();
    assert_eq!(answer["matches_total"], 12);

    let server = serve(&mut project);
    let hits = get(&server, "/api/locate?q=pay&limit=5");
    assert_eq!((hits.status, entries(&hits.json()), hits.header("X-Matches-Total")), (200, 5, Some("12")));
    server.shutdown();

    let said = |limit: &str| cartographer(&project.root, &["locate", "pay", "--limit", limit], &[]).2;
    assert!(said("5").contains("12 match, and 5 of them"), "{}", said("5"));
    assert_eq!(said("12"), "");
}

#[test]
fn a_name_that_is_not_there_has_its_candidates_over_http_too() {
    let mut project = twelve();
    let from_tool = project.ask("impact_analysis", json!({ "targets": ["payLater"] })).unwrap()["data"].take();
    let server = serve(&mut project);
    let refused = get(&server, "/api/impact?target=payLater");
    let (status, mut body) = (refused.status, refused.json());
    assert_eq!((status, body["status"].as_str()), (404, Some("not_found")));
    assert!(body["error"].take().as_str().unwrap().contains("payLater"));
    body.as_object_mut().unwrap().remove("error");
    assert_eq!(body, from_tool);

    let unknown = get(&server, "/api/diff?base=nope");
    let (status, unknown) = (unknown.status, unknown.json());
    assert_eq!((status, &unknown["status"], &unknown["saved_snapshots"]), (404, &json!("not_found"), &json!([])));
    server.shutdown();
}

#[test]
fn wrong_values_are_refused_with_the_allowed_ones() {
    let mut project = twelve();
    let server = serve(&mut project);
    for (target, allowed) in [
        ("/api/arch?level=modulez", "`modules`"),
        ("/api/impact?target=pay1&depth=x", "a whole number of at least 0"),
        ("/api/ego?id=pay1&depth=9", "from 1 to 2"),
        ("/api/locate?q=pay&limit=-1", "a whole number of at least 0"),
        ("/api/locate?q=pay&kind=nope", "`function`"),
    ] {
        let refused = get(&server, target);
        let (status, body) = (refused.status, refused.json());
        assert!(status == 400 && body["error"].as_str().unwrap().contains(allowed), "{target}: {status} {body}");
    }
    assert_eq!(get(&server, "/api/impact?target=pay1&depth=3.0").status, 200);
    server.shutdown();

    for (args, allowed) in [
        (&["arch", "--level", "modulez"] as &[_], "`modules`"),
        (&["context", "pay1", "--intent", "dance"], "`refactor`"),
        (&["context", "pay1", "--budget", "9000"], "500..=6000"),
        (&["overview", "--max-nodes", "5"], "10..=500"),
        (&["pr-walkthrough", "--format", "pdf"], "md"),
    ] {
        let (code, _, said) = cartographer(&project.root, args, &[]);
        assert!(code != 0 && said.contains(allowed), "{args:?}: {said}");
    }

    let error = project.ask("arch_map", json!({ "level": "modulez" })).unwrap_err();
    assert!(error.contains("`domains`, `modules`"), "{error}");
    assert!(project.ask("capabilities", json!({ "repo": ["a"] })).unwrap_err().contains("`repo` must be a text"));
    let replaced = project.ask("full_graph_overview", json!({ "max_nodes": 9000, "scop": "a" })).unwrap();
    assert_eq!(codes(&replaced), ["argument_replaced", "unknown_argument"], "{replaced}");
}

/// 400 features with a ticket and a design each, 300 buttons, 300 events and 120 KB of names
fn large() -> Project {
    let mut project = Project::empty();
    let features: Vec<Value> = (0..400)
        .map(|i| json!({ "id": format!("feature-{i}"), "name": format!("Feature number {i}"), "tickets": [format!("ENG-{i}")], "designs": [{ "name": format!("Design {i}"), "provider": "figma", "url": format!("https://www.figma.com/design/X{i}/Y") }], "flags": [format!("flag_{i}")], "selectors": { "symbols": ["emitAll"] } }))
        .collect();
    project.write(".cartographer/product.yaml", json!({ "version": 1, "features": features }).to_string());
    let buttons: String = (0..300).map(|i| format!("<button data-testid=\"button-{i}\">Press {i}</button>\n")).collect();
    project.write("web/Page.tsx", format!("export function Page() {{ return <div>{buttons}</div>; }}\n"));
    let events: String = (0..300).map(|i| format!("export function emit{i}(bus: any) {{ bus.emit('event.number{i}', 1); }}\nexport function on{i}(bus: any) {{ bus.on('event.number{i}', () => {{}}); }}\n")).collect();
    project.write("api/events.ts", format!("{events}export function emitAll() {{}}\n"));
    project.sync();
    project
}

#[test]
fn what_an_answer_cuts_is_what_http_has_more() {
    let mut project = large();
    let server = serve(&mut project);
    let mut cut = 0;
    for (tool, arguments, path, parameters) in [
        ("product_map", json!({}), "product", vec![]),
        ("feature_coverage", json!({}), "feature-coverage", vec![]),
        ("design_drift", json!({}), "design-drift", vec![]),
        ("data_erd_map", json!({}), "data-erd", vec![]),
        ("trace_ux", json!({ "query": "Page" }), "trace-ux", vec![("q", "Page")]),
        ("sequence_trace", json!({ "query": "Page" }), "sequence", vec![("q", "Page")]),
        ("ticket_context", json!({ "query": "ENG-7" }), "ticket", vec![("q", "ENG-7")]),
        ("impact_analysis", json!({ "targets": ["emitAll"], "limit": 100_000 }), "impact", vec![("target", "emitAll")]),
        ("capabilities", json!({}), "capabilities", vec![]),
    ] {
        let answer = checked(&mut project, tool, arguments);
        let (status, all) = over_http(&server, path, &parameters);
        assert_eq!(status, 200, "{tool}: {all}");
        for (key, list) in all.as_object().unwrap().iter().filter_map(|(key, value)| Some((key, value.as_array()?))) {
            let total = entries(&json!(list)) + all["left_out"]["items"][key].as_u64().unwrap_or(0);
            assert_eq!(counted(&answer, key), total, "{tool} {key}: {}", answer["left_out"]);
        }
        cut += usize::from(answer.get("left_out").is_some());
    }
    assert!(cut >= 4, "{cut} answers were cut");
    server.shutdown();
}

// ---- The offline page

/// The graph inside an offline page
pub fn page_data(html: &str) -> Value {
    let start = html.find("DATA=").unwrap() + 5;
    serde_json::Deserializer::from_str(&html[start..]).into_iter::<Value>().next().unwrap().unwrap()
}

#[test]
fn the_offline_page_has_the_symbols_and_links_of_the_graph() {
    for fixture in ["polyglot", "product-demo"] {
        let mut project = Project::fixture(fixture);
        #[cfg(unix)]
        let odd_path = "web/odd <b>&\"'.tsx";
        #[cfg(not(unix))]
        let odd_path = "web/odd [b]&'.tsx";
        project.write(odd_path, "export function Odd() { return <button aria-label=\"<img src=x onerror=alert(1)>\">x</button>; }\n");
        let store = project.store();
        let data = page_data(&render_offline_html(&store, "t").unwrap());
        let nodes: Vec<&str> = data["nodes"].as_array().unwrap().iter().map(|n| n["id"].as_str().unwrap()).collect();
        let found: BTreeSet<String> = nodes.iter().map(|id| id.to_string()).collect();
        assert_eq!(found.len(), nodes.len());
        let expected = rows(&store, "SELECT id FROM nodes WHERE kind NOT IN ('file', 'module')");
        assert_eq!(difference(&expected, &found), "", "{fixture}");
        let end = |edge: &Value, i: usize| nodes[edge[i].as_u64().unwrap() as usize];
        let links: BTreeSet<String> = data["edges"].as_array().unwrap().iter().map(|e| format!("{} {} {} {}", end(e, 0), e[2].as_str().unwrap(), end(e, 1), e[3].as_str().unwrap())).collect();
        let expected = rows(
            &store,
            "SELECT src_id || ' ' || e.kind || ' ' || dst_id || ' ' || provenance FROM edges e JOIN nodes a ON a.id = src_id JOIN nodes b ON b.id = dst_id
             WHERE e.kind <> 'CONTAINS' AND src_id <> dst_id AND a.kind NOT IN ('file', 'module') AND b.kind NOT IN ('file', 'module')",
        );
        assert_eq!(difference(&expected, &links), "", "{fixture}");
    }
}

/// `b.ts` calls `run` outside of any function, so the call belongs to the file
#[test]
fn the_offline_page_does_not_hide_the_links_of_files() {
    let mut project = Project::new(&[("a.ts", "export function run() {}\n"), ("b.ts", "import { run } from './a';\nrun();\n")]);
    let store = project.store();
    let calls = rows(&store, "SELECT src_id FROM edges WHERE kind = 'CALLS'");
    assert_eq!(calls.into_iter().collect::<Vec<_>>(), ["file::b.ts"]);
    let data = page_data(&render_offline_html(&store, "t").unwrap());
    assert!(!data["edges"].as_array().unwrap().is_empty() || data.get("left_out").is_some(), "nothing calls `run`: {data}");
}

// ---- Files that people edit

const NOTES: &str = r#"# Read by the whole team
version: 1
concepts:
  # Ask Mia before you change this
  - id: concept::one
    kind: decision
    name: "Yes: a name # with marks"
    summary: |
      First line

        indented: line
      last
    why: "1.0"
    rejected: 'null'
    if_broken: "~"
    source: https://example.com/?a=b#c
    source_file: a.ts
    line: 1
    verified_commit: "0012345"
    author: "007"
    approved: true
    stale: true
    stale_reason: moved
    updated_at: 5
    reviewers: [mia, "on"]
links:
  - { id: link::one, src_id: "function::a.ts::run", dst_id: "function::a.ts::all", kind: RELATED, rationale: old name, source_file: a.ts, line: 2, verified_commit: "1e5", weight: 0.10 }
team: "no"
"#;

#[test]
fn knowledge_survives_loading_and_saving() {
    let project = Project::new(&[(".cartographer/knowledge.yaml", NOTES)]);
    let first = load_knowledge_manifest(&project.root).unwrap();
    let concept = json!(first.concepts[0]);
    assert_eq!(
        [&concept["why"], &concept["rejected"], &concept["if_broken"], &concept["verified_commit"], &concept["author"]],
        [&json!("1.0"), &json!("null"), &json!("~"), &json!("0012345"), &json!("007")]
    );
    assert_eq!(concept["summary"], "First line\n\n  indented: line\nlast\n");
    assert_eq!((&json!(first.links[0])["why"], &json!(first.links[0])["verified_commit"]), (&json!("old name"), &json!("1e5")));
    for _ in 0..3 {
        save_knowledge_manifest(&project.root, &load_knowledge_manifest(&project.root).unwrap()).unwrap();
        assert_eq!(json!(load_knowledge_manifest(&project.root).unwrap()), json!(first));
    }
}

#[test]
fn texts_of_any_kind_survive_as_notes() {
    let mut project = Project::new(&[("a.ts", "export function run() {}\n")]);
    let texts = ["null", "~", "yes", "1e3", "0x1F", "- item", "# not a comment", "a: b", " spaces ", "\ttab", "line\r\nline", "\u{0}\u{7}", "one\u{2028}two", "'\"\\", "{}", "...", "---", "|", ">", "%TAG", "@x", "`x`", "!!int 5", "&a *a", "é\u{301}\u{1F600}", "trailing\n\n\n"];
    for text in texts {
        project.data("annotate", json!({ "target_id": "run", "body": text }));
    }
    let saved = cartographer_graph::knowledge::load_annotations(&project.root).unwrap();
    let saved: Vec<String> = saved.into_iter().map(|note| note.body).collect();
    let mut missing: Vec<_> = texts.iter().filter(|text| !saved.iter().any(|s| s == *text)).collect();
    // Space around a text may go
    missing.retain(|text| !saved.iter().any(|s| s == text.trim()));
    assert!(missing.is_empty(), "{missing:?} of {saved:?}");
}

/// What a person wrote for others stays when a tool adds an entry
#[test]
fn comments_survive_a_new_entry() {
    let manifest = "# Owned by the payments team\nversion: 1\nfeatures:\n  # Do not rename: the app reads this id\n  - id: pay\n    name: Pay\n";
    let project = Project::new(&[("a.ts", "export function run() {}\n"), (".cartographer/product.yaml", manifest), (".cartographer/knowledge.yaml", NOTES)]);
    append_product_link(&project.root, "pay", "Pay", Some("run"), None, None).unwrap();
    save_knowledge_manifest(&project.root, &load_knowledge_manifest(&project.root).unwrap()).unwrap();
    let [product, knowledge] = ["product.yaml", "knowledge.yaml"].map(|file| fs::read_to_string(project.root.join(".cartographer").join(file)).unwrap());
    assert!(product.contains("Do not rename") && knowledge.contains("Ask Mia"), "{product}\n{knowledge}");
}

#[test]
fn a_note_leaves_the_rest_of_its_file_alone() {
    let mut project = twelve();
    let root = project.root.clone();
    let mut save = |name: &str| {
        let concept = json!({ "name": name, "summary": "Pays.", "source_file": "a.ts", "line": 1, "verified_commit": "NO_GIT" });
        project.ask("upsert_concept", concept).unwrap();
    };
    save("One");
    let file = root.join(".cartographer/knowledge.yaml");
    let commented = format!("# Ours\n{}", fs::read_to_string(&file).unwrap().replace("  name: One\n", "  name: One # keep\n"));
    fs::write(&file, &commented).unwrap();
    save("Two");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("# Ours\n") && text.contains("  name: One # keep\n") && text.contains("name: Two"), "{text}");
}

#[test]
fn a_policy_survives_loading_and_saving() {
    let policy = "version: 1\nmax_cycles: 0\nfail_on_design_drift: true\nmin_e2e_coverage: 0.25\nmin_confidence: 0.85\nforbid_paths:\n  - { name: 'a: b # c', from: 'web/**', to: \"db/**\", max_depth: 7, min_confidence: 0.5, allow_empty: true }\n  - { name: second, from: kind:route, to: x }\n";
    let project = Project::new(&[(".cartographer/policy.yaml", policy)]);
    let load = || json!(load_policy(&project.root, None).unwrap().1);
    let first = load();
    assert_eq!((&first["max_cycles"], &first["min_e2e_coverage"], &first["forbid_paths"][0]["max_depth"]), (&json!(0), &json!(0.25), &json!(7)));
    assert_eq!((&first["forbid_paths"][0]["name"], &first["forbid_paths"][1]["from"]), (&json!("a: b # c"), &json!("kind:route")));
    project.write(".cartographer/policy.yaml", first.to_string());
    assert_eq!(load(), first);
}

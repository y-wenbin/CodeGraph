//! Every answer is at most `MAX_ANSWER_CHARS` long, valid and sent once, and its counts add up.

use crate::support::*;
use cartographer_graph::{sync_tickets_from_file, MAX_ANSWER_CHARS};
use serde_json::{json, Value};

/// Tools whose answer depends on one named node
const NAMED: [&str; 6] = ["context_pack", "impact_analysis", "trace_flow", "trace_ux", "sequence_trace", "locate"];

const FILES: usize = 60;
const CALLERS_PER_FILE: usize = 50;

/// A function with 3,000 callers and 60 tests, a function that calls 400 others, and 100 KB of text
fn hub() -> Project {
    let long = "Pays for everything at once. ".repeat(3_600);
    let mut project = Project::new(&[
        ("src/hub.ts", &format!("/** {long} */\nexport function chargeAll() {{}}\n")),
        (".cartographer/product.yaml", &format!("version: 1\nfeatures:\n  - {{ id: pay, name: Pay, description: '{long}', tickets: [ENG-1], selectors: {{ symbols: [chargeAll] }} }}\n")),
    ]);
    for file in 0..FILES {
        let callers: String = (0..CALLERS_PER_FILE)
            .map(|i| format!("export function caller{file}x{i}(db: any) {{ chargeAll(); return db.query('SELECT * FROM table{file} JOIN ledger'); }}\n"))
            .collect();
        project.write(&format!("part{file}/calls.ts"), format!("import {{ chargeAll }} from '../src/hub';\n{callers}"));
        project.write(&format!("part{file}/calls.test.ts"), format!("import {{ chargeAll }} from '../src/hub';\nfunction testCharge{file}() {{ chargeAll(); }}\n"));
    }
    let steps: String = (0..400).map(|i| format!("export function step{i}() {{}}\n")).collect();
    let calls: String = (0..400).map(|i| format!("step{i}(); ")).collect();
    project.write("src/steps.ts", format!("{steps}export function runAll() {{ {calls} }}\n"));
    let mut store = project.store();
    store.save_snapshot("empty", "HEAD").unwrap();
    store.conn().execute("DELETE FROM snapshot_edges WHERE snapshot_name = 'empty'", []).unwrap();
    project.write("tickets.json", json!([{ "id": "ENG-1", "title": "Pay", "acceptance_criteria": long }]).to_string());
    sync_tickets_from_file(&project.root, &mut store, &project.root.join("tickets.json"), "jira", None).unwrap();
    project.data("annotate", json!({ "target_id": "chargeAll", "body": long }));
    project
}

fn largest(tool: &str, id: &str) -> Value {
    json!({
        "target": id, "targets": [id], "entry_point": id, "query": id, "base_snapshot": "empty",
        "limit": 1_000_000, "max_depth": if tool == "impact_analysis" { 12 } else { 1_000 }, "max_nodes": u64::MAX, "token_budget": u64::MAX,
        "source_file": "src/hub.ts", "line": 1, "verified_commit": "NO_GIT", "name": "Note", "summary": "Text",
        "target_id": id, "body": "Text", "src_id": id, "dst_id": id,
    })
}

/// The answer, after checking its limits and its counts
pub fn checked(project: &mut Project, tool: &str, arguments: Value) -> Value {
    let response = project.call(tool, arguments);
    let result = &response["result"];
    assert_eq!(result["content"].as_array().map(Vec::len), Some(1), "{tool}: {response}");
    assert!(result.get("structuredContent").is_none(), "{tool} sends its answer twice");
    let len = result["content"][0]["text"].as_str().unwrap().len();
    assert!(len <= MAX_ANSWER_CHARS, "{tool}: {len}");
    let answer = answer(&response).unwrap_or_else(|error| json!({ "error": error }));
    for left_out in [&answer["left_out"], &answer["data"]["left_out"]].into_iter().filter(|l| !l.is_null()) {
        let counted: u64 = left_out["items"].as_object().unwrap().values().map(|n| n.as_u64().unwrap()).sum();
        assert!(counted > 0 && left_out["total"] == counted, "{tool}: {left_out}");
    }
    answer
}

/// Entries of a list that were sent plus those that are said to be missing
pub fn counted(answer: &Value, list: &str) -> u64 {
    let entries = answer["data"].pointer(&format!("/{}", list.replace('.', "/"))).map_or(0, entries);
    let own = &answer["data"]["left_out"]["items"][list];
    let outer = &answer["left_out"]["items"][format!("data.{list}").trim_end_matches('.')];
    entries + own.as_u64().unwrap_or(0) + outer.as_u64().unwrap_or(0) + answer["data"]["omitted"][list].as_u64().unwrap_or(0)
}

fn count(project: &mut Project, sql: &str) -> u64 {
    project.store().conn().query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap() as u64
}

#[test]
fn every_tool_answers_for_every_symbol_with_the_largest_arguments() {
    for fixture in ["polyglot", "product-demo"] {
        let mut project = Project::fixture(fixture);
        let ids: Vec<String> = project.store().list_nodes().unwrap().into_iter().map(|n| n.id).collect();
        for tool in tool_names() {
            let is_named = NAMED.contains(&tool.as_str());
            for id in ids.iter().take(if is_named { usize::MAX } else { 1 }) {
                let answer = checked(&mut project, &tool, largest(&tool, id));
                assert!(!is_named || answer.get("error").is_none(), "{tool} {id}: {answer}");
            }
        }
    }
}

#[test]
fn what_is_left_out_of_a_large_graph_is_counted() {
    let mut project = hub();
    let hub_id = "function::src/hub.ts::chargeAll";
    for tool in tool_names() {
        for arguments in [largest(&tool, hub_id), json!({ "target": hub_id, "targets": [hub_id], "entry_point": hub_id, "query": hub_id, "base_snapshot": "empty" })] {
            checked(&mut project, &tool, arguments);
        }
    }

    let callers = count(&mut project, "SELECT count(DISTINCT src_id) FROM edges WHERE kind = 'CALLS' AND dst_id = 'function::src/hub.ts::chargeAll'");
    assert_eq!(callers, (FILES * (CALLERS_PER_FILE + 1)) as u64);
    let pack = checked(&mut project, "context_pack", json!({ "target": hub_id }));
    assert_eq!(counted(&pack, "callers"), callers);
    let tests = count(&mut project, "SELECT count(*) FROM edges WHERE kind = 'TESTS' AND dst_id = 'function::src/hub.ts::chargeAll'");
    assert_eq!((tests, counted(&pack, "tests")), (FILES as u64, tests));

    // The file that contains the function does not depend on it
    let dependents = count(&mut project, "SELECT count(DISTINCT src_id) FROM edges WHERE kind <> 'CONTAINS' AND dst_id = 'function::src/hub.ts::chargeAll'");
    for limit in [1, 50, 100_000] {
        let impact = checked(&mut project, "impact_analysis", json!({ "targets": [hub_id], "max_depth": 1, "limit": limit }));
        assert_eq!(counted(&impact, "affected_symbols"), dependents, "limit {limit}: {}", impact["left_out"]);
        assert_eq!(impact["data"]["totals"]["affected_symbols"], dependents);
        assert_eq!(counted(&impact, "tests_to_run"), tests, "limit {limit}");
        let is_limited = impact["data"]["reasons"].to_string().contains("entries_truncated");
        assert_eq!(is_limited, limit < 100_000, "{limit}");
    }

    let tables = count(&mut project, "SELECT count(*) FROM nodes WHERE kind = 'table'");
    let erd = checked(&mut project, "data_erd_map", json!({}));
    assert_eq!((tables, counted(&erd, "tables")), (FILES as u64 + 1, tables), "{}", erd["left_out"]);

    let edges = count(&mut project, "SELECT count(*) FROM (SELECT DISTINCT src_id, dst_id, kind FROM edges)");
    let diff = checked(&mut project, "graph_diff", json!({ "base_snapshot": "empty" }));
    assert_eq!(counted(&diff, "diff.added_edges"), edges);

    let steps = checked(&mut project, "trace_flow", json!({ "entry_point": "runAll" }));
    assert_eq!(counted(&steps, "steps"), 400);

    for limit in [10, 5_000] {
        let hits = checked(&mut project, "locate", json!({ "query": "caller", "limit": limit }));
        let sent = entries(&hits["data"]);
        let missing = hits["left_out"]["items"]["data"].as_u64().unwrap_or(0);
        assert_eq!(sent + missing, limit.min((FILES * CALLERS_PER_FILE) as u64), "{}", hits["left_out"]);
    }

    let text = "SELECT length(docstring) FROM nodes WHERE id = 'ticket::ENG-1'";
    assert!(count(&mut project, text) > 100_000);
    let ticket = checked(&mut project, "ticket_context", json!({ "query": "ENG-1" }));
    assert!(ticket["left_out"]["items"]["data.ticket.docstring"] == 1, "{}", ticket["left_out"]);
}

#[test]
fn unusual_numbers_are_answered() {
    let mut project = Project::fixture("product-demo");
    let numbers = [json!(0), json!(1), json!(-1), json!(u64::MAX), json!(1e30), json!(0.5), json!("2000"), json!([]), Value::Null];
    for number in &numbers {
        let id = "function::api/orders.ts::saveOrderRecord";
        let pack = checked(&mut project, "context_pack", json!({ "target": id, "token_budget": number }));
        assert_eq!(pack["data"]["target"]["id"], id, "{number}: {pack}");
        for tool in ["trace_flow", "trace_ux", "sequence_trace", "full_graph_overview"] {
            let answer = checked(&mut project, tool, json!({ "entry_point": id, "query": id, "max_depth": number, "max_nodes": number }));
            assert!(answer["data"].is_object(), "{tool} {number}: {answer}");
        }
    }
}

#[test]
fn a_huge_limit_is_answered() {
    let hits = Project::fixture("product-demo").data("locate", json!({ "query": "saveOrderRecord", "limit": u64::MAX }));
    assert_eq!(listed(&hits)[0]["name"], "saveOrderRecord");
}

#[test]
fn a_kind_is_found_behind_many_others() {
    let mut project = Project::new(&[("a.ts", &(0..200).map(|i| format!("export function charge{i}() {{ charge(); }}\n")).collect::<String>())]);
    project.write("b.ts", "/** Everything about how to charge. */\nexport class PaymentService {}\n");
    let hits = project.data("locate", json!({ "query": "charge", "kind": "class" }));
    assert_eq!(entries(&hits), 1, "{hits}");
}

#[test]
fn maps_say_that_there_is_more() {
    let mut project = hub();
    let domains = count(&mut project, "SELECT count(*) FROM communities WHERE level = 0");
    assert!(domains > 20, "{domains}");
    let map = checked(&mut project, "arch_map", json!({}));
    assert_eq!(counted(&map, "domains"), domains);
}

#[test]
fn a_trace_mentions_the_hubs_it_skips() {
    let trace = checked(&mut hub(), "trace_flow", json!({ "entry_point": "caller0x0" }));
    assert!(trace["data"].to_string().contains("chargeAll"), "{trace}");
}

#[test]
fn a_scope_without_a_match_says_so() {
    let mut project = Project::fixture("product-demo");
    for (tool, list) in [("arch_map", "domains"), ("product_map", "features"), ("full_graph_overview", "nodes")] {
        let empty = checked(&mut project, tool, json!({ "scope": "no-such-part" }));
        let data = &empty["data"];
        assert_eq!((&data["status"], data[list].as_array().map(Vec::len)), (&json!("not_found"), Some(0)), "{tool}: {empty}");
        assert_eq!(data["reasons"][0]["code"], "scope_matches_nothing", "{tool}: {empty}");
        let all = checked(&mut project, tool, json!({}));
        let first = if list == "nodes" { listed(&all["data"][list])[0].clone() } else { all["data"][list][0].clone() };
        let name = first["name"].as_str().unwrap().to_uppercase();
        let some = checked(&mut project, tool, json!({ "scope": name }));
        assert!(!some["data"][list].as_array().unwrap().is_empty() && some["data"]["status"] != "not_found", "{tool}: {some}");
    }
}

/// `caller0x0` calls a hub and reads two tables; `runAll` calls 400 functions
#[test]
fn every_trace_reports_its_gaps_in_the_same_way() {
    let mut project = hub();
    for (tool, argument) in [("trace_flow", "entry_point"), ("sequence_trace", "query"), ("trace_ux", "query")] {
        let trace = checked(&mut project, tool, json!({ argument: "caller0x0" }))["data"].take();
        let steps = trace.get("steps").unwrap_or(&trace["participants"]).to_string();
        assert!(steps.contains("table0") && steps.contains("ledger"), "{tool}: {trace}");
        // `trace_ux` follows shared functions too
        let skips = tool != "trace_ux";
        assert_eq!((&trace["skipped_helpers"], steps.contains("chargeAll")), (&json!(u8::from(skips)), !skips), "{tool}");
        assert_eq!(codes(&trace), if skips { vec!["shared_helpers_skipped"] } else { vec![] }, "{tool}");
        let short = checked(&mut project, tool, json!({ argument: "runAll", "max_depth": 0 }))["data"].take();
        assert_eq!((codes(&short), &short["status"]), (vec!["depth_limit_reached"], &json!("partial")), "{tool}");
    }
    let long = checked(&mut project, "sequence_trace", json!({ "query": "runAll" }));
    assert_eq!((counted(&long, "messages"), &long["data"]["totals"]["messages"]), (400, &json!(400)));
    assert_eq!(codes(&long["data"]), ["entries_truncated"]);
}

#[test]
fn a_cut_search_tells_how_many_match() {
    let mut project = hub();
    let hits = checked(&mut project, "locate", json!({ "query": "caller", "limit": 10 }));
    assert_eq!(hits["matches_total"], FILES * CALLERS_PER_FILE);
    let all = checked(&mut project, "locate", json!({ "query": "runAll", "kind": "function" }));
    assert!(all.get("matches_total").is_none(), "{all}");
}

#[test]
fn every_limited_list_of_the_maps_adds_up() {
    let mut project = hub();
    for (tool, lists) in [
        ("arch_map", ["domains", "inter_domain_edges", "utility_hubs"]),
        ("full_graph_overview", ["nodes", "inter_domain_edges", "utility_hubs"]),
    ] {
        let map = checked(&mut project, tool, json!({}));
        assert_eq!(map["data"]["reasons"][0]["code"], "entries_truncated", "{map}");
        for list in lists {
            assert_eq!(counted(&map, list), map["data"]["totals"][list].as_u64().unwrap(), "{tool} {list}");
        }
    }
}

#[test]
fn a_context_pack_says_what_is_missing() {
    // The screen is seven steps away
    let mut chain = String::from("export function step0() {}\n");
    for i in 1..=6 {
        chain += &format!("export function step{i}() {{ step{}(); }}\n", i - 1);
    }
    let mut project = Project::new(&[
        ("steps.ts", chain.as_str()),
        ("page.tsx", "import { step6 } from './steps';\nexport function PayPage() { return <button data-testid=\"pay\" onClick={() => step6()}>Pay</button>; }\n"),
        ("other.ts", "export const lone = 1;\nexport function near() {}\nexport function use(x: any) { near(); }\n"),
    ]);
    let far = project.data("context_pack", json!({ "target": "step0" }));
    assert_eq!((&far["status"], codes(&far)), (&json!("partial"), vec!["product_depth_limit_reached"]), "{far}");
    let impact = project.data("impact_analysis", json!({ "targets": ["step0"], "max_depth": 20 }));
    assert_eq!(impact["reasons"], far["reasons"], "the same fact in the same words");
    let whole = project.data("context_pack", json!({ "target": "near" }));
    assert_eq!((&whole["status"], codes(&whole)), (&json!("complete"), vec![]), "{whole}");

    let cut = hub().data("context_pack", json!({ "target": "chargeAll", "token_budget": 1000 }));
    assert_eq!((&cut["status"], codes(&cut)), (&json!("partial"), vec!["entries_truncated"]), "{cut}");
    assert!(cut["left_out"]["total"].as_u64().unwrap() > 0 && cut["estimated_tokens"].as_u64().unwrap() <= 1000, "{cut}");
}

#[test]
fn a_scope_filters_every_list_of_the_product_map() {
    let mut project = Project::new(&[
        ("web/Pay.tsx", "export function PayPage() { return <button data-testid=\"pay\">Pay</button>; }\n"),
        ("web/Help.tsx", "export function HelpPage() { return <button data-testid=\"help\">Help</button>; }\n"),
        (".cartographer/product.yaml", "version: 1\nfeatures:\n  - { id: pay, name: Checkout, tickets: [ENG-1], designs: [{ name: Till, provider: figma, url: 'https://figma.com/file/a' }], selectors: { ui_testids: [pay] } }\n  - { id: help, name: Support, tickets: [ENG-2], designs: [{ name: Manual, provider: figma, url: 'https://figma.com/file/b' }], selectors: { ui_testids: [help] } }\n"),
    ]);
    let names = |data: &Value, list: &str| -> Vec<String> {
        data[list].as_array().unwrap().iter().map(|n| n["name"].as_str().unwrap().to_string()).collect()
    };
    let all = project.data("product_map", json!({}));
    assert!(all.get("outside_scope").is_none(), "{all}");
    let scoped = project.data("product_map", json!({ "scope": "checkout" }));
    for (list, inside) in [("features", "Checkout"), ("prototypes", "Till"), ("ui_surfaces", "Pay"), ("tickets", "ENG-1")] {
        assert_eq!(names(&scoped, list), [inside], "{scoped}");
        assert_eq!(scoped["outside_scope"][list], names(&all, list).len() - 1, "{list}: {scoped}");
    }
    // Something else than a feature can be meant
    let ticket = project.data("product_map", json!({ "scope": "ENG-2" }));
    assert_eq!((names(&ticket, "tickets"), names(&ticket, "features").len(), &ticket["status"]), (vec!["ENG-2".to_string()], 0, &json!("ok")), "{ticket}");
}

#[test]
fn close_names_and_design_tokens_are_all_counted() {
    let functions: String = (0..250).map(|i| format!("export function chargeCard{i}() {{}}\n")).collect();
    let tokens: Vec<String> = (0..250).map(|i| format!("\"shade{i}\": {{ \"value\": \"#fff\" }}")).collect();
    let mut project = Project::new(&[("a.ts", &functions), ("tokens.json", &format!("{{ \"color\": {{ {} }} }}", tokens.join(", ")))]);
    let answer = project.data("context_pack", json!({ "target": "chargeCard" }));
    assert_eq!((&answer["status"], &answer["candidates_total"]), (&json!("not_found"), &json!(250)), "{answer}");
    assert_eq!(count(&mut project, "SELECT count(*) FROM nodes WHERE id LIKE 'design_comp::token::%'"), 250);
}

//! No silent substitution: a tool answers for what it was asked about, says how it was matched, or refuses.

use crate::support::*;
use serde_json::{json, Value};

/// Tools that answer for one named node
const NAMED: [(&str, &str); 5] = [
    ("context_pack", "target"),
    ("trace_flow", "entry_point"),
    ("trace_ux", "query"),
    ("sequence_trace", "query"),
    ("impact_analysis", "targets"),
];

fn demo() -> Project {
    let project = Project::fixture("product-demo");
    project.write("src/odd.ts", "export function Größe() {}\nexport function get_user() {}\nexport function near() {}\n");
    project
}

fn ask_for(project: &mut Project, tool: &str, argument: &str, name: &str) -> Value {
    let name = if argument == "targets" { json!([name]) } else { json!(name) };
    project.data(tool, json!({ argument: name }))
}

#[test]
fn what_does_not_exist_is_not_found() {
    let mut project = demo();
    let [long, many_words] = ["x".repeat(10_000), "zzz qqq ".repeat(1_250)];
    let names = [
        "", "   ", "\t\n", "saveOrderRecordd", "aveOrderRecor", "zzz pay", &long, &many_words, "*", "%", "_", "\"", "'", "--", ":", "()",
        "near(a b)", "NEAR(order, 2)", "name:saveOrderRecord", "saveOrderRecord AND handlePay", "'; DROP TABLE nodes; --", "日本", "\u{1F600}",
        "function::api/orders.ts::saveOrder", "function::nope.ts::saveOrderRecord", "function::x::y", "../api/orders.ts", "/etc/passwd", "null", "ticket::LARK-8",
    ];
    for (tool, argument) in NAMED.into_iter().chain([("ticket_context", "query")]) {
        for name in names {
            let data = ask_for(&mut project, tool, argument, name);
            let shown: String = name.chars().take(40).collect();
            assert_eq!(data["status"], "not_found", "{tool} {shown:?}: {data}");
            assert!(data["next_step"].is_string(), "{tool} {shown:?}: {data}");
        }
    }
}

#[test]
fn a_name_finds_its_node_however_it_is_written() {
    let mut project = demo();
    for (name, id, matched_by) in [
        ("saveOrderRecord", "function::api/orders.ts::saveOrderRecord", "exact"),
        ("SAVEORDERRECORD", "function::api/orders.ts::saveOrderRecord", "exact"),
        ("  saveOrderRecord ", "function::api/orders.ts::saveOrderRecord", "exact"),
        ("function::api/orders.ts::saveOrderRecord", "function::api/orders.ts::saveOrderRecord", "exact"),
        ("save record", "function::api/orders.ts::saveOrderRecord", "search"),
        ("api/orders.ts", "file::api/orders.ts", "exact"),
        ("Größe", "function::src/odd.ts::Größe", "exact"),
        ("get_user", "function::src/odd.ts::get_user", "exact"),
        ("NEAR", "function::src/odd.ts::near", "exact"),
    ] {
        let data = ask_for(&mut project, "context_pack", "target", name);
        assert_eq!((&data["target"]["id"], &data["match"]["matched_by"]), (&json!(id), &json!(matched_by)), "{name}: {data}");
    }
}

#[test]
fn locate_survives_any_query() {
    let mut project = demo();
    for query in ["", "*", "\"", "a\"b", "AND", "NOT", "near(a b)", "%", "_", "\\", "日本", "a:b", "-x", "^x", "{x}", "\0"] {
        for kind in [json!("function"), json!("nonsense"), json!(""), Value::Null] {
            assert!(project.data("locate", json!({ "query": query, "kind": kind })).is_array(), "{query:?} {kind}");
        }
    }
    let hits = project.data("locate", json!({ "query": "get_user", "limit": 1 }));
    assert_eq!(listed(&hits)[0]["name"], "get_user");
}

#[test]
fn impact_says_how_its_target_was_matched() {
    let data = ask_for(&mut demo(), "impact_analysis", "targets", "save record");
    assert_eq!(data["targets"], json!(["function::api/orders.ts::saveOrderRecord"]));
    assert!(data.to_string().contains(r#""matched_by":"search""#), "{data}");
}

#[test]
fn a_removed_function_does_not_stand_for_its_caller() {
    let mut project = Project::new(&[("a.ts", "export function caller() { removed(); }\n"), ("b.py", "def runner(): dropped()\n")]);
    let found: Vec<Value> = ["removed", "dropped"].map(|name| ask_for(&mut project, "impact_analysis", "targets", name)["targets"].take()).into();
    assert_eq!(found, [Value::Null, Value::Null]);
}

#[test]
fn an_unknown_snapshot_is_refused() {
    let mut project = demo();
    let answer = project.ask("graph_diff", json!({ "base_snapshot": "no-such-snapshot" }));
    let added = answer.map_or(0, |a| a["data"]["diff"]["added_edges"].as_array().map_or(0, Vec::len));
    assert_eq!(added, 0);
}

#[test]
fn a_note_needs_an_existing_target() {
    let mut project = demo();
    for target in ["saveOrderRecordd", "", "function::nope.ts::x"] {
        let answer = project.ask("annotate", json!({ "target_id": target, "body": "important" }));
        let says_so = answer.as_ref().map_or(true, |a| a.to_string().contains("not_found"));
        assert!(says_so, "{target:?}: {answer:?}");
    }
}

#[test]
fn two_notes_on_one_target_are_both_kept() {
    let mut project = demo();
    let total = |project: &mut Project, body: &str| project.data("annotate", json!({ "target_id": "saveOrderRecord", "body": body }))["total_annotations"].as_u64();
    // A second can end between two of them, but not between all
    let totals: Vec<_> = ["one", "two", "three"].map(|body| total(&mut project, body)).into();
    assert_eq!(totals, [Some(1), Some(2), Some(3)]);
}

#[test]
fn a_search_reads_wildcards_as_text_and_finds_labels_in_any_script() {
    let mut project = Project::new(&[(
        "src/Button.tsx",
        "export function PayScreen() { return <button onClick={submitPay}>注文を確定する</button>; }\nexport function submitPay() {}\n",
    )]);
    let store = project.store();
    for wildcard in ["%", "_"] {
        assert!(store.locate(wildcard, None, 10).unwrap().is_empty(), "{wildcard}");
    }
    assert!(!store.locate("注文を確定する", None, 10).unwrap().is_empty());
}

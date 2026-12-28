//! Lists of symbols say every fact once, and each entry still leads to its node.

use crate::support::*;
use cartographer_graph::{json_len, resolve_target};
use cartographer_store::GraphStore;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Every tool that answers about one symbol, with its lists by file
const ABOUT_ONE: [(&str, &str, &[&str]); 5] = [
    ("impact_analysis", "targets", &["/affected_symbols", "/tests_to_run"]),
    ("context_pack", "target", &["/contracts", "/tests", "/callers", "/callees", "/framework_links", "/agent_knowledge"]),
    ("trace_flow", "entry_point", &["/steps", "/skipped_helper_examples"]),
    ("trace_ux", "query", &["/steps", "/skipped_helper_examples"]),
    ("sequence_trace", "query", &["/participants", "/skipped_helper_examples"]),
];

/// Names and scopes that make an id hard to put together
const ODD: [(&str, &str); 3] = [
    ("odd/shop.ts", "export class Shop {\n  run() { helper(); }\n  static make() { return new Shop(); }\n}\nexport class Cart {\n  run() { helper(); new Shop().run(); }\n}\nexport function helper() { return db.query('SELECT * FROM odd_table'); }\n"),
    ("odd/twice.py", "def pick():\n    return 1\n\ndef pick():\n    return pick()\n\nclass Outer:\n    class Inner:\n        def pick(self):\n            return pick()\n"),
    ("odd/shop.test.ts", "import { Shop, Cart, helper } from './shop';\nfunction testShop() { new Shop().run(); new Cart().run(); helper(); }\n"),
];

fn projects() -> [Project; 2] {
    ["polyglot", "product-demo"].map(|fixture| {
        let project = Project::fixture(fixture);
        ODD.iter().for_each(|(path, text)| project.write(path, text));
        project
    })
}

/// The lists by file in every answer that the tools give about this project
fn every_list(project: &mut Project, store: &GraphStore) -> Vec<(String, Value)> {
    let mut lists = Vec::new();
    for node in store.list_nodes().unwrap() {
        for (tool, argument, places) in ABOUT_ONE {
            let target = if argument == "targets" { json!([node.id]) } else { json!(node.id) };
            let data = project.data(tool, json!({ argument: target }));
            let found = places.iter().filter_map(|place| Some((format!("{tool} {} {place}", node.id), data.pointer(place)?.clone())));
            lists.extend(found);
        }
        lists.push((format!("locate {}", node.name), project.data("locate", json!({ "query": node.name }))));
    }
    lists.push(("overview".into(), project.data("full_graph_overview", json!({ "max_nodes": 500 }))["nodes"].take()));
    let map = project.data("data_erd_map", json!({}));
    for (kind, ends) in [("tables", ["readers", "writers"]), ("events", ["publishers", "subscribers"])] {
        for item in map[kind].as_array().unwrap() {
            lists.extend(ends.map(|end| (format!("{} {end}", item["name"]), item[end].clone())));
        }
    }
    lists
}

#[test]
fn every_listed_entry_leads_back_to_its_node() {
    let mut without_id = 0;
    for mut project in projects() {
        let store = project.store();
        for (list, groups) in every_list(&mut project, &store) {
            for entry in listed(&groups) {
                let id = entry["node_id"].as_str().unwrap();
                let node = resolve_target(&store, id, |_| Some(0)).unwrap_or_else(|e| panic!("{list}: {e}: {entry}")).node;
                assert_eq!(node.id, id, "{list}: {entry}");
                let facts = json!([node.name, node.kind.as_str(), node.file_path, node.start_line]);
                assert_eq!(json!([entry["name"], entry["kind"], entry["file"], entry["line"]]), facts, "{list}: {entry}");
                without_id += usize::from(entry.get("id").is_none());
            }
        }
    }
    assert!(without_id > 500, "{without_id}");
}

#[test]
fn both_ends_of_every_link_are_in_the_answer() {
    for mut project in projects() {
        let store = project.store();
        for node in store.list_nodes().unwrap() {
            for (tool, argument, list) in [("trace_flow", "entry_point", "steps"), ("trace_ux", "query", "steps"), ("sequence_trace", "query", "participants")] {
                let data = project.data(tool, json!({ argument: node.id }));
                let shown = listed(&data[list]);
                let mut known: BTreeSet<(&str, &str)> = shown.iter().map(|e| (e["node_id"].as_str().unwrap(), e["name"].as_str().unwrap())).collect();
                known.insert((&node.id, &node.name));
                let messages = data["messages"].as_array();
                let ends = shown.iter().map(|step| &step["from"]).chain(messages.into_iter().flatten().flat_map(|m| [&m["from"], &m["to"]]));
                for end in ends.filter_map(Value::as_str) {
                    let meant = known.iter().filter(|(id, name)| end == *id || end == *name).count();
                    assert_eq!(meant, 1, "{tool} {}: `{end}` in {data}", node.id);
                }
            }
        }
    }
}

/// What the list was before: every entry with its id and its location
fn flat(groups: &Value) -> Value {
    let mut entries = listed(groups);
    for entry in entries.iter_mut().filter_map(Value::as_object_mut) {
        for key in ["file", "line", "scope", "id"] {
            entry.remove(key);
        }
    }
    entries.into()
}

#[test]
fn a_list_by_file_is_never_longer_than_a_flat_one() {
    let (mut by_file, mut one_by_one) = (0, 0);
    for mut project in projects() {
        let store = project.store();
        for (list, groups) in every_list(&mut project, &store) {
            let flat = flat(&groups);
            // A group around a single feature or design, whose id has to be given in full, has nothing to share
            let is_one_with_id = flat.as_array().unwrap().len() == 1 && groups[0]["symbols"][0].get("id").is_some();
            let allowed = json_len(&flat) + if is_one_with_id { 12 } else { 0 };
            assert!(json_len(&groups) <= allowed, "{list}: {groups}\n{flat}");
            by_file += json_len(&groups);
            one_by_one += json_len(&flat);
        }
    }
    assert!(by_file * 10 < one_by_one * 9, "{by_file} of {one_by_one}");
}

/// A change that makes one of these longer has to say why. Without the text around the data, which has the path of the project in it.
#[test]
fn common_questions_stay_short() {
    for (fixture, tool, arguments, most) in [
        ("product-demo", "impact_analysis", json!({ "targets": ["saveOrderRecord"] }), 3100),
        ("product-demo", "context_pack", json!({ "target": "saveOrderRecord" }), 3600),
        ("product-demo", "trace_ux", json!({ "query": "Pay Now" }), 2400),
        ("product-demo", "sequence_trace", json!({ "query": "Pay Now" }), 2400),
        ("product-demo", "data_erd_map", json!({}), 650),
        ("polyglot", "impact_analysis", json!({ "targets": ["validateOrder"] }), 1250),
        ("polyglot", "context_pack", json!({ "target": "authenticate_user" }), 2100),
        ("polyglot", "locate", json!({ "query": "tax" }), 3700),
        ("polyglot", "full_graph_overview", json!({}), 10200),
    ] {
        let data = Project::fixture(fixture).data(tool, arguments);
        let len = json_len(&data);
        assert!(len <= most, "{tool}: {len} instead of {most} characters: {data}");
    }
}

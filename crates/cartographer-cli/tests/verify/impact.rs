//! `impact_analysis` lists every test that covers a target, or says why there is none.

use crate::support::*;
use cartographer_graph::{impact_analysis, AnswerStatus, ImpactReport};
use cartographer_store::{Edge, EdgeKind, GraphStore, Node, NodeKind, Provenance};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn tests_of(data: &Value) -> BTreeSet<String> {
    listed_field(&data["tests_to_run"], "node_id").into_iter().collect()
}

#[test]
fn every_test_link_is_listed() {
    let mut linked = 0;
    for fixture in ["polyglot", "product-demo"] {
        let mut project = Project::fixture(fixture);
        // One test that reaches its target only through a helper, and one named like its target
        project.write("extra/calc.ts", "export function total() {}\nexport function helper() { total(); }\n");
        project.write("extra/calc.test.ts", "import { total, helper } from './calc';\ntest('total', () => { total(); });\nfunction testHelper() { helper(); }\n");
        project.write("extra/test_shop.py", "from shop import buy\n\ndef test_buy():\n    buy()\n");
        project.write("extra/shop.py", "def buy():\n    pass\n");
        let store = project.store();
        let tests: Vec<_> = store.list_edges().unwrap().into_iter().filter(|e| e.kind == EdgeKind::Tests).collect();
        for edge in &tests {
            let data = project.data("impact_analysis", json!({ "targets": [edge.dst_id], "max_depth": 1, "limit": 1000 }));
            assert!(tests_of(&data).contains(edge.src_id.as_str()), "{} -> {}: {data}", edge.src_id, edge.dst_id);
        }
        linked += tests.len();

        for node in store.list_nodes().unwrap() {
            let data = project.data("impact_analysis", json!({ "targets": [node.id] }));
            assert_eq!(tests_of(&data).is_empty(), data["no_tests_reason"]["message"].is_string(), "{}: {data}", node.id);
        }
    }
    assert!(linked >= 6, "{linked} links from tests");
}

#[test]
fn tests_are_found_beyond_the_depth() {
    let chain: String = (1..=12).map(|i| format!("export function step{i}() {{ step{}(); }}\n", i - 1)).collect();
    let mut project = Project::new(&[
        ("a.ts", "export function low() {}\nexport function mid() { low(); }\nexport function high() { mid(); }\nexport function top() { high(); }\n"),
        ("a.test.ts", "import { top } from './a';\nexport function testTop() { top(); }\n"),
        ("b.ts", &format!("export function step0() {{}}\n{chain}")),
        ("b.test.ts", "import { step12 } from './b';\nexport function testChain() { step12(); }\n"),
    ]);
    let near = project.data("impact_analysis", json!({ "targets": ["low"], "max_depth": 2 }));
    assert_eq!((&near["status"], &near["affected_symbols_by_depth"]), (&json!("partial"), &json!({ "1": 1, "2": 1 })), "{near}");
    let test = &listed(&near["tests_to_run"])[0];
    assert_eq!((&test["depth"], &test["path"]), (&json!(4), &json!(["mid", "high", "top"])), "{near}");
    let too_far = project.data("impact_analysis", json!({ "targets": ["step0"], "max_depth": 2 }));
    assert_eq!((&too_far["status"], &too_far["no_tests_reason"]["code"]), (&json!("partial"), &json!("no_test_within_depth")), "{too_far}");
    let chain = project.data("impact_analysis", json!({ "targets": ["step0"], "max_depth": 13 }));
    assert_eq!((tests_of(&chain).len(), &chain["status"]), (1, &json!("complete")), "{chain}");
    let far = project.data("impact_analysis", json!({ "targets": ["low"], "max_depth": 9 }));
    assert_eq!((&far["status"], tests_of(&far).contains("test::a.test.ts::testTop")), (&json!("complete"), true), "{far}");
}

#[test]
fn unusual_depths_and_limits_are_answered() {
    let mut project = Project::fixture("product-demo");
    for depth in [json!(0), json!(-1), json!(i64::MAX), json!(1.5), json!("3"), Value::Null] {
        for limit in [json!(0), json!(-1), json!(u64::MAX), json!("many")] {
            let data = project.data("impact_analysis", json!({ "targets": ["saveOrderRecord"], "max_depth": depth, "limit": limit }));
            assert_eq!(tests_of(&data).is_empty(), data["no_tests_reason"].is_object(), "{depth} {limit}: {data}");
        }
    }
}

#[test]
fn a_container_stands_for_its_members() {
    let mut project = Project::new(&[
        ("shop.ts", "export class Shop {\n  open() { return 1; }\n  close() { return this.open(); }\n}\n"),
        ("main.ts", "import { Shop } from './shop';\nexport function run(shop: Shop) { shop.close(); }\n"),
        ("main.test.ts", "import { run } from './main';\nexport function testRun() { run(null as any); }\n"),
    ]);
    for target in ["class::shop.ts::Shop", "file::shop.ts"] {
        let data = project.data("impact_analysis", json!({ "targets": [target] }));
        assert!(data["members_included"].as_u64().unwrap() >= 2, "{data}");
        assert!(tests_of(&data).contains("test::main.test.ts::testRun"), "{target}: {data}");
        let affected = listed_field(&data["affected_symbols"], "node_id");
        assert!(affected.iter().all(|id| !id.contains("::Shop::")), "its members are not affected by it: {data}");
    }
    let method = project.data("impact_analysis", json!({ "targets": ["close"] }));
    assert!(method.get("members_included").is_none(), "{method}");
}

// ---- Graphs made by hand

fn graph_of(nodes: &[(&str, NodeKind, &str)], edges: &[(&str, &str, EdgeKind)]) -> GraphStore {
    let mut store = GraphStore::open_in_memory().unwrap();
    let nodes: Vec<Node> = nodes
        .iter()
        .map(|(id, kind, file)| Node::new(*id, kind.clone(), *id, *id, *file, 1, 2))
        .collect();
    let edges: Vec<Edge> = edges
        .iter()
        .map(|(src, dst, kind)| Edge::new(*src, *dst, kind.clone(), Provenance::AstExtracted, 0.95, 1))
        .collect();
    store.upsert_nodes(&nodes).unwrap();
    store.upsert_edges(&edges).unwrap();
    store
}

fn impact_of(store: &GraphStore, target: &str, depth: i64, limit: Option<usize>) -> ImpactReport {
    impact_analysis(store, &[target.to_string()], depth, limit).unwrap()
}

#[test]
fn impact_finds_tests_whatever_other_links_they_have() {
    use EdgeKind::{Calls, CoChangesWith, Contains, Imports, Tests};
    use NodeKind::{File, Function, Test};
    let store = graph_of(
        &[
            ("pay", Function, "src/pay.ts"),
            ("checkout", Function, "src/checkout.ts"),
            ("pay_file", File, "src/pay.ts"),
            ("both", File, "tests/both.test.ts"),
            ("helper", Function, "tests/helper.ts"),
            ("deep", Test, "src/inline.rs"),
            ("late", File, "tests/late.test.ts"),
            ("importer", File, "tests/importer.test.ts"),
            ("neighbor", File, "tests/neighbor.test.ts"),
        ],
        &[
            ("both", "pay", Calls),
            ("both", "pay", Tests),
            ("helper", "pay", Calls),
            ("checkout", "pay", Calls),
            ("deep", "checkout", Calls),
            // A `CALLS` link at depth 1 to something nearer must not hide this one
            ("late", "checkout", Tests),
            ("pay_file", "pay", Contains),
            ("importer", "pay_file", Imports),
            ("neighbor", "pay_file", CoChangesWith),
        ],
    );
    let impact = impact_of(&store, "pay", 3, None);
    let tests: Vec<(&str, i64, &str)> =
        impact.tests_to_run.iter().map(|t| (t.symbol.node_id.as_str(), t.depth, t.via_kind.as_str())).collect();
    assert_eq!(tests, [("both", 1, "TESTS"), ("helper", 1, "CALLS"), ("deep", 2, "CALLS"), ("late", 2, "TESTS")]);
    assert_eq!((impact.status, impact.no_tests_reason), (AnswerStatus::Complete, None));

    // For the file itself, an import is a real dependency, and so is what depends on its symbols
    let file = impact_of(&store, "pay_file", 1, None);
    let tests: Vec<&str> = file.tests_to_run.iter().map(|t| t.symbol.node_id.as_str()).collect();
    assert_eq!((file.members_included, tests), (1, vec!["both", "helper", "importer", "deep", "late"]));
    // A changed test is a test to run
    assert_eq!(impact_of(&store, "deep", 1, None).tests_to_run[0].via_kind, "TARGET");
}

#[test]
fn an_empty_test_list_says_why() {
    let nodes = [
        ("a", NodeKind::Function, "a.ts"),
        ("b", NodeKind::Function, "b.ts"),
        ("test_b", NodeKind::Test, "b.test.ts"),
    ];
    let store = graph_of(&nodes, &[("b", "a", EdgeKind::Calls), ("test_b", "b", EdgeKind::Tests)]);
    let near = impact_of(&store, "a", 1, None);
    assert_eq!((near.tests_to_run[0].depth, near.no_tests_reason), (2, None));
    assert_eq!((near.status, near.reasons[0].code.as_str()), (AnswerStatus::Partial, "depth_limit_reached"));

    let untested = impact_of(&graph_of(&nodes, &[("b", "a", EdgeKind::Calls)]), "a", 3, None);
    assert_eq!(untested.no_tests_reason.unwrap().code, "no_test_reaches_target");
    assert_eq!(untested.status, AnswerStatus::Complete);

    assert!(impact_analysis(&store, &[], 3, None).is_err(), "no target is a mistake, not an empty impact");
}

#[test]
fn the_impact_limit_keeps_the_nearest_and_counts_the_rest() {
    let names: Vec<String> = (0..60).map(|i| format!("near_{i:02}")).collect();
    let mut nodes = vec![("a_far", NodeKind::Function, "far.ts"), ("target", NodeKind::Function, "t.ts")];
    let mut edges = vec![("a_far", "near_00", EdgeKind::Calls)];
    for name in &names {
        nodes.push((name, NodeKind::Function, "near.ts"));
        edges.push((name, "target", EdgeKind::Calls));
    }
    let store = graph_of(&nodes, &edges);

    let capped = impact_of(&store, "target", 3, Some(5));
    let kept: Vec<&str> = capped.affected_symbols.iter().map(|s| s.symbol.node_id.as_str()).collect();
    assert_eq!(kept, ["near_00", "near_01", "near_02", "near_03", "near_04"]);
    assert_eq!((capped.totals["affected_symbols"], capped.omitted["affected_symbols"]), (61, 56));
    assert_eq!(capped.affected_symbols_by_depth, [(1, 60), (2, 1)].into());
    assert_eq!((capped.status, capped.reasons[0].code.as_str()), (AnswerStatus::Partial, "entries_truncated"));

    let all = impact_of(&store, "target", 3, None);
    assert_eq!((all.affected_symbols.len(), all.omitted.len(), all.status), (61, 0, AnswerStatus::Complete));

    let callers: String = names.iter().map(|name| format!("export function {name}() {{ target(); }}\n")).collect();
    let far = format!("export function target() {{}}\n{callers}export function a_far() {{ near_00(); }}\n");
    let mut project = Project::new(&[("t.ts", far)]);
    let mut call = |arguments| project.data("impact_analysis", arguments);
    assert_eq!(call(json!({"targets": ["target"]}))["omitted"]["affected_symbols"], 11);
    let two = call(json!({"targets": ["target"], "limit": 2}));
    assert_eq!((listed(&two["affected_symbols"]).len(), &two["status"]), (2, &json!("partial")));
}

#[test]
fn impact_follows_dependencies_and_not_what_only_goes_together() {
    use EdgeKind::{Calls, CoChangesWith, Contains, ExposesRoute, PublishesEvent, RationaleFor, SubscribesEvent};
    use NodeKind::{Concept, Event, File, Function, Route};
    let store = graph_of(
        &[
            ("save", Function, "api/save.ts"),
            ("other_handler", Function, "api/other.ts"),
            ("post", Route, "api/save.ts"),
            ("saved", Event, "api/save.ts"),
            ("page", Function, "web/page.ts"),
            ("mail", Function, "jobs/mail.ts"),
            ("save_file", File, "api/save.ts"),
            ("neighbor", File, "docs/neighbor.ts"),
            ("note", Concept, "api/save.ts"),
        ],
        &[
            ("save", "post", ExposesRoute),
            ("other_handler", "post", ExposesRoute),
            ("page", "post", Calls),
            ("save", "saved", PublishesEvent),
            ("mail", "saved", SubscribesEvent),
            ("save_file", "save", Contains),
            ("neighbor", "save_file", CoChangesWith),
            ("note", "save", RationaleFor),
        ],
    );
    let affected = |target: &str| -> Vec<String> {
        let mut ids: Vec<_> = impact_of(&store, target, 6, None).affected_symbols.into_iter().map(|s| s.symbol.node_id).collect();
        ids.sort();
        ids
    };
    // Not `other_handler`: it answers the same route, but does not use `save`
    assert_eq!(affected("save"), ["mail", "page", "post", "saved"]);
    assert_eq!(affected("post"), ["other_handler", "page", "save"], "whoever implements a contract depends on it");
    assert_eq!(affected("save_file"), affected("save"), "a file stands for what is in it");
}

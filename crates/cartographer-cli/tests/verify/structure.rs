//! Domains, modules, shared helpers, import cycles and summaries, which are computed from the links.

use crate::support::*;
use cartographer_graph::{
    arch_map, build_hierarchical_clusters, context_pack, detect_file_cycles, detect_utility_hubs, generate_bounded_markdown_report,
    generate_deterministic_summaries, impact_analysis, node_is_hub, trace_flow, upgrade_with_scip_json, ContextIntent,
};
use cartographer_parser::index_repository;
use cartographer_store::{Edge, EdgeKind, GraphStore, Provenance};
use serde_json::json;
use std::path::Path;
use tempfile::tempdir;

fn clustered(root: &Path) -> GraphStore {
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(root, &mut store, false).unwrap();
    build_hierarchical_clusters(&mut store).unwrap();
    store
}

#[test]
fn this_repository_has_cohesive_modules_and_a_short_report() {
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(&workspace_root().join("crates"), &mut store, false).unwrap();
    let clusters = build_hierarchical_clusters(&mut store).unwrap();
    assert!(clusters.modules >= 10 && clusters.mean_cohesion > 0.30, "{clusters:?}");

    let pack = context_pack(&store, "index_repository", ContextIntent::Edit, 500).unwrap();
    assert_eq!(pack.target.name, "index_repository");
    assert!(pack.estimated_tokens <= 500, "{}", pack.estimated_tokens);

    let report = generate_bounded_markdown_report(&store, "the-cartographer").unwrap();
    let diagram = report.split("```mermaid").nth(1).unwrap().split("```").next().unwrap();
    assert!(diagram.contains("flowchart LR"));
    let nodes = diagram.lines().filter(|l| l.contains("[\"")).count();
    assert!(nodes <= 20, "{nodes}");
}

#[test]
fn the_crates_of_this_repository_are_its_domains() {
    let store = clustered(&workspace_root().join("crates"));
    let domains = arch_map(&store, "domains", None).unwrap().domains.len();
    assert!((4..=20).contains(&domains), "{domains}");
    let hits = store.locate("index_repository", None, 5).unwrap();
    let impact = impact_analysis(&store, &[hits[0].node.id.clone()], 2, None).unwrap();
    assert!(!impact.affected_files.is_empty());
}

/// Two domains that only share a logger
fn two_domains() -> Project {
    let logger = "import { logInfo } from \"../utils/logger\";\n";
    Project::new(&[
        ("utils/logger.ts", "export function logInfo(msg: string) { return msg; }\n".to_string()),
        (
            "billing/invoice.ts",
            format!("{logger}export function calcSubtotal(x: number) {{ logInfo(\"sub\"); return x; }}\nexport function calcTax(x: number) {{ logInfo(\"tax\"); return calcSubtotal(x) * 0.1; }}\nexport function issueInvoice(x: number) {{ logInfo(\"issue\"); return calcTax(x) + calcSubtotal(x); }}\n"),
        ),
        (
            "shipping/dispatch.ts",
            format!("{logger}export function pickBox(w: number) {{ logInfo(\"box\"); return w; }}\nexport function printLabel(w: number) {{ logInfo(\"label\"); return pickBox(w); }}\nexport function shipParcel(w: number) {{ logInfo(\"ship\"); return printLabel(w); }}\n"),
        ),
    ])
}

#[test]
fn a_shared_helper_does_not_merge_two_domains() {
    let store = clustered(&two_domains().root);
    let hubs = detect_utility_hubs(&store.list_nodes().unwrap(), &store.list_edges().unwrap());
    assert!(hubs.iter().any(|id| id.contains("logInfo")), "{hubs:?}");
    let community = |name: &str| store.locate(name, None, 1).unwrap()[0].node.community_id.clone();
    assert_ne!(community("issueInvoice"), community("shipParcel"));
}

#[test]
fn domains_have_a_cohesion_and_traces_skip_shared_helpers() {
    let store = clustered(&two_domains().root);
    let domains: Vec<_> = store.list_communities().unwrap().into_iter().filter(|c| c.level == 0).collect();
    assert!(domains.len() >= 3 && domains.iter().all(|d| d.cohesion > 0.0), "{domains:?}");
    assert!(node_is_hub(&store.locate("logInfo", None, 1).unwrap()[0].node));

    let flow = trace_flow(&store, "issueInvoice", 4).unwrap();
    let reached: Vec<&str> = flow.steps.iter().map(|s| s.symbol.name.as_str()).collect();
    assert!(reached.contains(&"calcTax") && reached.contains(&"calcSubtotal") && !reached.contains(&"logInfo"), "{reached:?}");
    let pack = context_pack(&store, "issueInvoice", ContextIntent::Edit, 2000).unwrap();
    assert!(pack.callees.iter().any(|c| c.symbol.name == "calcTax"));
}

/// The chain would overflow the stack of a recursive search
#[test]
fn a_cycle_is_found_behind_a_chain_of_4000_files() {
    let import = |from: String, to: String| Edge::new(from, to, EdgeKind::Imports, Provenance::AstExtracted, 0.95, 1);
    let mut edges: Vec<Edge> = (0..4_000).map(|i| import(format!("file::f_{i}.ts"), format!("file::f_{}.ts", i + 1))).collect();
    let cycle = ["file::cyc_a.ts", "file::cyc_b.ts", "file::cyc_c.ts"];
    edges.extend((0..3).map(|i| import(cycle[i].into(), cycle[(i + 1) % 3].into())));
    let mut store = GraphStore::open_in_memory().unwrap();
    store.upsert_edges(&edges).unwrap();
    assert_eq!(detect_file_cycles(&store).unwrap(), [cycle]);
}

#[test]
fn an_edit_that_closes_an_import_cycle_is_in_the_diff() {
    let mut project = Project::new(&[
        ("src/pricing.ts", "export function computeDiscount(total: number): number { return total * 0.9; }\n"),
        ("src/checkout.ts", "import { computeDiscount } from './pricing';\nexport function checkout(total: number) { return computeDiscount(total); }\n"),
        ("tests/checkout.test.ts", "import { checkout } from '../src/checkout';\nexport function testCheckout() { return checkout(100); }\n"),
    ]);
    project.store().save_snapshot("baseline", "HEAD").unwrap();
    let id = project.id_of("checkout");
    project.data("annotate", json!({ "target_id": id, "body": "ADR-12: Validate rounding before the discount.", "kind": "adr" }));
    let pack = project.data("context_pack", json!({ "target": "checkout", "intent": "edit", "token_budget": 1000 }));
    assert_eq!(pack["annotations"].as_array().unwrap().len(), 1);
    assert!(!listed(&pack["tests"]).is_empty() && pack["estimated_tokens"].as_u64().unwrap() <= 1000, "{pack}");
    let flow = trace_flow(&project.store(), "checkout", 4).unwrap();
    assert!(flow.steps.iter().any(|s| s.symbol.name == "computeDiscount"));

    project.write("src/pricing.ts", "import { checkout } from './checkout';\nexport function computeDiscount(total: number): number { return total * 0.9; }\nexport function promoFallback(n: number) { return checkout(n); }\n");
    let found = project.ask("locate", json!({ "query": "promoFallback" })).unwrap();
    assert!(found["freshness"]["dirty_files_reindexed"].as_u64().unwrap() >= 1);
    assert!(!found["data"].as_array().unwrap().is_empty());
    let diff = project.data("graph_diff", json!({ "base_snapshot": "baseline" }));
    assert!(!diff["diff"]["added_edges"].as_array().unwrap().is_empty());
    assert_eq!(detect_file_cycles(&project.store()).unwrap().len(), 1);
}

#[test]
fn summaries_are_only_written_again_after_a_change() {
    let mut store = clustered(&workspace_root().join("fixtures/polyglot/python"));
    let first = generate_deterministic_summaries(&mut store).unwrap();
    assert!(first.total_nodes >= 5);
    assert_eq!((first.summaries_generated, first.summaries_cached), (first.total_nodes, 0));
    let second = generate_deterministic_summaries(&mut store).unwrap();
    assert_eq!((second.summaries_generated, second.summaries_cached), (0, second.total_nodes));

    let hits = store.locate("UserRepository", None, 5).unwrap();
    let summary = &hits.iter().find(|h| h.node.name == "UserRepository").unwrap().node.summary;
    assert!(summary.contains("extends BaseRepository"), "{summary}");
}

#[test]
fn a_scip_index_confirms_a_call_through_an_interface() {
    let fixture = workspace_root().join("fixtures/polyglot/ts");
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(&fixture, &mut store, false).unwrap();
    let skipped = upgrade_with_scip_json(&fixture, &mut store, None).unwrap();
    assert_eq!((skipped.status.as_str(), skipped.edges_upgraded), ("skipped_no_scip_index", 0));
    let verified = |store: &GraphStore| store.stats().unwrap().by_provenance.get("COMPILER_VERIFIED").copied().unwrap_or(0);
    assert_eq!(verified(&store), 0);

    // `this.gateway.charge(...)` in line 14 of checkout.ts is `StripeGateway.charge` in line 11 of models.ts
    let symbol = |name: &str| format!("scip-ts npm demo 1.0 src/`models.ts`/{name}");
    let scip = json!({ "documents": [
        {
            "relative_path": "src/models.ts",
            "occurrences": [
                { "range": [5, 17, 31], "symbol": symbol("PaymentGateway#"), "symbol_roles": 1 },
                { "range": [9, 13, 26], "symbol": symbol("StripeGateway#"), "symbol_roles": 1 },
                { "range": [10, 8, 14], "symbol": symbol("StripeGateway#charge()."), "symbol_roles": 1 }
            ],
            "symbols": [{
                "symbol": symbol("StripeGateway#"),
                "relationships": [{ "symbol": symbol("PaymentGateway#"), "is_implementation": true }]
            }]
        },
        {
            "relative_path": "src/checkout.ts",
            "occurrences": [{ "range": [13, 24, 30], "symbol": symbol("StripeGateway#charge()."), "symbol_roles": 0 }],
            "symbols": []
        }
    ] });
    let dir = tempdir().unwrap();
    write(dir.path(), "scip.json", scip.to_string());
    let upgrade = upgrade_with_scip_json(&fixture, &mut store, Some(&dir.path().join("scip.json"))).unwrap();
    assert_eq!(upgrade.status, "upgraded");
    assert!(upgrade.edges_upgraded >= 1 && upgrade.compiler_verified_edges_added >= 1, "{upgrade:?}");
    assert!(verified(&store) >= 2);
}

//! From a button to the table behind it and back: features, designs, tickets and the maps of a full product.

use crate::server::{get, request, serve};
use crate::support::*;
use cartographer_cli::pipeline::run_adaptive_enrichment;
use cartographer_graph::{load_config, sync_tickets_from_file};
use cartographer_parser::index_repository;
use cartographer_store::GraphStore;
use serde_json::json;
use std::path::Path;

fn sync_ticket(root: &Path, store: &mut GraphStore) {
    let config = load_config(root).unwrap();
    let mapping = config.tickets.field_mappings.get("lark_bitable");
    let report = sync_tickets_from_file(root, store, &root.join(".cartographer/lark_tickets.json"), "lark_bitable", mapping).unwrap();
    assert_eq!(report.tickets_synced, 1);
}

/// The demo with its one ticket
pub fn demo() -> Project {
    let mut demo = Project::fixture("product-demo");
    let mut store = demo.store();
    sync_ticket(&demo.root, &mut store);
    demo
}

#[test]
fn a_project_that_is_only_code_has_no_product_layer() {
    let mut project = Project::fixture("polyglot/rust");
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(&project.root, &mut store, false).unwrap();
    let found = run_adaptive_enrichment(&project.root, &mut store, None).unwrap().capabilities;
    assert!(!found.has_ui_layer && !found.has_product_manifest && found.design_sources.is_empty(), "{found:?}");

    for tool in ["product_map", "design_drift"] {
        assert_eq!(project.data(tool, json!({}))["status"], "layer_not_present", "{tool}");
    }
    let pack = project.data("context_pack", json!({ "target": "evaluate_rank" }));
    assert!(pack.get("product_context").is_none(), "{pack}");
}

#[test]
fn the_layers_of_a_product_are_found() {
    let demo = Project::fixture("product-demo");
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(&demo.root, &mut store, false).unwrap();
    sync_ticket(&demo.root, &mut store);
    let found = run_adaptive_enrichment(&demo.root, &mut store, None).unwrap().capabilities;
    assert!(found.has_ui_layer && found.has_product_manifest);
    for source in ["claude_artifact", "framer", "figma"] {
        assert!(found.design_sources.iter().any(|s| s == source), "{source}: {found:?}");
    }
    assert!(found.ticket_sources.iter().any(|s| s == "lark_bitable"), "{found:?}");
}

#[test]
fn a_click_is_traced_to_its_table() {
    let trace = demo().data("trace_ux", json!({ "query": "Pay Now", "max_depth": 8 }));
    assert_eq!(trace["entry_name"], "Pay Now");
    assert!(trace["linked_prototypes"].as_array().unwrap().len() >= 2, "{trace}");
    assert_eq!(trace["e2e_tests"].as_array().unwrap().len(), 1);
    let steps = listed_field(&trace["steps"], "name");
    for step in ["handlePay", "POST /api/orders", "registerOrderRoutes", "saveOrderRecord", "orders", "order.created"] {
        assert!(steps.iter().any(|s| s == step), "{step}: {steps:?}");
    }
}

#[test]
fn a_change_in_the_backend_reaches_the_button_the_feature_and_the_ticket() {
    let impact = demo().data("impact_analysis", json!({ "targets": ["saveOrderRecord"], "max_depth": 4 }));
    for (list, name) in [("affected_ui_elements", "Pay Now"), ("affected_features", "Express Checkout"), ("related_tickets", "LARK-88")] {
        assert!(column(&impact, list, "name").contains(&name), "{list}: {impact}");
    }
    assert!(!impact["affected_prototypes"].as_array().unwrap().is_empty());
}

#[test]
fn a_ticket_is_found_by_its_words() {
    let found = demo().data("ticket_context", json!({ "query": "idempotency" }));
    assert_eq!((&found["ticket"]["name"], &found["external_links"][0]["provider"]), (&json!("LARK-88"), &json!("lark_bitable")));
    assert!(!found["linked_features"].as_array().unwrap().is_empty() && !listed(&found["linked_symbols"]).is_empty(), "{found}");
}

#[test]
fn a_feature_counts_its_end_to_end_tests() {
    let coverage = demo().data("feature_coverage", json!({}));
    let feature = &coverage["features"][0];
    assert_eq!((&coverage["status"], &feature["feature_name"], &feature["e2e_tests"]), (&json!("ok"), &json!("Express Checkout"), &json!(1)));
}

#[test]
fn the_overview_the_sequence_and_the_data_map_cover_every_layer() {
    let mut demo = Project::fixture("product-demo");
    let tools = tool_names();
    assert_eq!(tools.len(), 19, "{tools:?}");

    let overview = demo.data("full_graph_overview", json!({ "max_nodes": 20 }));
    assert!(listed(&overview["nodes"]).len() <= 20 && !overview["domains"].as_array().unwrap().is_empty());

    let sequence = demo.data("sequence_trace", json!({ "query": "Pay Now", "max_depth": 8 }));
    assert!(sequence["messages"].as_array().unwrap().len() >= 5, "{sequence}");
    let lifelines = column(&sequence, "lifelines", "id");
    assert!(["ui", "route", "db"].iter().all(|layer| lifelines.contains(layer)), "{lifelines:?}");

    let data = demo.data("data_erd_map", json!({}));
    let tables = column(&data, "tables", "name");
    assert!(data["status"] == "ok" && tables.contains(&"orders") && tables.contains(&"inventory"), "{data}");
    assert!(column(&data, "events", "name").contains(&"order.created"), "{data}");
}

#[test]
fn a_link_saved_over_http_shows_up_at_its_symbol() {
    let mut demo = demo();
    let server = serve(&mut demo);
    let read = |path: &str| {
        let answer = get(&server, path);
        assert_eq!(answer.status, 200, "{path}: {}", answer.text);
        answer.json()
    };
    let layers = read("/api/capabilities");
    assert_eq!((&layers["has_ui_layer"], &layers["has_product_manifest"]), (&json!(true), &json!(true)));
    let product = read("/api/product");
    assert_eq!((&product["status"], &product["features"][0]["name"]), (&json!("ok"), &json!("Express Checkout")));
    let trace = read("/api/trace-ux?q=Pay+Now&depth=8");
    assert_eq!(trace["entry_name"], "Pay Now");
    assert!(listed(&trace["steps"]).len() >= 5);
    assert_eq!(read("/api/ticket?q=LARK-88")["ticket"]["name"], "LARK-88");
    assert_eq!(read("/api/feature-coverage")["status"], "ok");

    let link = json!({
        "feature_id": "inventory-guard", "feature_name": "Inventory Guard", "symbol": "saveOrderRecord",
        "ticket_id": "LIN-404", "design_url": "https://inventory.framer.website/stock"
    });
    assert_eq!(request(&server, "POST", "/api/product/link", &link.to_string()).0, 201);
    let features = read("/api/ego?id=saveOrderRecord")["product_context"].take();
    assert!(column(&features, "features", "name").contains(&"Inventory Guard"), "{features}");
    server.shutdown();
}

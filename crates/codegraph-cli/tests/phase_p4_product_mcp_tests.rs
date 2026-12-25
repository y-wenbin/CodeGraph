use codegraph_cli::mcp::handle_jsonrpc_request;
use codegraph_cli::pipeline::run_adaptive_enrichment;
use codegraph_graph::{load_config, sync_tickets_from_file};
use codegraph_parser::index_repository;
use codegraph_store::GraphStore;
use serde_json::json;
use std::path::PathBuf;
use tempfile::tempdir;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn phase_p4_backtest_pure_code_repo_adapts_with_zero_product_noise() {
    let rust_repo = workspace_root().join("fixtures/polyglot/rust");
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("rust_only.db")).unwrap();

    index_repository(&rust_repo, &mut store, false).unwrap();
    let bundle = run_adaptive_enrichment(&rust_repo, &mut store, None).unwrap();

    // Pure Rust library repo: NO UI, NO prototypes, NO product manifest
    assert!(!bundle.capabilities.has_ui_layer);
    assert!(!bundle.capabilities.has_product_manifest);
    assert!(bundle.capabilities.design_sources.is_empty());

    // MCP `product_map` and `design_drift` degrade cleanly to `layer_not_present`
    let pmap = handle_jsonrpc_request(
        &rust_repo,
        &mut store,
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"product_map","arguments":{}}}),
    )
    .unwrap();
    assert_eq!(
        pmap["result"]["structuredContent"]["data"]["status"],
        "layer_not_present"
    );

    let drift = handle_jsonrpc_request(
        &rust_repo,
        &mut store,
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"design_drift","arguments":{}}}),
    )
    .unwrap();
    assert_eq!(
        drift["result"]["structuredContent"]["data"]["status"],
        "layer_not_present"
    );

    // MCP `context_pack` omits `product_context` completely (zero wasted tokens!)
    let ctx = handle_jsonrpc_request(
        &rust_repo,
        &mut store,
        &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"context_pack","arguments":{"target":"evaluate_rank"}}}),
    )
    .unwrap();
    assert!(
        ctx["result"]["structuredContent"]["data"]
            .get("product_context")
            .is_none(),
        "pure-code context_pack should omit empty product_context"
    );
}

#[test]
fn phase_p4_forward_full_product_demo_design_to_db_and_reverse_impact() {
    let demo_repo = workspace_root().join("fixtures/product-demo");
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("product_demo.db")).unwrap();

    index_repository(&demo_repo, &mut store, false).unwrap();
    let cfg = load_config(&demo_repo).unwrap();
    let lark_rep = sync_tickets_from_file(
        &mut store,
        &demo_repo.join(".codegraph/lark_tickets.json"),
        "lark_bitable",
        cfg.tickets.field_mappings.get("lark_bitable"),
    )
    .unwrap();
    assert_eq!(lark_rep.tickets_synced, 1);

    let bundle = run_adaptive_enrichment(&demo_repo, &mut store, None).unwrap();
    eprintln!("[FORWARD Phase P4 capabilities] {:?}", bundle.capabilities);
    assert!(bundle.capabilities.has_ui_layer);
    assert!(bundle.capabilities.has_product_manifest);
    assert!(bundle.capabilities.design_sources.contains(&"claude_artifact".to_string()));
    assert!(bundle.capabilities.design_sources.contains(&"framer".to_string()));
    assert!(bundle.capabilities.design_sources.contains(&"figma".to_string()));
    assert!(bundle.capabilities.ticket_sources.contains(&"lark_bitable".to_string()));

    // 1. MCP `trace_ux("Pay Now")`: FULL Click-to-Database trace crossing HTTP boundary!
    let ux = handle_jsonrpc_request(
        &demo_repo,
        &mut store,
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"trace_ux","arguments":{"query":"Pay Now","max_depth":8}}}),
    )
    .unwrap();
    let ux_data = &ux["result"]["structuredContent"]["data"];
    eprintln!(
        "[FORWARD Phase P4 trace_ux] entry={} prototypes={} e2e={} steps={}",
        ux_data["entry_name"],
        ux_data["linked_prototypes"].as_array().unwrap().len(),
        ux_data["e2e_tests"].as_array().unwrap().len(),
        ux_data["steps"].as_array().unwrap().len()
    );

    assert_eq!(ux_data["entry_name"], "Pay Now");
    assert!(
        ux_data["linked_prototypes"].as_array().unwrap().len() >= 2,
        "Pay Now should link to Claude Artifact + Framer/Figma prototypes"
    );
    assert_eq!(ux_data["e2e_tests"].as_array().unwrap().len(), 1);
    let step_names: Vec<&str> = ux_data["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["to_name"].as_str())
        .collect();
    assert!(step_names.contains(&"handlePay"), "steps={step_names:?}");
    assert!(step_names.contains(&"POST /api/orders"), "steps={step_names:?}");
    assert!(step_names.contains(&"registerOrderRoutes"), "steps={step_names:?}");
    assert!(step_names.contains(&"saveOrderRecord"), "steps={step_names:?}");
    assert!(step_names.contains(&"orders"), "steps={step_names:?}");
    assert!(step_names.contains(&"order.created"), "steps={step_names:?}");

    // 2. Reverse Product Impact: changing backend `saveOrderRecord` MUST surface Pay Now button,
    //    linked prototypes, Express Checkout feature, and LARK-88 ticket!
    let imp = handle_jsonrpc_request(
        &demo_repo,
        &mut store,
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"impact_analysis","arguments":{"targets":["saveOrderRecord"],"max_depth":4}}}),
    )
    .unwrap();
    let imp_data = &imp["result"]["structuredContent"]["data"];
    assert!(
        imp_data["affected_ui_elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|u| u["name"] == "Pay Now"),
        "backend impact_analysis must surface Pay Now button: {imp_data}"
    );
    assert!(imp_data["affected_features"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["name"] == "Express Checkout"));
    assert!(imp_data["related_tickets"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["name"] == "LARK-88"));
    assert!(!imp_data["affected_prototypes"].as_array().unwrap().is_empty());

    // 3. MCP `ticket_context("LARK-88")` + natural language search ("idempotency")
    let tk = handle_jsonrpc_request(
        &demo_repo,
        &mut store,
        &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"ticket_context","arguments":{"query":"idempotency"}}}),
    )
    .unwrap();
    let tk_data = &tk["result"]["structuredContent"]["data"];
    assert_eq!(tk_data["ticket"]["name"], "LARK-88");
    assert_eq!(tk_data["external_links"][0]["provider"], "lark_bitable");
    assert!(!tk_data["linked_features"].as_array().unwrap().is_empty());
    assert!(!tk_data["linked_symbols"].as_array().unwrap().is_empty());

    // 4. MCP `feature_coverage` verifies E2E coverage & flag tracking
    let cov = handle_jsonrpc_request(
        &demo_repo,
        &mut store,
        &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"feature_coverage","arguments":{}}}),
    )
    .unwrap();
    let cov_data = &cov["result"]["structuredContent"]["data"];
    assert_eq!(cov_data["status"], "ok");
    assert_eq!(cov_data["features"][0]["feature_name"], "Express Checkout");
    assert_eq!(cov_data["features"][0]["e2e_tests"], 1);
}

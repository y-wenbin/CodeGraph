use codegraph_graph::{
    build_hierarchical_clusters, context_pack, extract_framework_boundaries,
    generate_deterministic_summaries, trace_flow, upgrade_with_scip_json, ContextIntent,
};
use codegraph_parser::index_repository;
use codegraph_store::{EdgeKind, GraphStore, NodeKind, Provenance};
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
fn phase4_backtest_python_fixture_deterministic_summaries_cache_and_graceful_scip() {
    let py_dir = workspace_root().join("fixtures/polyglot/python");
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("python_summaries.db")).unwrap();

    index_repository(&py_dir, &mut store, false).unwrap();
    build_hierarchical_clusters(&mut store).unwrap();

    // Graceful degradation when no SCIP file is provided
    let scip_none = upgrade_with_scip_json(&mut store, None).unwrap();
    assert_eq!(scip_none.status, "skipped_no_scip_index");
    assert_eq!(scip_none.edges_upgraded, 0);

    // First pass: generate 100% deterministic summaries for all nodes
    let rep1 = generate_deterministic_summaries(&mut store).unwrap();
    assert!(rep1.total_nodes >= 5);
    assert_eq!(rep1.summaries_generated, rep1.total_nodes);
    assert_eq!(rep1.summaries_cached, 0);

    // Second pass with zero edits: 100% cache hit!
    let rep2 = generate_deterministic_summaries(&mut store).unwrap();
    assert_eq!(rep2.summaries_generated, 0);
    assert_eq!(rep2.summaries_cached, rep2.total_nodes);

    // Verify FTS5 indexes deterministic summaries automatically
    let repo_hits = store.locate("UserRepository", None, 5).unwrap();
    let user_repo = repo_hits
        .iter()
        .find(|h| h.node.name == "UserRepository")
        .unwrap();
    assert!(
        user_repo.node.summary.contains("extends BaseRepository"),
        "expected deterministic summary to mention inheritance, got: {}",
        user_repo.node.summary
    );
    eprintln!(
        "[BACKTEST Phase 4 UserRepository summary] {}",
        user_repo.node.summary
    );
}

#[test]
fn phase4_backtest_polymorphic_precision_uplift_ast_vs_scip() {
    let ts_fixture = workspace_root().join("fixtures/polyglot/ts");
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("ts_scip.db")).unwrap();

    index_repository(&ts_fixture, &mut store, false).unwrap();
    let before = store.stats().unwrap();
    assert_eq!(
        before
            .by_provenance
            .get("COMPILER_VERIFIED")
            .copied()
            .unwrap_or(0),
        0
    );

    // Create realistic SCIP JSON index linking polymorphic interface call `this.gateway.charge(...)`
    // in src/checkout.ts (line 14 -> 0-based line 13) to StripeGateway.charge in src/models.ts (line 11 -> 0-based line 10)
    // and marking StripeGateway as compiler-verified implementation of PaymentGateway.
    let scip_path = dir.path().join("scip.json");
    let scip_json = json!({
        "documents": [
            {
                "relative_path": "src/models.ts",
                "occurrences": [
                    { "range": [5, 17, 31], "symbol": "scip-ts npm demo 1.0 src/`models.ts`/PaymentGateway#", "symbol_roles": 1 },
                    { "range": [9, 13, 26], "symbol": "scip-ts npm demo 1.0 src/`models.ts`/StripeGateway#", "symbol_roles": 1 },
                    { "range": [10, 8, 14], "symbol": "scip-ts npm demo 1.0 src/`models.ts`/StripeGateway#charge().", "symbol_roles": 1 }
                ],
                "symbols": [
                    {
                        "symbol": "scip-ts npm demo 1.0 src/`models.ts`/StripeGateway#",
                        "relationships": [
                            {
                                "symbol": "scip-ts npm demo 1.0 src/`models.ts`/PaymentGateway#",
                                "is_implementation": true
                            }
                        ]
                    }
                ]
            },
            {
                "relative_path": "src/checkout.ts",
                "occurrences": [
                    { "range": [13, 24, 30], "symbol": "scip-ts npm demo 1.0 src/`models.ts`/StripeGateway#charge().", "symbol_roles": 0 }
                ],
                "symbols": []
            }
        ]
    });
    std::fs::write(&scip_path, serde_json::to_string_pretty(&scip_json).unwrap()).unwrap();

    let up = upgrade_with_scip_json(&mut store, Some(&scip_path)).unwrap();
    eprintln!(
        "[BACKTEST Phase 4 SCIP uplift] status={} docs={} upgraded={} added={}",
        up.status, up.documents_processed, up.edges_upgraded, up.compiler_verified_edges_added
    );
    assert_eq!(up.status, "upgraded");
    assert!(up.compiler_verified_edges_added >= 2);

    let after = store.stats().unwrap();
    let verified = after
        .by_provenance
        .get("COMPILER_VERIFIED")
        .copied()
        .unwrap_or(0);
    assert!(
        verified >= 2,
        "expected >=2 COMPILER_VERIFIED edges after SCIP upgrade, got {verified}"
    );
}

#[test]
fn phase4_forward_framework_boundaries_route_to_db_to_event_trace() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("fullstack");
    std::fs::create_dir_all(repo.join("web")).unwrap();
    std::fs::create_dir_all(repo.join("api")).unwrap();

    std::fs::write(
        repo.join("web/client.ts"),
        r#"
export async function submitOrder(payload: any) {
  return axios.post("/api/orders", payload);
}
"#,
    )
    .unwrap();

    std::fs::write(
        repo.join("api/orders.ts"),
        r#"
export function saveOrderRecord(order: any) {
  const check = "SELECT id, stock FROM inventory WHERE sku = $1";
  const ins = "INSERT INTO orders (id, total) VALUES ($1, $2)";
  eventBus.publish("order.created", order);
  return { check, ins };
}

export function registerOrderRoutes(app: any) {
  app.post("/api/orders", (req: any) => {
    return saveOrderRecord(req.body);
  });
}

export function startWorkers(eventBus: any) {
  eventBus.subscribe("order.created", (evt: any) => evt);
}
"#,
    )
    .unwrap();

    let mut store = GraphStore::open(&repo.join(".codegraph/graph.db")).unwrap();
    index_repository(&repo, &mut store, false).unwrap();
    let fw = extract_framework_boundaries(&repo, &mut store).unwrap();
    build_hierarchical_clusters(&mut store).unwrap();
    let sum = generate_deterministic_summaries(&mut store).unwrap();

    eprintln!(
        "[FORWARD Phase 4 fullstack] routes={} tables={} events={} fw_edges={} summaries={}",
        fw.routes_found, fw.tables_found, fw.events_found, fw.framework_edges_added, sum.summaries_generated
    );

    assert_eq!(fw.routes_found, 1);
    assert_eq!(fw.tables_found, 2); // inventory + orders
    assert_eq!(fw.events_found, 1); // order.created
    assert!(fw.framework_edges_added >= 6);

    let edges = store.list_edges().unwrap();
    assert!(edges.iter().any(|e| e.kind == EdgeKind::CallsRoute && e.provenance == Provenance::FrameworkRule));
    assert!(edges.iter().any(|e| e.kind == EdgeKind::ExposesRoute && e.provenance == Provenance::FrameworkRule));
    assert!(edges.iter().any(|e| e.kind == EdgeKind::ReadsTable && e.dst_id == "table::inventory"));
    assert!(edges.iter().any(|e| e.kind == EdgeKind::WritesTable && e.dst_id == "table::orders"));
    assert!(edges.iter().any(|e| e.kind == EdgeKind::PublishesEvent && e.dst_id == "event::order.created"));
    assert!(edges.iter().any(|e| e.kind == EdgeKind::SubscribesEvent && e.dst_id == "event::order.created"));

    // End-to-end trace_flow from route registration -> saveOrderRecord -> DB tables & event!
    let flow = trace_flow(&store, "registerOrderRoutes", 5).unwrap();
    assert!(flow.steps.iter().any(|s| s.to_id == "route::POST /api/orders"));
    assert!(flow.steps.iter().any(|s| s.to_name == "saveOrderRecord"));
    assert!(flow.steps.iter().any(|s| s.to_id == "table::orders"));
    assert!(flow.steps.iter().any(|s| s.to_id == "event::order.created"));

    // Deterministic summary on saveOrderRecord must capture DB + Event boundaries!
    let pack = context_pack(&store, "saveOrderRecord", ContextIntent::Debug, 1500).unwrap();
    assert!(
        pack.target.summary.contains("reads table inventory")
            && pack.target.summary.contains("writes table orders"),
        "unexpected summary: {}",
        pack.target.summary
    );
    assert!(pack.framework_links.len() >= 3);
}

#[test]
fn phase4_forward_polyglot_fixtures_routes_and_sql() {
    // Verify our existing TS and Python polyglot fixtures pick up routes & SQL tables automatically
    for (folder, expect_route, expect_table) in [
        ("ts", true, false),
        ("python", true, true),
    ] {
        let dir = tempdir().unwrap();
        let mut store = GraphStore::open(&dir.path().join(format!("{folder}.db"))).unwrap();
        let fixture = workspace_root().join("fixtures/polyglot").join(folder);
        index_repository(&fixture, &mut store, false).unwrap();
        let fw = extract_framework_boundaries(&fixture, &mut store).unwrap();
        generate_deterministic_summaries(&mut store).unwrap();

        if expect_route {
            assert!(fw.routes_found >= 1, "[{folder}] expected >=1 HTTP route");
            let routes = store.locate("/api/", Some(&NodeKind::Route), 5).unwrap();
            assert!(!routes.is_empty(), "[{folder}] route should be searchable via FTS5");
        }
        if expect_table {
            assert!(fw.tables_found >= 1, "[{folder}] expected >=1 SQL table");
        }
    }
}

use codegraph_cli::mcp::handle_jsonrpc_request;
use codegraph_graph::{
    arch_map, build_hierarchical_clusters, context_pack, detect_file_cycles, detect_utility_hubs,
    generate_bounded_markdown_report, impact_analysis, trace_flow, ContextIntent,
};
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
fn phase3_backtest_self_dogfood_clustering_cohesion_and_bounded_report() {
    let crates_dir = workspace_root().join("crates");
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("crates.db")).unwrap();

    index_repository(&crates_dir, &mut store, false).unwrap();
    let cl = build_hierarchical_clusters(&mut store).unwrap();
    eprintln!(
        "[BACKTEST Phase 3 crates/] domains={} modules={} mean_cohesion={} hubs={:?}",
        cl.domains, cl.modules, cl.mean_cohesion, cl.utility_hubs_dampened
    );

    assert!(cl.modules >= 10, "crates/ should cluster into >=10 cohesive modules");
    assert!(
        cl.mean_cohesion > 0.30,
        "expected mean_cohesion > 0.30, got {}",
        cl.mean_cohesion
    );

    // Strict token budget check on high-connectivity `index_repository`
    let pack = context_pack(&store, "index_repository", ContextIntent::Edit, 350).unwrap();
    assert_eq!(pack.target.name, "index_repository");
    assert!(
        pack.estimated_tokens <= 350,
        "context_pack exceeded budget: {} > 350",
        pack.estimated_tokens
    );

    // Bounded Markdown report check (<= 20 mermaid node definitions)
    let md = generate_bounded_markdown_report(&store, "codegraph").unwrap();
    assert!(md.contains("```mermaid"));
    assert!(md.contains("flowchart LR"));
    let mermaid_block = md
        .split("```mermaid")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let node_lines = mermaid_block
        .lines()
        .filter(|l| l.contains("[\""))
        .count();
    assert!(node_lines <= 20, "mermaid diagram exceeded 20 nodes: {node_lines}");
}

#[test]
fn phase3_backtest_self_dogfood_arch_map_and_impact() {
    let crates_dir = workspace_root().join("crates");
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("crates_arch.db")).unwrap();

    index_repository(&crates_dir, &mut store, false).unwrap();
    let cl = build_hierarchical_clusters(&mut store).unwrap();
    let map = arch_map(&store, "domains", None).unwrap();
    eprintln!(
        "[BACKTEST Phase 3 crates/ arch_map] domains={} modules={} cohesion={} cycles={}",
        cl.domains,
        cl.modules,
        cl.mean_cohesion,
        map.circular_dependencies.len()
    );
    assert!(map.domains.len() >= 4, "expected >=4 workspace crate domains");
    assert!(map.domains.len() <= 20, "arch_map domains must stay compact");

    let hits = store.locate("index_repository", None, 5).unwrap();
    assert!(!hits.is_empty());
    let impact = impact_analysis(&store, &[hits[0].node.id.clone()], 2).unwrap();
    assert!(!impact.affected_files.is_empty());
}

#[test]
fn phase3_forward_utility_hub_dampening_prevents_domain_collapse() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(repo.join("utils")).unwrap();
    std::fs::create_dir_all(repo.join("billing")).unwrap();
    std::fs::create_dir_all(repo.join("shipping")).unwrap();

    std::fs::write(
        repo.join("utils/logger.ts"),
        "export function logInfo(msg: string) { return msg; }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("billing/invoice.ts"),
        r#"
import { logInfo } from "../utils/logger";
export function calcSubtotal(x: number) { logInfo("sub"); return x; }
export function calcTax(x: number) { logInfo("tax"); return calcSubtotal(x) * 0.1; }
export function issueInvoice(x: number) { logInfo("issue"); return calcTax(x) + calcSubtotal(x); }
"#,
    )
    .unwrap();
    std::fs::write(
        repo.join("shipping/dispatch.ts"),
        r#"
import { logInfo } from "../utils/logger";
export function pickBox(w: number) { logInfo("box"); return w; }
export function printLabel(w: number) { logInfo("label"); return pickBox(w); }
export function shipParcel(w: number) { logInfo("ship"); return printLabel(w); }
"#,
    )
    .unwrap();

    let mut store = GraphStore::open(&dir.path().join("hub.db")).unwrap();
    index_repository(&repo, &mut store, false).unwrap();

    let nodes = store.list_nodes().unwrap();
    let edges = store.list_edges().unwrap();
    let hubs = detect_utility_hubs(&nodes, &edges);
    assert!(
        hubs.iter().any(|id| id.contains("logInfo")),
        "expected logInfo to be flagged as a utility hub, got {:?}",
        hubs
    );

    build_hierarchical_clusters(&mut store).unwrap();
    let inv = store.locate("issueInvoice", None, 1).unwrap()[0].node.clone();
    let ship = store.locate("shipParcel", None, 1).unwrap()[0].node.clone();
    assert_ne!(
        inv.community_id, ship.community_id,
        "billing and shipping must NOT collapse into the same cluster via Logger hub!"
    );
}

#[test]
fn phase3_forward_mcp_protocol_zero_staleness_annotations_and_cycles() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::create_dir_all(repo.join("tests")).unwrap();

    std::fs::write(
        repo.join("src/pricing.ts"),
        "export function computeDiscount(total: number): number { return total * 0.9; }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("src/checkout.ts"),
        "import { computeDiscount } from './pricing';\nexport function checkout(total: number) { return computeDiscount(total); }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("tests/checkout.test.ts"),
        "import { checkout } from '../src/checkout';\nexport function testCheckout() { return checkout(100); }\n",
    )
    .unwrap();

    let mut store = GraphStore::open(&repo.join(".codegraph/graph.db")).unwrap();
    index_repository(&repo, &mut store, false).unwrap();
    build_hierarchical_clusters(&mut store).unwrap();
    store.save_snapshot("baseline", "HEAD").unwrap();

    // 1. MCP initialize
    let init = handle_jsonrpc_request(
        &repo,
        &mut store,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"}),
    )
    .unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "codegraph-mcp");

    // 2. MCP tools/list exposes all adaptive code + product + multi-repo + knowledge tools
    let list = handle_jsonrpc_request(
        &repo,
        &mut store,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    )
    .unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    assert!(tools.len() >= 16, "expected >=16 MCP tools, got {}", tools.len());

    // 3. Pin an annotation via MCP `annotate`, then verify `context_pack` includes it & obeys budget
    let target_id = store.locate("checkout", None, 1).unwrap()[0].node.id.clone();
    let ann_resp = handle_jsonrpc_request(
        &repo,
        &mut store,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "annotate",
                "arguments": {
                    "target_id": target_id,
                    "body": "ADR-12: Always validate currency rounding before discount.",
                    "kind": "adr"
                }
            }
        }),
    )
    .unwrap();
    assert!(ann_resp["result"]["isError"].is_null());
    assert!(repo.join(".codegraph/annotations.yaml").exists());

    let ctx_resp = handle_jsonrpc_request(
        &repo,
        &mut store,
        &json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "context_pack",
                "arguments": { "target": "checkout", "intent": "edit", "token_budget": 1000 }
            }
        }),
    )
    .unwrap();
    let ctx_data = &ctx_resp["result"]["structuredContent"]["data"];
    assert_eq!(ctx_data["annotations"].as_array().unwrap().len(), 1);
    assert!(!ctx_data["tests"].as_array().unwrap().is_empty());
    assert!(ctx_data["estimated_tokens"].as_u64().unwrap() <= 1000);

    // 4. Trace flow checkout -> computeDiscount
    let flow = trace_flow(&store, "checkout", 4).unwrap();
    assert!(flow.steps.iter().any(|s| s.to_name == "computeDiscount"));

    // 5. LIVE MUTATION without manual re-index: introduce a cycle pricing.ts <-> checkout.ts + new fn
    std::fs::write(
        repo.join("src/pricing.ts"),
        "import { checkout } from './checkout';\nexport function computeDiscount(total: number): number { return total * 0.9; }\nexport function promoFallback(n: number) { return checkout(n); }\n",
    )
    .unwrap();

    // Immediately call MCP `locate` -> zero-staleness pre-check must auto-reindex dirty file!
    let loc_resp = handle_jsonrpc_request(
        &repo,
        &mut store,
        &json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": { "name": "locate", "arguments": { "query": "promoFallback" } }
        }),
    )
    .unwrap();
    let fresh = &loc_resp["result"]["structuredContent"]["freshness"];
    assert!(fresh["dirty_files_reindexed"].as_u64().unwrap() >= 1);
    let hits = loc_resp["result"]["structuredContent"]["data"]
        .as_array()
        .unwrap();
    assert!(!hits.is_empty(), "live mutation symbol must be immediately found via MCP");

    // 6. MCP `graph_diff` must detect both added edge AND new circular dependency!
    let diff_resp = handle_jsonrpc_request(
        &repo,
        &mut store,
        &json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": { "name": "graph_diff", "arguments": { "base_snapshot": "baseline" } }
        }),
    )
    .unwrap();
    let diff_data = &diff_resp["result"]["structuredContent"]["data"];
    assert!(!diff_data["diff"]["added_edges"].as_array().unwrap().is_empty());
    let cycles = detect_file_cycles(&store).unwrap();
    assert_eq!(cycles.len(), 1, "expected 1 circular dependency pricing <-> checkout");
}

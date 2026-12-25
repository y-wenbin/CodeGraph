use codegraph_cli::mcp::handle_jsonrpc_request;
use codegraph_cli::pipeline::run_adaptive_enrichment;
use codegraph_cli::pr_walkthrough::generate_pr_walkthrough;
use codegraph_graph::evaluate_policy;
use codegraph_parser::{index_repository, sync_dirty_files};
use codegraph_store::GraphStore;
use serde_json::json;
use std::path::PathBuf;
use std::process::Command;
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
fn phase_e2_forward_mcp_overview_sequence_and_erd_lenses() {
    let demo_repo = workspace_root().join("fixtures/product-demo");
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("e2_demo.db")).unwrap();

    index_repository(&demo_repo, &mut store, false).unwrap();
    run_adaptive_enrichment(&demo_repo, &mut store, None).unwrap();

    // 1. tools/list exposes all 19 MCP tools including the 3 new lenses
    let list = handle_jsonrpc_request(
        &demo_repo,
        &mut store,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    )
    .unwrap();
    let tool_names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert_eq!(tool_names.len(), 19, "expected 19 MCP tools, got {:?}", tool_names);
    assert!(tool_names.contains(&"full_graph_overview"));
    assert!(tool_names.contains(&"sequence_trace"));
    assert!(tool_names.contains(&"data_erd_map"));

    // 2. full_graph_overview returns bounded topology
    let ov = handle_jsonrpc_request(
        &demo_repo,
        &mut store,
        &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"full_graph_overview","arguments":{"max_nodes":20}}}),
    )
    .unwrap();
    let ov_data = &ov["result"]["structuredContent"]["data"];
    assert!(ov_data["nodes"].as_array().unwrap().len() <= 20);
    assert!(!ov_data["domains"].as_array().unwrap().is_empty());

    // 3. sequence_trace("Pay Now") emits multi-lifeline cross-layer swimlane messages
    let seq = handle_jsonrpc_request(
        &demo_repo,
        &mut store,
        &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"sequence_trace","arguments":{"query":"Pay Now","max_depth":8}}}),
    )
    .unwrap();
    let seq_data = &seq["result"]["structuredContent"]["data"];
    let msgs = seq_data["messages"].as_array().unwrap();
    let lifelines: Vec<&str> = seq_data["lifelines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|l| l["id"].as_str())
        .collect();
    eprintln!("[FORWARD Phase E2 sequence_trace] lifelines={:?} msgs={}", lifelines, msgs.len());
    assert!(msgs.len() >= 5, "expected >=5 swimlane messages, got {}", msgs.len());
    assert!(lifelines.contains(&"ui"));
    assert!(lifelines.contains(&"route"));
    assert!(lifelines.contains(&"db"));

    // 4. data_erd_map captures orders + inventory tables and order.created event
    let erd = handle_jsonrpc_request(
        &demo_repo,
        &mut store,
        &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"data_erd_map","arguments":{}}}),
    )
    .unwrap();
    let erd_data = &erd["result"]["structuredContent"]["data"];
    assert_eq!(erd_data["status"], "ok");
    let table_names: Vec<&str> = erd_data["tables"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    let event_names: Vec<&str> = erd_data["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["name"].as_str())
        .collect();
    assert!(table_names.contains(&"orders"));
    assert!(table_names.contains(&"inventory"));
    assert!(event_names.contains(&"order.created"));
}

#[test]
fn phase_e2_forward_pr_walkthrough_git_diff_and_cycle_delta() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("pr_repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::create_dir_all(repo.join("tests")).unwrap();

    std::fs::write(
        repo.join("src/b.ts"),
        "export function helperB(x: number) { return x * 2; }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("src/a.ts"),
        "import { helperB } from './b';\nexport function runA(x: number) { return helperB(x) + 1; }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("tests/b.test.ts"),
        "import { helperB } from '../src/b';\nexport function testHelperB() { return helperB(3); }\n",
    )
    .unwrap();

    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["config", "user.name", "Test User"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "baseline"]);

    // Commit 2: introduce a circular import b.ts -> a.ts
    std::fs::write(
        repo.join("src/b.ts"),
        "import { runA } from './a';\nexport function helperB(x: number) { return x > 0 ? x * 2 : runA(1); }\n",
    )
    .unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "PR introducing cycle"]);

    let mut store = GraphStore::open(&repo.join(".codegraph/graph.db")).unwrap();
    index_repository(&repo, &mut store, true).unwrap();
    run_adaptive_enrichment(&repo, &mut store, None).unwrap();

    let wt = generate_pr_walkthrough(&repo, &store, "HEAD~1").unwrap();
    eprintln!(
        "[FORWARD Phase E2 pr-walkthrough] added={} removed={} new_cycles={} tests={}",
        wt.structural_diff.added_edges.len(),
        wt.structural_diff.removed_edges.len(),
        wt.new_cycles.len(),
        wt.tests_to_run.len()
    );
    assert!(wt.changed_files.contains(&"src/b.ts".to_string()));
    assert!(!wt.structural_diff.added_edges.is_empty());
    assert_eq!(wt.new_cycles.len(), 1, "must detect exact +1 new import cycle");
    assert!(wt.tests_to_run.iter().any(|t| t.name == "testHelperB"));
    assert!(wt.markdown.contains("CodeGraph PR Architecture Walkthrough"));
    assert!(wt.markdown.contains("New Circular Dependencies"));
}

#[test]
fn phase_e2_forward_ci_policy_gate_transitive_forbid_paths_and_cycles() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("policy_repo");
    std::fs::create_dir_all(repo.join(".codegraph")).unwrap();
    std::fs::create_dir_all(repo.join("web")).unwrap();
    std::fs::create_dir_all(repo.join("helper")).unwrap();
    std::fs::create_dir_all(repo.join("db")).unwrap();

    std::fs::write(
        repo.join(".codegraph/policy.yaml"),
        r#"
version: 1
forbid_paths:
  - name: "No transitive web -> db access"
    from: "web/**"
    to: "db/**"
    max_depth: 5
max_cycles: 0
"#,
    )
    .unwrap();

    std::fs::write(
        repo.join("db/repo.ts"),
        "export function queryUsers() { return 'SELECT id FROM users'; }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("helper/bridge.ts"),
        "import { queryUsers } from '../db/repo';\nexport function loadBridge() { return queryUsers(); }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("web/page.ts"),
        "import { loadBridge } from '../helper/bridge';\nexport function renderPage() { return loadBridge(); }\n",
    )
    .unwrap();

    let mut store = GraphStore::open(&repo.join(".codegraph/graph.db")).unwrap();
    index_repository(&repo, &mut store, false).unwrap();
    run_adaptive_enrichment(&repo, &mut store, None).unwrap();

    // 1. Transitive violation web -> helper -> db MUST fail the policy gate
    let rep_fail = evaluate_policy(&repo, &store, None).unwrap();
    assert!(!rep_fail.passed, "expected policy check to fail on transitive web -> db path");
    assert!(
        rep_fail
            .violations
            .iter()
            .any(|v| v.category == "forbid_paths" && v.path.len() >= 3),
        "expected 3-hop witness path in violation, got {:?}",
        rep_fail.violations
    );

    // 2. Fix violation (remove web -> helper import/call) -> MUST pass!
    std::fs::write(
        repo.join("web/page.ts"),
        "export function renderPage() { return 'clean'; }\n",
    )
    .unwrap();
    sync_dirty_files(&repo, &mut store).unwrap();
    run_adaptive_enrichment(&repo, &mut store, None).unwrap();

    let rep_pass = evaluate_policy(&repo, &store, None).unwrap();
    assert!(
        rep_pass.passed,
        "expected policy check to pass after removing forbidden edge, got {:?}",
        rep_pass.violations
    );
}

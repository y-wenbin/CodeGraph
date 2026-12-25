use codegraph_cli::mcp::{handle_jsonrpc_request, McpSession};
use codegraph_cli::pipeline::run_adaptive_enrichment;
use codegraph_cli::workspace::StorageMode;
use codegraph_graph::{
    context_pack, load_knowledge_manifest, review_knowledge_item, ContextIntent,
};
use codegraph_parser::{index_repository, sync_dirty_files};
use codegraph_store::{GraphStore, Provenance};
use serde_json::json;
use tempfile::tempdir;

#[test]
fn phase_e1b_forward_commit_verified_agent_knowledge_lifecycle_and_readonly() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("agent_kb_repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();

    std::fs::write(
        repo.join("src/payments.ts"),
        "export function chargeCard(idempotencyKey: string, cents: number) {\n  if (!idempotencyKey) throw new Error('missing key');\n  return cents > 0;\n}\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("src/notes.ts"),
        "// line 1\n// line 2\nexport const MAX_RETRIES = 3;\n",
    )
    .unwrap();

    let mut store = GraphStore::open(&repo.join(".codegraph/graph.db")).unwrap();
    index_repository(&repo, &mut store, false).unwrap();
    run_adaptive_enrichment(&repo, &mut store, None).unwrap();

    // 1. Reject invalid anchors (missing file, path traversal, out-of-range line, bad commit)
    let bad_path = handle_jsonrpc_request(
        &repo,
        &mut store,
        &json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {
                "name": "upsert_concept",
                "arguments": {
                    "name": "Bad Path",
                    "summary": "Should fail",
                    "source_file": "../escape.ts",
                    "line": 1,
                    "verified_commit": "abc1234"
                }
            }
        }),
    )
    .unwrap();
    assert_eq!(bad_path["result"]["isError"], true);

    let bad_line = handle_jsonrpc_request(
        &repo,
        &mut store,
        &json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {
                "name": "upsert_concept",
                "arguments": {
                    "name": "Bad Line",
                    "summary": "Line out of bounds",
                    "source_file": "src/payments.ts",
                    "line": 999,
                    "verified_commit": "abc1234"
                }
            }
        }),
    )
    .unwrap();
    assert_eq!(bad_line["result"]["isError"], true);

    // 2. Valid upsert_concept persists to .codegraph/knowledge.yaml under AgentInferred
    let ok_concept = handle_jsonrpc_request(
        &repo,
        &mut store,
        &json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {
                "name": "upsert_concept",
                "arguments": {
                    "name": "Idempotent Billing",
                    "summary": "Every charge must require a client idempotency key.",
                    "rationale": "Prevents duplicate Stripe charges during retries.",
                    "source_file": "src/payments.ts",
                    "line": 2,
                    "verified_commit": "deadbeef"
                }
            }
        }),
    )
    .unwrap();
    assert!(ok_concept["result"]["isError"].is_null());
    assert!(repo.join(".codegraph/knowledge.yaml").is_file());
    let concept_id = ok_concept["result"]["structuredContent"]["data"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(concept_id, "concept::idempotent-billing");

    // 3. Valid link_nodes connects concept -> chargeCard under Provenance::AgentInferred
    let charge_id = store.locate("chargeCard", None, 1).unwrap()[0].node.id.clone();
    let ok_link = handle_jsonrpc_request(
        &repo,
        &mut store,
        &json!({
            "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": {
                "name": "link_nodes",
                "arguments": {
                    "src_id": concept_id,
                    "dst_id": charge_id,
                    "kind": "RATIONALE_FOR",
                    "rationale": "chargeCard enforces the idempotency invariant on line 2",
                    "source_file": "src/notes.ts",
                    "line": 3,
                    "verified_commit": "deadbeef"
                }
            }
        }),
    )
    .unwrap();
    assert!(ok_link["result"]["isError"].is_null());
    let link_id = ok_link["result"]["structuredContent"]["data"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Verify edge stored with AGENT_INFERRED provenance and surfaced in context_pack
    let in_edges = store.neighbors_in(&charge_id).unwrap();
    assert!(in_edges
        .iter()
        .any(|e| e.src_id == concept_id && e.provenance == Provenance::AgentInferred));
    let pack = context_pack(&store, "chargeCard", ContextIntent::Edit, 2000).unwrap();
    assert!(
        pack.agent_knowledge
            .iter()
            .any(|k| k.node_id == concept_id && k.provenance == "AGENT_INFERRED"),
        "context_pack should include linked agent concepts"
    );

    // 4. --read-only MCP session MUST reject upsert_concept and link_nodes
    let home = dir.path().join("cg_home");
    let mut ro_session = McpSession::new(repo.clone(), true, StorageMode::Local, home, None);
    let ro_concept = ro_session
        .handle_request(&json!({
            "jsonrpc": "2.0", "id": 10, "method": "tools/call",
            "params": {
                "name": "upsert_concept",
                "arguments": {
                    "name": "Blocked Concept",
                    "summary": "Blocked in read-only mode",
                    "source_file": "src/payments.ts",
                    "line": 1,
                    "verified_commit": "deadbeef"
                }
            }
        }))
        .unwrap();
    assert_eq!(ro_concept["result"]["isError"], true);
    let ro_link = ro_session
        .handle_request(&json!({
            "jsonrpc": "2.0", "id": 11, "method": "tools/call",
            "params": {
                "name": "link_nodes",
                "arguments": {
                    "src_id": concept_id,
                    "dst_id": charge_id,
                    "source_file": "src/payments.ts",
                    "line": 1,
                    "verified_commit": "deadbeef"
                }
            }
        }))
        .unwrap();
    assert_eq!(ro_link["result"]["isError"], true);

    // 5. Anchor staleness detection on re-index: delete src/notes.ts -> link becomes stale!
    std::fs::remove_file(repo.join("src/notes.ts")).unwrap();
    sync_dirty_files(&repo, &mut store).unwrap();
    let enr = run_adaptive_enrichment(&repo, &mut store, None).unwrap();
    assert_eq!(enr.knowledge.stale_concepts, 0);
    assert_eq!(enr.knowledge.stale_links, 1);
    let manifest_after = load_knowledge_manifest(&repo).unwrap();
    assert!(manifest_after.links[0].stale);
    assert!(!manifest_after.links[0].stale_reason.is_empty());

    // 6. Human Approve promotes link provenance to HUMAN_ANNOTATED; Dismiss removes concept & link
    let rep_app = review_knowledge_item(&repo, &mut store, "link", &link_id, "approve").unwrap();
    assert_eq!(rep_app.approved_items, 1);
    let in_edges_approved = store.neighbors_in(&charge_id).unwrap();
    assert!(in_edges_approved
        .iter()
        .any(|e| e.src_id == concept_id && e.provenance == Provenance::HumanAnnotated));

    let rep_dis =
        review_knowledge_item(&repo, &mut store, "concept", &concept_id, "dismiss").unwrap();
    assert_eq!(rep_dis.concepts_total, 0);
    assert_eq!(rep_dis.links_total, 0);
    assert!(store.get_node(&concept_id).unwrap().is_none());
}

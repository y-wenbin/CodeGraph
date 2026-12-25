use codegraph_cli::pipeline::run_adaptive_enrichment;
use codegraph_graph::{
    build_hierarchical_clusters, context_pack, detect_file_cycles, extract_framework_boundaries,
    node_is_hub, trace_flow, ContextIntent,
};
use codegraph_parser::{index_repository, sync_dirty_files};
use codegraph_store::{Edge, EdgeKind, FileRecord, GraphStore, Node, NodeKind, Provenance, SCHEMA_VERSION};
use std::time::Instant;
use tempfile::tempdir;

#[test]
fn phase_e1a_backtest_v2_to_v3_lossless_schema_migration() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("legacy_v2.db");

    // 1. Create DB and simulate a pre-v3 (v2) database without `enriched_hash` or `file_refs`
    {
        let mut store = GraphStore::open(&db_path).unwrap();
        let file = FileRecord {
            path: "src/app.ts".into(),
            lang: "typescript".into(),
            content_hash: "abc123".into(),
            mtime_ns: 100,
            loc: 20,
            git_churn: 3,
            last_modified_ts: 1700000000,
        };
        let n = Node::new(
            "fn::src/app.ts::start",
            NodeKind::Function,
            "start",
            "src/app.ts::start",
            "src/app.ts",
            1,
            10,
        );
        store.replace_file_graph(&file, &[n], &[]).unwrap();

        // Downgrade schema to exact v2 structure
        store
            .conn()
            .execute_batch(
                r#"
                DROP TABLE file_refs;
                CREATE TABLE files_v2 (
                    path TEXT PRIMARY KEY,
                    lang TEXT NOT NULL,
                    content_hash TEXT NOT NULL,
                    mtime_ns INTEGER NOT NULL DEFAULT 0,
                    loc INTEGER NOT NULL DEFAULT 0,
                    git_churn INTEGER NOT NULL DEFAULT 0,
                    last_modified_ts INTEGER NOT NULL DEFAULT 0
                );
                INSERT INTO files_v2 SELECT path, lang, content_hash, mtime_ns, loc, git_churn, last_modified_ts FROM files;
                DROP TABLE files;
                ALTER TABLE files_v2 RENAME TO files;
                "#,
            )
            .unwrap();
        store.set_meta("schema_version", "2").unwrap();
    }

    // 2. Reopen with v3 -> must migrate losslessly in place
    let store = GraphStore::open(&db_path).unwrap();
    assert_eq!(
        store.get_meta("schema_version").unwrap().as_deref(),
        Some(SCHEMA_VERSION.to_string().as_str())
    );
    let files = store.list_files().unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "src/app.ts");
    assert_eq!(files[0].git_churn, 3);
    let enriched = store.list_file_enriched_hashes().unwrap();
    assert_eq!(enriched.get("src/app.ts").map(|s| s.as_str()), Some(""));
    assert_eq!(store.count_file_refs().unwrap(), 0);
    assert!(store.get_node("fn::src/app.ts::start").unwrap().is_some());
}

#[test]
fn phase_e1a_forward_iterative_tarjan_deep_chain_no_stack_overflow() {
    let mut store = GraphStore::open_in_memory().unwrap();
    let depth = 4_000usize;
    let mut edges = Vec::with_capacity(depth + 3);
    for i in 0..depth {
        edges.push(Edge::new(
            format!("file::f_{i}.ts"),
            format!("file::f_{}.ts", i + 1),
            EdgeKind::Imports,
            Provenance::AstExtracted,
            0.95,
            1,
        ));
    }
    // Add one 3-file cycle at the tail of the chain
    edges.push(Edge::new(
        "file::cyc_a.ts",
        "file::cyc_b.ts",
        EdgeKind::Imports,
        Provenance::AstExtracted,
        0.95,
        1,
    ));
    edges.push(Edge::new(
        "file::cyc_b.ts",
        "file::cyc_c.ts",
        EdgeKind::Imports,
        Provenance::AstExtracted,
        0.95,
        1,
    ));
    edges.push(Edge::new(
        "file::cyc_c.ts",
        "file::cyc_a.ts",
        EdgeKind::Imports,
        Provenance::AstExtracted,
        0.95,
        1,
    ));
    store.upsert_edges(&edges).unwrap();

    let cycles = detect_file_cycles(&store).unwrap();
    assert_eq!(cycles.len(), 1);
    assert_eq!(
        cycles[0],
        vec!["file::cyc_a.ts", "file::cyc_b.ts", "file::cyc_c.ts"]
    );
}

#[test]
fn phase_e1a_forward_domain_cohesion_is_hub_and_indexed_queries() {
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
export function shipParcel(w: number) { logInfo("ship"); return pickBox(w); }
"#,
    )
    .unwrap();

    let mut store = GraphStore::open(&dir.path().join("hub_cohesion.db")).unwrap();
    index_repository(&repo, &mut store, false).unwrap();
    build_hierarchical_clusters(&mut store).unwrap();

    // 1. Level-0 domains must now report real cohesion (> 0.0, not hardcoded 0.0!)
    let comms = store.list_communities().unwrap();
    let level0: Vec<_> = comms.iter().filter(|c| c.level == 0).collect();
    assert!(level0.len() >= 3);
    for d in &level0 {
        assert!(
            d.cohesion > 0.0,
            "expected real Level-0 domain cohesion > 0.0 for {}, got {}",
            d.name,
            d.cohesion
        );
    }

    // 2. `is_hub` must be persisted in `nodes.metrics_json` for `logInfo`
    let log_node = store.locate("logInfo", None, 1).unwrap()[0].node.clone();
    assert!(node_is_hub(&log_node), "expected logInfo to have is_hub=true persisted");

    // 3. `trace_flow` skips persisted utility hub while still reaching real callees
    let flow = trace_flow(&store, "issueInvoice", 4).unwrap();
    assert!(flow.steps.iter().any(|s| s.to_name == "calcTax"));
    assert!(flow.steps.iter().any(|s| s.to_name == "calcSubtotal"));
    assert!(
        !flow.steps.iter().any(|s| s.to_name == "logInfo"),
        "trace_flow should skip persisted utility hub logInfo"
    );

    // 4. `context_pack` works via indexed queries and deprioritizes utility hubs
    let pack = context_pack(&store, "issueInvoice", ContextIntent::Edit, 2000).unwrap();
    assert!(pack.callees.iter().any(|c| c.name == "calcTax"));
}

#[test]
fn phase_e1a_forward_tightened_routes_symbol_resolution_and_config_limits() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("hygiene");
    std::fs::create_dir_all(repo.join(".codegraph")).unwrap();
    std::fs::create_dir_all(repo.join("mod_a")).unwrap();
    std::fs::create_dir_all(repo.join("mod_b")).unwrap();
    std::fs::create_dir_all(repo.join("mod_c")).unwrap();

    // Wire max_file_bytes config limit
    std::fs::write(
        repo.join(".codegraph/config.yaml"),
        "index:\n  max_file_bytes: 512\ntickets:\n  diff_hunk_commits: 50\n",
    )
    .unwrap();

    // Oversized file (>512 bytes) should be skipped automatically by config
    let big_content = format!(
        "export function hugeSkipped() {{ return \"{}\"; }}\n",
        "x".repeat(600)
    );
    std::fs::write(repo.join("mod_a/big.ts"), big_content).unwrap();

    // Ambiguous `parse` defined in two separate modules
    std::fs::write(
        repo.join("mod_a/a.ts"),
        "export function parse(s: string) { return s.trim(); }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("mod_b/b.ts"),
        "export function parse(s: string) { return s.length; }\n",
    )
    .unwrap();

    // Unrelated module calls `parse()` without importing either AND tests `.get("/...")` false positives
    std::fs::write(
        repo.join("mod_c/c.ts"),
        r#"
export function runApi(app: any, cache: Map<string, any>, headers: any) {
  const v1 = cache.get("/internal/key");
  const v2 = headers.get("/x-token");
  const parsed = parse(v1);
  app.get("/api/orders", () => parsed + v2);
}
"#,
    )
    .unwrap();

    let mut store = GraphStore::open(&dir.path().join("hygiene.db")).unwrap();
    index_repository(&repo, &mut store, false).unwrap();
    let fw = extract_framework_boundaries(&repo, &mut store).unwrap();

    // Oversized file must have been skipped per .codegraph/config.yaml
    assert!(
        store.locate("hugeSkipped", None, 5).unwrap().is_empty(),
        "expected >512B file to be skipped via index.max_file_bytes"
    );

    // Only `app.get("/api/orders", ...)` should be a route; `cache.get` and `headers.get` must NOT!
    assert_eq!(
        fw.routes_found, 1,
        "expected exactly 1 real route (GET /api/orders), got {}",
        fw.routes_found
    );
    let routes = store.list_nodes_by_kind(&NodeKind::Route).unwrap();
    assert_eq!(routes.len(), 1);
    assert_eq!(routes[0].name, "GET /api/orders");

    // Unimported ambiguous `parse()` in mod_c/c.ts must NOT blindly attach to mod_a/a.ts or mod_b/b.ts
    let run_api = store.locate("runApi", None, 1).unwrap()[0].node.clone();
    let out_calls: Vec<_> = store
        .neighbors_out(&run_api.id)
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == EdgeKind::Calls && e.dst_id.contains("parse"))
        .collect();
    assert!(
        out_calls.is_empty(),
        "expected no spurious CALLS edge to ambiguous unimported parse(), got {:?}",
        out_calls
    );
}

#[test]
fn phase_e1a_forward_o_dirty_incremental_indexing_and_enrichment_speed() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("scale250");
    std::fs::create_dir_all(repo.join("src")).unwrap();

    for i in 0..250 {
        std::fs::write(
            repo.join(format!("src/mod_{i:03}.ts")),
            format!(
                "export function compute_{i}(x: number) {{ return x + {i}; }}\n"
            ),
        )
        .unwrap();
    }

    let mut store = GraphStore::open(&dir.path().join("scale250.db")).unwrap();
    let init = index_repository(&repo, &mut store, false).unwrap();
    assert_eq!(init.files_indexed, 250);
    run_adaptive_enrichment(&repo, &mut store, None).unwrap();

    // All files should now have enriched_hash == content_hash
    let enriched_map = store.list_file_enriched_hashes().unwrap();
    for f in store.list_files().unwrap() {
        assert_eq!(
            enriched_map.get(&f.path).map(|s| s.as_str()),
            Some(f.content_hash.as_str())
        );
    }

    // Mutate exactly 1 file and add a route + inline ticket
    std::fs::write(
        repo.join("src/mod_042.ts"),
        "// TODO(ENG-777): add metrics\nexport function compute_42(app: any) {\n  app.post(\"/api/v2/metrics\", () => 42);\n}\n",
    )
    .unwrap();

    let t0 = Instant::now();
    let sync = sync_dirty_files(&repo, &mut store).unwrap();
    let sync_ms = t0.elapsed().as_millis();
    assert_eq!(sync.files_indexed, 1);
    assert_eq!(sync.files_skipped_cached, 249);
    assert_eq!(sync.files_deleted, 0);

    let t_enr = Instant::now();
    let fw = extract_framework_boundaries(&repo, &mut store).unwrap();
    let enr_ms = t_enr.elapsed().as_millis();
    eprintln!("[FORWARD Phase E1a 250-file O(dirty)] sync={sync_ms}ms fw_enr={enr_ms}ms");

    assert_eq!(fw.routes_found, 1);
    assert!(
        sync_ms < 250,
        "expected fast O(dirty) sync on 250-file repo, got {sync_ms}ms"
    );
}

#[test]
fn regression_post_edit_trace_ux_figma_short_annotate_and_ticket_attribution() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("reg_repo");
    let cg_home = dir.path().join("cg_home");
    std::fs::create_dir_all(repo.join("web")).unwrap();
    std::fs::create_dir_all(repo.join("api")).unwrap();

    // Component with UI button -> fetch route -> backend route -> SQL table,
    // plus cross-file Figma Code Connect and tricky @ticket comments.
    std::fs::write(
        repo.join("web/CheckoutPage.tsx"),
        r#"export function submitOrder() {
  return fetch("/api/orders", { method: "POST" });
}

export function CheckoutPage() {
  return <button data-testid="pay-now-btn" onClick={submitOrder}>Pay Now</button>;
}
"#,
    )
    .unwrap();
    std::fs::write(
        repo.join("web/CheckoutPage.figma.tsx"),
        r#"import figma from "@figma/code-connect";
import { CheckoutPage } from "./CheckoutPage";
figma.connect(CheckoutPage, "https://www.figma.com/design/abc123XYZ/Shop?node-id=10-20");
"#,
    )
    .unwrap();
    std::fs::write(
        repo.join("api/orders.ts"),
        r#"export function handleOrder(app: any, db: any) {
  app.post("/api/orders", () => {
    // @ticket ENG-401
    return db.query("INSERT INTO orders VALUES (1)");
  });
}
export function tinyHelper() { return 1; }

// @ticket ENG-402
// Leading multi-line doc comment
export function refundOrder() {
  return true;
}
"#,
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_codegraph");
    let run_cli = |args: &[&str]| -> serde_json::Value {
        let out = std::process::Command::new(bin)
            .env("CODEGRAPH_HOME", &cg_home)
            .arg("--repo")
            .arg(&repo)
            .args(args)
            .output()
            .expect("failed running codegraph CLI");
        assert!(
            out.status.success(),
            "codegraph {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).expect("invalid CLI JSON")
    };

    // 1. Initial full index
    run_cli(&["index", "--no-git", "--compact"]);

    // 2. Edit CheckoutPage.tsx WITHOUT running `codegraph index` again
    std::fs::write(
        repo.join("web/CheckoutPage.tsx"),
        r#"export function submitOrder() {
  // touched comment
  return fetch("/api/orders", { method: "POST" });
}

export function CheckoutPage() {
  return <button data-testid="pay-now-btn" onClick={submitOrder}>Pay Now</button>;
}
"#,
    )
    .unwrap();

    // Bug 7: CLI `trace-ux` must retain UI element, HTTP route, and DB table after edit
    let ux = run_cli(&["trace-ux", "Pay Now", "--compact"]);
    let steps = ux["steps"].as_array().expect("trace-ux steps array");
    assert!(
        steps.iter().any(|s| s["to_kind"] == "route"),
        "route link lost after edit: {ux}"
    );
    assert!(
        steps.iter().any(|s| s["to_kind"] == "table"),
        "table link lost after edit: {ux}"
    );

    // Bug 8: Cross-file Figma Code Connect link on edited CheckoutPage must survive
    let store = GraphStore::open(&repo.join(".codegraph/graph.db")).unwrap();
    let design_edges: Vec<_> = store
        .list_edges()
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == codegraph_store::EdgeKind::DesignedIn)
        .collect();
    assert!(
        design_edges
            .iter()
            .any(|e| e.src_id.contains("CheckoutPage") && e.dst_id.contains("figma")),
        "Figma Code Connect link dropped after editing CheckoutPage.tsx: {design_edges:?}"
    );

    // Bug 11: @ticket inside handleOrder must NOT attach to tinyHelper; leading comment attaches to refundOrder
    let tracked_edges: Vec<_> = store
        .list_edges()
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == codegraph_store::EdgeKind::TrackedBy)
        .collect();
    assert!(
        tracked_edges
            .iter()
            .any(|e| e.src_id.contains("handleOrder") && e.dst_id == "ticket::ENG-401"),
        "ENG-401 should attach to handleOrder, got {tracked_edges:?}"
    );
    assert!(
        !tracked_edges
            .iter()
            .any(|e| e.src_id.contains("tinyHelper") && e.dst_id == "ticket::ENG-401"),
        "ENG-401 wrongly attached to tinyHelper: {tracked_edges:?}"
    );
    assert!(
        tracked_edges
            .iter()
            .any(|e| e.src_id.contains("refundOrder") && e.dst_id == "ticket::ENG-402"),
        "ENG-402 leading doc comment should attach to refundOrder, got {tracked_edges:?}"
    );
    drop(store);

    // Bug 9: CLI `annotate` with short symbol name must appear in `context`
    let ann = run_cli(&[
        "annotate",
        "refundOrder",
        "--body",
        "Always verify idempotency key before issuing refund",
        "--kind",
        "adr",
        "--compact",
    ]);
    assert!(
        ann["target_id"].as_str().unwrap_or("").contains("refundOrder"),
        "annotate should resolve short name to canonical node id: {ann}"
    );
    let ctx = run_cli(&["context", "refundOrder", "--compact"]);
    let ctx_anns = ctx["annotations"].as_array().expect("context annotations");
    assert!(
        ctx_anns
            .iter()
            .any(|a| a["body"].as_str().unwrap_or("").contains("idempotency key")),
        "short-name annotation missing from context_pack: {ctx}"
    );
}

//! Permanent P0-P2 edge-case regression suite covering large-repo incremental consistency,
//! Unicode/CJK knowledge IDs & search, MCP monorepo subfolder routing, Git worktrees,
//! multi-line routes/SQL, Next.js App Router, nested template backticks, Git non-ASCII paths,
//! Objective-C `.m` / C++ `.h` disambiguation, and harness setup hardening.
use codegraph_cli::harness_config::LaunchCommand;
use codegraph_cli::mcp::McpSession;
use codegraph_cli::pipeline::run_adaptive_enrichment;
use codegraph_cli::pr_walkthrough::generate_pr_walkthrough;
use codegraph_cli::setup::{detect_installed_harnesses, HarnessTarget};
use codegraph_cli::workspace::{RepoRoot, StorageMode};
use codegraph_graph::upsert_agent_concept;
use codegraph_parser::{index_repository, sync_dirty_files};
use codegraph_store::{EdgeKind, GraphStore, NodeKind};
use serde_json::json;
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

fn write(root: &Path, rel: &str, content: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn run_git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn p0_large_repo_incremental_sync_zero_dangling_edges_and_links_clean_callers() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for i in 0..205 {
        write(
            root,
            &format!("src/pad_{i}.ts"),
            &format!("export function pad_{i}() {{ return {i}; }}\n"),
        );
    }
    write(
        root,
        "src/tax.ts",
        "export function computeUniqueTax(cents: number) { return cents; }\n",
    );
    write(
        root,
        "src/checkout.ts",
        "import { computeUniqueTax, futureDiscount } from './tax';\n\
         export function checkoutTotal() { return computeUniqueTax(100) + futureDiscount(100); }\n",
    );

    let mut live = GraphStore::open_in_memory().unwrap();
    index_repository(root, &mut live, false).unwrap();

    // Edit only tax.ts on a >200-file repo: drop computeUniqueTax and introduce futureDiscount
    write(
        root,
        "src/tax.ts",
        "export function futureDiscount(cents: number) { return 10; }\n",
    );
    sync_dirty_files(root, &mut live).unwrap();

    let node_ids: HashSet<String> = live.list_nodes().unwrap().into_iter().map(|n| n.id).collect();
    let edges = live.list_edges().unwrap();
    assert!(
        edges
            .iter()
            .all(|e| node_ids.contains(&e.src_id) && node_ids.contains(&e.dst_id)),
        "incremental sync on >200-file repo must leave zero dangling edges"
    );
    assert!(
        edges.iter().any(|e| {
            e.kind == EdgeKind::Calls
                && e.src_id.contains("checkoutTotal")
                && e.dst_id.contains("futureDiscount")
        }),
        "clean caller must link to newly added callee in dirty file on >200-file repo"
    );
}

#[test]
fn p0_cjk_and_emoji_upsert_concept_produce_distinct_ids() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write(root, "src/pay.ts", "export function pay() { return 1; }\n");
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(root, &mut store, false).unwrap();

    let c1 = upsert_agent_concept(
        root,
        &mut store,
        None,
        Some("concept"),
        "決済冪等性",
        "二重課金を防止する",
        None,
        "src/pay.ts",
        1,
        "NO_GIT",
        None,
    )
    .unwrap();
    let c2 = upsert_agent_concept(
        root,
        &mut store,
        None,
        Some("concept"),
        "在庫引き当て",
        "注文時に在庫を確保する",
        None,
        "src/pay.ts",
        1,
        "NO_GIT",
        None,
    )
    .unwrap();
    let c3 = upsert_agent_concept(
        root,
        &mut store,
        None,
        Some("concept"),
        "🚀",
        "Launch milestone",
        None,
        "src/pay.ts",
        1,
        "NO_GIT",
        None,
    )
    .unwrap();
    let c4 = upsert_agent_concept(
        root,
        &mut store,
        None,
        Some("concept"),
        "🔒",
        "Security invariant",
        None,
        "src/pay.ts",
        1,
        "NO_GIT",
        None,
    )
    .unwrap();

    let ids: HashSet<&str> = [c1.id.as_str(), c2.id.as_str(), c3.id.as_str(), c4.id.as_str()]
        .into_iter()
        .collect();
    assert_eq!(ids.len(), 4, "all four non-ASCII / emoji concepts must have distinct IDs: {ids:?}");
    assert_eq!(store.list_nodes_by_kind(&NodeKind::Concept).unwrap().len(), 4);
}

#[test]
fn p0_mcp_monorepo_subfolder_roots_normalize_to_enclosing_repo_root() {
    let dir = tempdir().unwrap();
    let cg_home = dir.path().join("cg_home");
    let mono = dir.path().join("monorepo");
    fs::create_dir_all(&mono).unwrap();
    run_git(&mono, &["init"]);
    run_git(&mono, &["config", "user.email", "143581456+y-wenbin@users.noreply.github.com"]);
    run_git(&mono, &["config", "user.name", "y-wenbin"]);
    write(
        &mono,
        "packages/shared/math.ts",
        "export function sharedAdd(a: number, b: number) { return a + b; }\n",
    );
    write(
        &mono,
        "apps/web/page.ts",
        "import { sharedAdd } from '../../packages/shared/math';\n\
         export function renderApp() { return sharedAdd(1, 2); }\n",
    );
    run_git(&mono, &["add", "."]);
    run_git(&mono, &["commit", "-m", "init monorepo"]);

    let sub_app = mono.join("apps/web");
    let mut session = McpSession::new(sub_app.clone(), false, StorageMode::Local, cg_home, None);
    let sub_uri = format!("file://{}", sub_app.canonicalize().unwrap().display());
    session.handle_request(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "roots/set",
        "params": { "roots": [{ "uri": sub_uri }] }
    }));

    let resp = session
        .handle_request(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "locate", "arguments": { "query": "sharedAdd" } }
        }))
        .unwrap();
    let hits = resp["result"]["structuredContent"]["data"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        hits.iter().any(|h| h["node"]["file_path"] == "packages/shared/math.ts"),
        "monorepo subfolder session must index sibling package packages/shared/math.ts: {hits:?}"
    );
    assert!(
        !sub_app.join(".codegraph").exists(),
        "must not create nested apps/web/.codegraph inside monorepo"
    );
    let st = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(&mono)
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&st.stdout).trim().is_empty(),
        "monorepo git status must remain clean: {}",
        String::from_utf8_lossy(&st.stdout)
    );
}

#[test]
fn p1_git_worktree_info_exclude_and_ambiguous_repo_name_error() {
    let dir = tempdir().unwrap();
    let cg_home = dir.path().join("cg_home");
    let main_repo = dir.path().join("main_repo");
    let wt_repo = dir.path().join("wt_feature");
    fs::create_dir_all(&main_repo).unwrap();
    run_git(&main_repo, &["init"]);
    run_git(&main_repo, &["config", "user.email", "143581456+y-wenbin@users.noreply.github.com"]);
    run_git(&main_repo, &["config", "user.name", "y-wenbin"]);
    write(&main_repo, "src/lib.rs", "pub fn worktree_fn() -> i32 { 42 }\n");
    run_git(&main_repo, &["add", "."]);
    run_git(&main_repo, &["commit", "-m", "init"]);
    run_git(
        &main_repo,
        &["worktree", "add", wt_repo.to_str().unwrap(), "-b", "feat-wt"],
    );

    let mut wt_session =
        McpSession::new(wt_repo.clone(), false, StorageMode::Local, cg_home.clone(), None);
    let _ = wt_session
        .handle_request(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "locate", "arguments": { "query": "worktree_fn" } }
        }))
        .unwrap();
    let st = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(&wt_repo)
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&st.stdout).trim().is_empty(),
        "git worktree status must stay clean: {}",
        String::from_utf8_lossy(&st.stdout)
    );

    // Register two distinct `api` repos and confirm ambiguous `repo: "api"` errors explicitly
    let r1 = dir.path().join("work/api");
    let r2 = dir.path().join("personal/api");
    let other = dir.path().join("other_proj");
    write(&r1, "a.ts", "export function f1() {}\n");
    write(&r2, "b.ts", "export function f2() {}\n");
    write(&other, "c.ts", "export function f3() {}\n");

    let mut s = McpSession::new(r1.clone(), false, StorageMode::Local, cg_home.clone(), None);
    let _ = s.handle_request(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"capabilities","arguments":{}}}));
    let _ = s.handle_request(&json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"capabilities","arguments":{"repo": r2.to_str().unwrap()}}}));

    let err = RepoRoot::from_reference("api", &other, &cg_home).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("ambiguous repository name `api`"),
        "expected explicit ambiguity error, got: {msg}"
    );
}

#[test]
fn p1_multiline_routes_multiline_sql_nextjs_app_router_and_nested_backticks() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "src/server.ts",
        r#"
export function registerRoutes(app: any, db: any) {
  app.post(
    "/api/v1/multiline-orders",
    createOrderHandler
  );
  db.query(`
    SELECT id, total
    FROM multiline_orders
    WHERE id = 1
  `);
  db.query(`
    UPDATE
      multiline_audit
    SET synced = 1
  `);
}
export function createOrderHandler() {}
"#,
    );
    write(
        root,
        "app/api/orders/[id]/route.ts",
        "export async function GET(req: Request) { return new Response('ok'); }\n\
         export async function DELETE(req: Request) { return new Response('deleted'); }\n",
    );
    write(
        root,
        "web/client.ts",
        "export const loadOrder = (m: Map<string,string>) => fetch(`/api/orders/${m.get(`id`)}`);\n\
         export const loadDetails = (m: Map<string,string>) => fetch(`/api/orders/${m.get(`id`)}/details`);\n",
    );

    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(root, &mut store, false).unwrap();
    run_adaptive_enrichment(root, &mut store, None).unwrap();

    let routes: BTreeSet<String> = store
        .list_nodes_by_kind(&NodeKind::Route)
        .unwrap()
        .into_iter()
        .map(|n| n.name)
        .collect();
    let tables: BTreeSet<String> = store
        .list_nodes_by_kind(&NodeKind::Table)
        .unwrap()
        .into_iter()
        .map(|n| n.name)
        .collect();
    let edges = store.list_edges().unwrap();

    assert!(routes.contains("POST /api/v1/multiline-orders"), "routes={routes:?}");
    assert!(routes.contains("GET /api/orders/:id"), "Next.js App Router GET missing: {routes:?}");
    assert!(routes.contains("DELETE /api/orders/:id"), "Next.js App Router DELETE missing: {routes:?}");
    assert!(
        routes.iter().any(|r| r.ends_with("/details")),
        "nested backtick template URL truncated: {routes:?}"
    );
    assert!(
        edges.iter().any(|e| {
            e.kind == EdgeKind::CallsRoute
                && e.src_id.contains("loadOrder")
                && e.dst_id == "route::GET /api/orders/:id"
        }),
        "fetch(`/api/orders/${{m.get(`id`)}}`) must link to Next.js App Router GET /api/orders/:id"
    );
    assert!(tables.contains("multiline_orders"), "tables={tables:?}");
    assert!(tables.contains("multiline_audit"), "tables={tables:?}");
}

#[test]
fn p1_pr_walkthrough_preserves_non_ascii_paths_and_rejects_flag_refs() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init"]);
    run_git(root, &["config", "user.email", "143581456+y-wenbin@users.noreply.github.com"]);
    run_git(root, &["config", "user.name", "y-wenbin"]);
    write(root, "src/決済.ts", "export function payV1() { return 1; }\n");
    run_git(root, &["add", "."]);
    run_git(root, &["commit", "-m", "c1"]);
    write(
        root,
        "src/決済.ts",
        "export function payV1() { return 2; }\nexport function payV2() { return payV1(); }\n",
    );
    run_git(root, &["add", "."]);
    run_git(root, &["commit", "-m", "c2"]);

    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(root, &mut store, false).unwrap();

    let walk = generate_pr_walkthrough(root, &store, "HEAD~1").unwrap();
    assert!(
        walk.changed_files.iter().any(|p| p == "src/決済.ts"),
        "non-ASCII filename must not be octal-escaped: {:?}",
        walk.changed_files
    );
    assert!(generate_pr_walkthrough(root, &store, "--version").is_err());
    assert!(generate_pr_walkthrough(root, &store, "-p").is_err());
}

#[test]
fn p2_locate_wildcards_objc_cpp_disambiguation_and_harness_hardening() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "src/Button.tsx",
        "export function PayScreen() { return <button onClick={submitPay}>注文を確定する</button>; }\n\
         export function submitPay() {}\n",
    );
    write(
        root,
        "ios/Bridge.m",
        "#import <Foundation/Foundation.h>\n\
         @interface NativeBridge : NSObject\n\
         - (void)sendEvent:(NSString *)name;\n\
         @end\n",
    );
    write(
        root,
        "stats/computeStats.m",
        "function [meanVal, stdVal] = computeStats(vec)\n    meanVal = mean(vec);\n    stdVal = std(vec);\nend\n",
    );
    write(
        root,
        "include/Engine.h",
        "namespace core {\nclass AudioEngine {\npublic:\n  void processFrame();\n};\n}\n",
    );

    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(root, &mut store, false).unwrap();
    run_adaptive_enrichment(root, &mut store, None).unwrap();

    // SQL LIKE wildcard injection blocked; CJK UI label still searchable
    assert!(store.locate("%", None, 10).unwrap().is_empty());
    assert!(store.locate("_", None, 10).unwrap().is_empty());
    assert!(!store.locate("注文を確定する", None, 10).unwrap().is_empty());

    // Objective-C `.m` skipped; genuine MATLAB `.m` indexed; C++ `.h` class extracted
    let files = store.list_files().unwrap();
    assert!(
        !files.iter().any(|f| f.path == "ios/Bridge.m"),
        "Objective-C .m file must not be misclassified as MATLAB"
    );
    assert!(files
        .iter()
        .any(|f| f.path == "stats/computeStats.m" && f.lang == "matlab"));
    assert!(files
        .iter()
        .any(|f| f.path == "include/Engine.h" && f.lang == "cpp"));
    let nodes = store.list_nodes().unwrap();
    assert!(
        nodes
            .iter()
            .any(|n| n.name == "AudioEngine" && n.kind == NodeKind::Class),
        "C++ class inside .h header must be extracted"
    );

    // Harness shell quoting & project `.vscode/` detection
    #[cfg(unix)]
    {
        let lc = LaunchCommand::from("/Users/Jane Doe/My $Tools/codegraph");
        let line = lc.shell_line();
        assert_eq!(line, "'/Users/Jane Doe/My $Tools/codegraph'");
    }
    let empty_home = dir.path().join("empty_home");
    let proj = dir.path().join("vscode_proj");
    fs::create_dir_all(&empty_home).unwrap();
    fs::create_dir_all(proj.join(".vscode")).unwrap();
    assert!(detect_installed_harnesses(&empty_home, &proj).contains(&HarnessTarget::VsCode));
}

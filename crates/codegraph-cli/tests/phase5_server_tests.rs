use codegraph_cli::mcp::handle_jsonrpc_request;
use codegraph_cli::pipeline::run_adaptive_enrichment;
use codegraph_cli::server::{spawn_ephemeral_server, ServerConfig};
use codegraph_graph::{
    build_hierarchical_clusters, extract_framework_boundaries, generate_deterministic_summaries,
    load_config, sync_tickets_from_file,
};
use codegraph_parser::index_repository;
use codegraph_store::GraphStore;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn http_request(addr: SocketAddr, method: &str, path: &str, body: Option<&str>) -> (u16, Value) {
    let mut stream = TcpStream::connect(addr).expect("connect failed");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let payload = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    stream.write_all(req.as_bytes()).unwrap();
    stream.flush().unwrap();

    let mut reader = BufReader::new(&mut stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line).unwrap();
    let status = status_line
        .split_whitespace()
        .nth(1)
        .expect("missing HTTP status line")
        .parse::<u16>()
        .unwrap();

    let mut content_len: Option<usize> = None;
    loop {
        let mut hline = String::new();
        if reader.read_line(&mut hline).unwrap() == 0 {
            break;
        }
        let trimmed = hline.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().ok();
            }
        }
    }

    let body_bytes = if let Some(len) = content_len {
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf).unwrap();
        buf
    } else {
        let mut buf = Vec::new();
        reader.read_to_end(&mut buf).unwrap();
        buf
    };
    let body_str = String::from_utf8_lossy(&body_bytes);
    let val: Value = serde_json::from_str(&body_str).unwrap_or_else(|_| json!({ "raw": body_str }));
    (status, val)
}

#[test]
fn phase5a_backtest_codegraph_http_api_parity_and_security() {
    let crates_dir = workspace_root().join("crates");
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("crates_http.db");

    {
        let mut store = GraphStore::open(&db_path).unwrap();
        index_repository(&crates_dir, &mut store, false).unwrap();
        extract_framework_boundaries(&crates_dir, &mut store).unwrap();
        build_hierarchical_clusters(&mut store).unwrap();
        generate_deterministic_summaries(&mut store).unwrap();
    }

    let handle = spawn_ephemeral_server(ServerConfig {
        repo_root: crates_dir.clone(),
        db_path: db_path.clone(),
        ui_dist_dir: None,
        watch_interval_ms: 2000,
    })
    .unwrap();

    let t0 = Instant::now();
    let (st_stats, stats) = http_request(handle.addr, "GET", "/api/stats", None);
    let latency_ms = t0.elapsed().as_millis();
    assert_eq!(st_stats, 200);
    assert!(stats["stats"]["nodes"].as_u64().unwrap() >= 250);
    assert!(latency_ms < 100, "/api/stats took {latency_ms}ms");

    let (st_arch, arch) = http_request(handle.addr, "GET", "/api/arch?level=modules", None);
    assert_eq!(st_arch, 200);
    let first_mod = arch["domains"][0]["id"].as_str().unwrap();

    let (st_mod, mod_detail) = http_request(
        handle.addr,
        "GET",
        &format!("/api/module?id={first_mod}"),
        None,
    );
    assert_eq!(st_mod, 200);
    assert!(!mod_detail["nodes"].as_array().unwrap().is_empty());

    let (st_ego, ego) = http_request(
        handle.addr,
        "GET",
        "/api/ego?id=index_repository&depth=1",
        None,
    );
    assert_eq!(st_ego, 200);
    assert_eq!(ego["center"]["name"], "index_repository");
    assert!(ego["nodes"].as_array().unwrap().len() >= 5);

    let (st_loc, loc) = http_request(handle.addr, "GET", "/api/locate?q=GraphStore&limit=5", None);
    assert_eq!(st_loc, 200);
    assert!(!loc.as_array().unwrap().is_empty());

    let (st_imp, imp) = http_request(
        handle.addr,
        "GET",
        "/api/impact?target=index_repository&depth=2",
        None,
    );
    assert_eq!(st_imp, 200);
    assert!(!imp["affected_symbols"].as_array().unwrap().is_empty());

    let (st_health, health) = http_request(handle.addr, "GET", "/api/health", None);
    assert_eq!(st_health, 200);
    assert!(health["utility_hubs"].is_array());

    // Whole-repository chart: compact, index-based edges that always resolve
    let (st_graph, graph) = http_request(handle.addr, "GET", "/api/graph", None);
    assert_eq!(st_graph, 200);
    let chart_nodes = graph["nodes"].as_array().unwrap();
    let chart_edges = graph["edges"].as_array().unwrap();
    assert_eq!(
        chart_nodes.len() as u64,
        stats["stats"]["nodes"].as_u64().unwrap()
    );
    assert!(!chart_edges.is_empty());
    assert!(chart_edges.iter().all(|e| {
        (e[0].as_u64().unwrap() as usize) < chart_nodes.len()
            && (e[1].as_u64().unwrap() as usize) < chart_nodes.len()
    }));

    // Snapshots start empty, and diffing an unknown one is a 404 rather than "everything is new"
    let (st_snaps, snaps) = http_request(handle.addr, "GET", "/api/snapshots", None);
    assert_eq!(st_snaps, 200);
    assert!(snaps["snapshots"].as_array().unwrap().is_empty());
    let (st_diff, _) = http_request(handle.addr, "GET", "/api/diff?base=missing", None);
    assert_eq!(st_diff, 404);

    // Source viewer endpoint
    let (st_file, file_json) = http_request(
        handle.addr,
        "GET",
        "/api/file?path=codegraph-store/src/models.rs&start=1&end=20",
        None,
    );
    assert_eq!(st_file, 200);
    assert_eq!(file_json["lines"].as_array().unwrap().len(), 20);

    // Path traversal attack MUST be rejected with 400
    let (st_bad, _) = http_request(handle.addr, "GET", "/api/file?path=../../etc/passwd", None);
    assert_eq!(st_bad, 400);

    handle.shutdown();
}

#[test]
fn phase6_e2e_serves_built_explorer_ui_bundle() {
    let ui_dist = workspace_root().join("packages/explorer-ui/dist");
    assert!(
        ui_dist.join("index.html").is_file(),
        "packages/explorer-ui/dist/index.html must exist (run pnpm build)"
    );
    let py_dir = workspace_root().join("fixtures/polyglot/python");
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("ui_test.db");
    {
        let mut store = GraphStore::open(&db_path).unwrap();
        index_repository(&py_dir, &mut store, false).unwrap();
        build_hierarchical_clusters(&mut store).unwrap();
    }

    let handle = spawn_ephemeral_server(ServerConfig {
        repo_root: py_dir,
        db_path,
        ui_dist_dir: Some(ui_dist),
        watch_interval_ms: 2000,
    })
    .unwrap();

    let mut stream = TcpStream::connect(handle.addr).unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    assert!(raw.starts_with("HTTP/1.1 200 OK"));
    assert!(raw.contains("CodeGraph Explorer"));

    // Verify Vite split bundles: small entry chunk (<500 kB) + standalone ELK Web Worker asset
    let assets_dir = workspace_root().join("packages/explorer-ui/dist/assets");
    let mut elk_worker_file: Option<String> = None;
    let mut index_js_size: Option<u64> = None;
    for entry in std::fs::read_dir(&assets_dir).unwrap() {
        let e = entry.unwrap();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("elk-worker") && name.ends_with(".js") {
            elk_worker_file = Some(name);
        } else if name.starts_with("index-") && name.ends_with(".js") {
            index_js_size = Some(e.metadata().unwrap().len());
        }
    }
    let worker_name = elk_worker_file.expect("dist/assets/elk-worker*.js must exist after pnpm build");
    let entry_bytes = index_js_size.expect("dist/assets/index-*.js must exist after pnpm build");
    assert!(
        entry_bytes < 500_000,
        "main entry chunk should be <500 kB after Web Worker split, got {entry_bytes} bytes"
    );

    // Verify ELK classic Web Worker is served with strict JS MIME type + immutable cache header
    let mut w_stream = TcpStream::connect(handle.addr).unwrap();
    w_stream
        .write_all(
            format!("GET /assets/{worker_name} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .unwrap();
    let mut w_head = vec![0u8; 512];
    let n = w_stream.read(&mut w_head).unwrap();
    let w_head_str = String::from_utf8_lossy(&w_head[..n]);
    assert!(w_head_str.starts_with("HTTP/1.1 200 OK"), "worker response: {w_head_str}");
    assert!(
        w_head_str.contains("Content-Type: application/javascript; charset=utf-8"),
        "worker MIME header missing: {w_head_str}"
    );
    assert!(
        w_head_str.contains("Cache-Control: public, max-age=31536000, immutable"),
        "worker cache header missing: {w_head_str}"
    );

    // Missing /assets/* must return 404 JSON, never HTML index fallback
    let (st_missing, _) = http_request(handle.addr, "GET", "/assets/nonexistent-worker.js", None);
    assert_eq!(st_missing, 404);

    handle.shutdown();
}

#[test]
fn phase_p5_forward_adaptive_product_api_and_live_link_roundtrip() {
    let src_demo = workspace_root().join("fixtures/product-demo");
    let dir = tempdir().unwrap();
    let repo = dir.path().join("product_demo_copy");
    copy_dir_recursive(&src_demo, &repo);

    let db_path = repo.join(".codegraph/graph.db");
    {
        let mut store = GraphStore::open(&db_path).unwrap();
        index_repository(&repo, &mut store, false).unwrap();
        let cfg = load_config(&repo).unwrap();
        sync_tickets_from_file(
            &mut store,
            &repo.join(".codegraph/lark_tickets.json"),
            "lark_bitable",
            cfg.tickets.field_mappings.get("lark_bitable"),
        )
        .unwrap();
        run_adaptive_enrichment(&repo, &mut store, None).unwrap();
    }

    let handle = spawn_ephemeral_server(ServerConfig {
        repo_root: repo.clone(),
        db_path: db_path.clone(),
        ui_dist_dir: None,
        watch_interval_ms: 2000,
    })
    .unwrap();

    // 1. /api/capabilities detects all active layers & multi-provider prototypes/tickets
    let (st_cap, cap) = http_request(handle.addr, "GET", "/api/capabilities", None);
    assert_eq!(st_cap, 200);
    assert_eq!(cap["has_ui_layer"], true);
    assert_eq!(cap["has_product_manifest"], true);

    // 2. /api/product (Zoom 0) + /api/trace-ux + /api/ticket + /api/design-drift + /api/feature-coverage
    let (st_prod, prod) = http_request(handle.addr, "GET", "/api/product", None);
    assert_eq!(st_prod, 200);
    assert_eq!(prod["status"], "ok");
    assert_eq!(prod["features"][0]["name"], "Express Checkout");

    let (st_ux, ux) = http_request(handle.addr, "GET", "/api/trace-ux?q=Pay+Now&depth=8", None);
    assert_eq!(st_ux, 200);
    assert_eq!(ux["entry_name"], "Pay Now");
    assert!(ux["steps"].as_array().unwrap().len() >= 5);

    let (st_tk, tk) = http_request(handle.addr, "GET", "/api/ticket?q=LARK-88", None);
    assert_eq!(st_tk, 200);
    assert_eq!(tk["ticket"]["name"], "LARK-88");

    let (st_cov, cov) = http_request(handle.addr, "GET", "/api/feature-coverage", None);
    assert_eq!(st_cov, 200);
    assert_eq!(cov["status"], "ok");

    // 3. POST /api/product/link writes a new Framer/Linear link into .codegraph/product.yaml & SQLite!
    let link_payload = json!({
        "feature_id": "inventory-guard",
        "feature_name": "Inventory Guard",
        "symbol": "saveOrderRecord",
        "ticket_id": "LIN-404",
        "design_url": "https://inventory.framer.website/stock"
    })
    .to_string();
    let (st_link, _) = http_request(handle.addr, "POST", "/api/product/link", Some(&link_payload));
    assert_eq!(st_link, 201);

    // Verify ego endpoint now returns the newly linked feature & Framer prototype!
    let (st_ego, ego) = http_request(handle.addr, "GET", "/api/ego?id=saveOrderRecord", None);
    assert_eq!(st_ego, 200);
    assert!(ego["product_context"]["features"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["name"] == "Inventory Guard"));

    handle.shutdown();
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let e = entry.unwrap();
        let ty = e.file_type().unwrap();
        let target = dst.join(e.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), &target).unwrap();
        }
    }
}

#[test]
fn phase5a_forward_live_edit_sse_and_annotation_roundtrip() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(
        repo.join("src/service.ts"),
        "export function processPayment(amount: number) { return amount > 0; }\n",
    )
    .unwrap();

    let db_path = repo.join(".codegraph/graph.db");
    {
        let mut store = GraphStore::open(&db_path).unwrap();
        index_repository(&repo, &mut store, false).unwrap();
        build_hierarchical_clusters(&mut store).unwrap();
        generate_deterministic_summaries(&mut store).unwrap();
    }

    let handle = spawn_ephemeral_server(ServerConfig {
        repo_root: repo.clone(),
        db_path: db_path.clone(),
        ui_dist_dir: None,
        watch_interval_ms: 250,
    })
    .unwrap();

    // Connect an SSE client in a background thread to observe live connected + reindex events
    let addr = handle.addr;
    let sse_thread = std::thread::spawn(move || {
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(b"GET /api/events HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        s.flush().unwrap();
        let mut reader = BufReader::new(s);
        let mut saw_connected = false;
        let mut saw_reindex = false;
        let deadline = Instant::now() + Duration::from_secs(4);
        while Instant::now() < deadline {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if line.contains("event: connected") {
                        saw_connected = true;
                    }
                    if line.contains("event: reindex") {
                        saw_reindex = true;
                        break;
                    }
                }
            }
        }
        (saw_connected, saw_reindex)
    });

    std::thread::sleep(Duration::from_millis(200));

    // 1. Human pins an annotation via HTTP POST /api/annotations
    let target_id = "function::src/service.ts::processPayment";
    let ann_body = json!({
        "target_id": target_id,
        "body": "UI Note: Payment processing requires idempotency token.",
        "kind": "adr",
        "author": "human-ui"
    })
    .to_string();
    let (st_ann, _) = http_request(handle.addr, "POST", "/api/annotations", Some(&ann_body));
    assert_eq!(st_ann, 201);
    assert!(repo.join(".codegraph/annotations.yaml").exists());

    // Verify AI agent MCP `context_pack` IMMEDIATELY receives the UI-created annotation!
    {
        let mut store = GraphStore::open(&db_path).unwrap();
        let mcp_resp = handle_jsonrpc_request(
            &repo,
            &mut store,
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "context_pack",
                    "arguments": { "target": "processPayment", "intent": "edit", "token_budget": 1000 }
                }
            }),
        )
        .unwrap();
        let anns = mcp_resp["result"]["structuredContent"]["data"]["annotations"]
            .as_array()
            .unwrap();
        assert_eq!(anns.len(), 1);
        assert!(anns[0]["body"].as_str().unwrap().contains("idempotency"));
    }

    // 2. Live-edit source file on disk and verify watcher auto-reindexes & pushes SSE event
    std::fs::write(
        repo.join("src/service.ts"),
        "export function processPayment(amount: number) { return amount > 0; }\nexport function liveAddedRefund(id: string) { return id.length > 0; }\n",
    )
    .unwrap();

    let (saw_connected, saw_reindex) = sse_thread.join().unwrap();
    assert!(saw_connected, "SSE client should receive connected event");
    assert!(saw_reindex, "SSE client should receive live reindex event");

    // Poll briefly for background watcher to finish writing new symbol
    let mut found = false;
    for _ in 0..10 {
        let (st, hits) = http_request(handle.addr, "GET", "/api/locate?q=liveAddedRefund", None);
        if st == 200 && !hits.as_array().unwrap().is_empty() {
            found = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    assert!(found, "live-edited symbol should appear via /api/locate after watcher reindex");

    handle.shutdown();
}

#[test]
fn regression_windows_graceful_tcp_shutdown_under_rapid_eof_reads() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join("src/lib.rs"), "pub fn ping() -> u32 { 42 }\n").unwrap();
    let db_path = repo.join(".codegraph/graph.db");
    {
        let mut store = GraphStore::open(&db_path).unwrap();
        index_repository(&repo, &mut store, false).unwrap();
    }

    let handle = spawn_ephemeral_server(ServerConfig {
        repo_root: repo,
        db_path,
        ui_dist_dir: None,
        watch_interval_ms: 2000,
    })
    .unwrap();

    // Exercise raw `read_to_string` (reading until server FIN) across rapid sequential
    // and concurrent requests to guarantee zero WSAECONNRESET (10054) on Windows.
    let addr = handle.addr;
    let workers: Vec<_> = (0..4)
        .map(|_| {
            std::thread::spawn(move || {
                for _ in 0..10 {
                    let mut stream = TcpStream::connect(addr).expect("connect failed");
                    stream
                        .set_read_timeout(Some(Duration::from_secs(5)))
                        .unwrap();
                    stream
                        .write_all(
                            b"GET /api/stats HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .unwrap();
                    stream.flush().unwrap();
                    let mut raw = String::new();
                    stream
                        .read_to_string(&mut raw)
                        .expect("server must close TCP gracefully with FIN, never RST");
                    assert!(raw.starts_with("HTTP/1.1 200 OK"), "unexpected response: {raw}");
                }
            })
        })
        .collect();
    for w in workers {
        w.join().unwrap();
    }

    handle.shutdown();
}

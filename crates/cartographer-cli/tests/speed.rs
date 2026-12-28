//! Limits on time. They have a binary of their own, because the other tests keep every core busy.

use cartographer_cli::pipeline::run_adaptive_enrichment;
use cartographer_cli::server::{spawn_ephemeral_server, ServerConfig};
use cartographer_graph::extract_framework_boundaries;
use cartographer_parser::{discover_source_files, index_repository, sync_dirty_files};
use cartographer_store::GraphStore;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Instant;
use tempfile::tempdir;

fn write_modules(root: &Path, count: usize) {
    fs::create_dir_all(root.join("src")).unwrap();
    for i in 0..count {
        fs::write(root.join(format!("src/mod_{i}.ts")), format!("export function handler_{i}(v: number) {{ return v + {i}; }}\n")).unwrap();
    }
}

#[test]
fn an_edit_in_a_larger_project_is_indexed_quickly_and_ignored_files_are_not() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write_modules(root, 220);
    fs::create_dir_all(root.join("generated")).unwrap();
    for (path, text) in [
        (".cartographerignore", "generated/\n".to_string()),
        ("generated/auto.ts", "export function skippedGen() {}\n".to_string()),
        ("src/vendor.min.js", "function minifiedBlob(){}\n".to_string()),
        ("src/huge.ts", format!("// {}\nexport function hugeFile() {{}}\n", "x".repeat(1_100_000))),
    ] {
        fs::write(root.join(path), text).unwrap();
    }
    assert_eq!(discover_source_files(root).len(), 220);
    let mut store = GraphStore::open(&root.join(".cartographer/graph.db")).unwrap();
    assert_eq!(index_repository(root, &mut store, false).unwrap().files_indexed, 220);

    let edited = "import { handler_4 } from './mod_4';\nexport function handler_5_v2(v: number) { return handler_4(v) + 5; }\n";
    fs::write(root.join("src/mod_5.ts"), edited).unwrap();
    let start = Instant::now();
    let sync = sync_dirty_files(root, &mut store).unwrap();
    let ms = start.elapsed().as_millis();
    assert_eq!(sync.files_indexed, 1);
    assert!(ms < 500, "{ms} ms");
    assert!(!store.locate("handler_5_v2", None, 5).unwrap().is_empty());
    assert!(!store.locate("handler_5", None, 20).unwrap().iter().any(|h| h.node.name == "handler_5"));
}

#[test]
fn one_edit_in_250_files_reads_one_file() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write_modules(root, 250);
    let mut store = GraphStore::open(&root.join("graph.db")).unwrap();
    assert_eq!(index_repository(root, &mut store, false).unwrap().files_indexed, 250);
    run_adaptive_enrichment(root, &mut store, None).unwrap();
    let enriched = store.list_file_enriched_hashes().unwrap();
    assert!(store.list_files().unwrap().iter().all(|f| enriched[&f.path] == f.content_hash));

    let edited = "// TODO(ENG-777): add metrics\nexport function handler_42(app: any) {\n  app.post(\"/api/v2/metrics\", () => 42);\n}\n";
    fs::write(root.join("src/mod_42.ts"), edited).unwrap();
    let start = Instant::now();
    let sync = sync_dirty_files(root, &mut store).unwrap();
    let ms = start.elapsed().as_millis();
    assert_eq!((sync.files_indexed, sync.files_skipped_cached, sync.files_deleted), (1, 249, 0));
    assert!(ms < 250, "{ms} ms");
    assert_eq!(extract_framework_boundaries(root, &mut store).unwrap().routes_found, 1);
}

#[test]
fn the_explorer_answers_within_100_ms() {
    let crates = Path::new(&std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("..").canonicalize().unwrap();
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("crates.db");
    index_repository(&crates, &mut GraphStore::open(&db_path).unwrap(), false).unwrap();
    let server = spawn_ephemeral_server(ServerConfig { repo_root: crates, db_path, ui_dist_dir: None, watch_interval_ms: 2_000 }).unwrap();

    let start = Instant::now();
    let mut stream = TcpStream::connect(server.addr).unwrap();
    stream.write_all(b"GET /api/stats HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let ms = start.elapsed().as_millis();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer:.200}");
    assert!(ms < 100, "{ms} ms");
    server.shutdown();
}

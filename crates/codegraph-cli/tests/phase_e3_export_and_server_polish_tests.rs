use codegraph_cli::pipeline::run_adaptive_enrichment;
use codegraph_graph::{export_offline_html_to_path, render_offline_html};
use codegraph_parser::index_repository;
use codegraph_store::GraphStore;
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
fn phase_e3_forward_offline_html_export_compact_zero_cdn_and_atomic() {
    let demo_repo = workspace_root().join("fixtures/product-demo");
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("export_demo.db")).unwrap();

    index_repository(&demo_repo, &mut store, false).unwrap();
    run_adaptive_enrichment(&demo_repo, &mut store, None).unwrap();

    let out_html = dir.path().join("nested/report.html");
    let rep = export_offline_html_to_path(&store, "product-demo", &out_html).unwrap();

    eprintln!(
        "[FORWARD Phase E3 offline HTML] bytes={} nodes={} edges={} domains={}",
        rep.bytes, rep.nodes_exported, rep.edges_exported, rep.domains_exported
    );

    assert!(out_html.is_file(), "exported HTML artifact must exist");
    assert!(
        !out_html.with_extension("html.tmp").exists(),
        "atomic .tmp file must be cleaned up by rename"
    );
    assert!(
        rep.bytes > 5_000 && rep.bytes < 150_000,
        "expected compact offline HTML between 5 kB and 150 kB, got {} bytes",
        rep.bytes
    );

    let html = std::fs::read_to_string(&out_html).unwrap();
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("</html>"));
    assert!(
        !html.contains("<script src=") && !html.contains("<link "),
        "offline HTML must have zero external CDN scripts or stylesheets"
    );
    assert!(
        !html.contains("elk-worker"),
        "offline HTML must not embed the 1.59 MB ELK worker"
    );
    assert!(html.contains("orders"));
    assert!(html.contains("order.created"));
    assert!(html.contains("Express Checkout"));
}

#[test]
fn phase_e3_backtest_pure_code_repo_offline_html() {
    let rust_repo = workspace_root().join("fixtures/polyglot/rust");
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("rust_export.db")).unwrap();

    index_repository(&rust_repo, &mut store, false).unwrap();
    run_adaptive_enrichment(&rust_repo, &mut store, None).unwrap();

    let html = render_offline_html(&store, "rust-fixture").unwrap();
    assert!(html.len() < 120_000);
    assert!(html.contains("evaluate_rank"));
}

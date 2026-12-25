use std::path::PathBuf;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn phase0_backtest_workspace_and_demo_fixtures_exist() {
    let root = workspace_root();
    for rel in [
        "crates/codegraph-store/src",
        "crates/codegraph-parser/src",
        "crates/codegraph-graph/src",
        "crates/codegraph-cli/src",
        "packages/explorer-ui/src",
        "fixtures/product-demo",
    ] {
        let dir = root.join(rel);
        assert!(dir.is_dir(), "missing workspace directory {rel}");
        let file_count = count_files(&dir);
        assert!(
            file_count >= 2,
            "directory {rel} should have >=2 files, got {file_count}"
        );
    }

    assert!(
        root.join("fixtures/product-demo/.codegraph/product.yaml").is_file(),
        "missing product demo manifest"
    );
    let lark_raw = std::fs::read_to_string(
        root.join("fixtures/product-demo/.codegraph/lark_tickets.json"),
    )
    .expect("missing fixtures/product-demo/.codegraph/lark_tickets.json");
    let parsed: serde_json::Value =
        serde_json::from_str(&lark_raw).expect("invalid lark_tickets.json");
    assert!(
        parsed["data"]["items"].as_array().map(|a| !a.is_empty()).unwrap_or(false),
        "lark_tickets.json should contain sample ticket items"
    );
}

#[test]
fn phase0_forward_test_ten_language_fixtures_exist() {
    let root = workspace_root().join("fixtures/polyglot");
    let expected = [
        "ts", "js", "java", "python", "go", "rust", "r", "cpp", "c", "csharp",
    ];
    for lang in expected {
        let dir = root.join(lang);
        assert!(dir.is_dir(), "missing fixture dir for {lang}");
        let file_count = count_files(&dir);
        assert!(
            file_count >= 2,
            "fixture for {lang} should have >=2 files, got {file_count}"
        );
    }
}

fn count_files(dir: &std::path::Path) -> usize {
    let mut count = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            count += count_files(&p);
        } else {
            count += 1;
        }
    }
    count
}

//! The graph of each fixture as a text that a person can review.
//!
//! After an intended change: `UPDATE_GOLDEN=1 cargo test -p cartographer-cli --test verify golden`, then read the diff.

use crate::support::*;
use cartographer_store::GraphStore;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Containment is left out, because it follows from the ids of the nodes.
const SECTIONS: [(&str, &str); 3] = [
    ("nodes", "SELECT format('%s %s (%s:%d)', kind, name, file_path, start_line) FROM nodes"),
    ("edges", "SELECT format('%s %s -> %s %s %.2f', kind, src_id, dst_id, provenance, confidence) FROM edges WHERE kind NOT IN ('CONTAINS', 'CONTAINS_UI')"),
    ("unresolved calls", "SELECT format('%s %s <- %s', reason, target_name, caller_id) FROM unresolved_calls"),
];

fn summary(store: &GraphStore) -> String {
    let section = |(title, sql): (&str, &str)| {
        let lines = rows(store, sql);
        let list: String = lines.iter().map(|line| format!("{line}\n")).collect();
        format!("# {title}: {}\n{list}", lines.len())
    };
    SECTIONS.map(section).join("\n")
}

fn lines(text: &str) -> BTreeSet<String> {
    text.lines().map(str::to_string).collect()
}

fn check(fixture: &str) {
    let path = workspace_root().join(format!("crates/cartographer-cli/tests/verify/golden/{fixture}.txt"));
    let actual = summary(&fresh_index(&Project::fixture(fixture).root));
    if std::env::var_os("UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &actual).unwrap();
    }
    let expected = fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(
        expected == actual,
        "The graph of {fixture} changed (- before, + now). If that is intended, run\n  \
         UPDATE_GOLDEN=1 cargo test -p cartographer-cli --test verify golden\n{}",
        difference(&lines(&expected), &lines(&actual))
    );
}

#[test]
fn polyglot_golden() {
    check("polyglot");
}

#[test]
fn product_demo_golden() {
    check("product-demo");
}

fn count_files(folder: &Path) -> usize {
    let entries = fs::read_dir(folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display()));
    entries.map(|entry| entry.unwrap().path()).map(|path| if path.is_dir() { count_files(&path) } else { 1 }).sum()
}

#[test]
fn every_language_has_a_fixture() {
    for lang in ["ts", "js", "java", "python", "go", "rust", "r", "cpp", "c", "csharp"] {
        assert!(count_files(&workspace_root().join("fixtures/polyglot").join(lang)) >= 2, "{lang}");
    }
}

#[test]
fn the_product_demo_has_a_manifest_and_tickets() {
    let demo = workspace_root().join("fixtures/product-demo/.cartographer");
    assert!(demo.join("product.yaml").is_file());
    let tickets: Value = serde_json::from_str(&fs::read_to_string(demo.join("lark_tickets.json")).unwrap()).unwrap();
    assert!(!tickets["data"]["items"].as_array().unwrap().is_empty());
}

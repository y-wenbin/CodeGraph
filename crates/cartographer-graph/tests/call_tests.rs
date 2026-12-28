//! What the answers say about calls: those through a constructor, and those without a link.

use cartographer_graph::{probe_capabilities, trace_flow};
use cartographer_parser::index_repository;
use cartographer_store::GraphStore;
use tempfile::TempDir;

fn indexed(files: &[(&str, &str)]) -> (TempDir, GraphStore) {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(dir.path(), &mut store, false).unwrap();
    (dir, store)
}

#[test]
fn a_trace_goes_through_the_constructor_of_a_new_object() {
    let sources = [
        (
            "cart.ts",
            "export function loadPrices() { return 1; }\n\
             export class Cart {\n  constructor() { loadPrices(); }\n  clear() { return 0; }\n}\n\
             export function open() { return new Cart(); }\n",
        ),
        (
            "cart.py",
            "def load_prices():\n    return 1\n\n\
             class Basket:\n    def __init__(self):\n        load_prices()\n\n    def clear(self):\n        return 0\n\n\
             def start():\n    return Basket()\n",
        ),
    ];
    let (_dir, store) = indexed(&sources);
    for (entry, class, constructor, called) in
        [("open", "Cart", "constructor", "loadPrices"), ("start", "Basket", "__init__", "load_prices")]
    {
        let steps = trace_flow(&store, entry, 5).unwrap().steps;
        let steps: Vec<(usize, &str, &str)> =
            steps.iter().map(|s| (s.depth, s.edge_kind.as_str(), s.symbol.name.as_str())).collect();
        assert_eq!(steps, [(1, "CALLS", class), (2, "CONSTRUCTED_BY", constructor), (3, "CALLS", called)]);
    }
}

#[test]
fn library_calls_are_counted_apart_from_gaps_in_the_project() {
    let (dir, store) = indexed(&[
        ("price.ts", "export const TAX = 2;\nfunction secret() { return 1; }\n"),
        ("use.ts", "export function useIt() { return secret(); }\n"),
        (
            "lib.ts",
            "import fs from 'fs';\nexport function readFileSync() { return 1; }\n\
             export function load() { return fs.readFileSync('a'); }\n",
        ),
    ]);
    let links = probe_capabilities(dir.path(), &store).unwrap().call_links;
    assert_eq!((links.unresolved_in_project, links.library_calls, links.unresolved), (1, 1, 2), "{links:?}");
}

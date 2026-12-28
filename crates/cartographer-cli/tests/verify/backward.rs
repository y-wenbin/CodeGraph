//! Backward: what the graph claims about a line of source must be there.

use crate::support::*;
use cartographer_store::{Edge, EdgeKind, GraphStore, Node, Provenance};
use std::collections::HashMap;
use std::path::Path;

/// The lines of every indexed file, as the parser sees them
struct Sources(HashMap<String, Vec<String>>);

impl Sources {
    fn read(root: &Path, store: &GraphStore) -> Self {
        let lines = |path: &str| {
            let text = cartographer_parser::read_source(&root.join(path)).unwrap_or_else(|| panic!("no source {path}"));
            text.lines().map(str::to_string).collect()
        };
        Self(store.list_files().unwrap().into_iter().map(|f| (f.path.clone(), lines(&f.path))).collect())
    }

    fn line(&self, path: &str, line: i64) -> &str {
        let lines = self.0.get(path).map(Vec::as_slice).unwrap_or_default();
        usize::try_from(line - 1).ok().and_then(|i| lines.get(i)).map_or("", String::as_str)
    }

    /// The expression or import that starts in a line: until its brackets close and no `.call()` follows
    fn statement(&self, path: &str, line: i64) -> String {
        let mut text = String::new();
        for next in line.. {
            let part = self.line(path, next);
            let count = |brackets: [char; 3]| text.matches(brackets).count();
            let is_open = count(['(', '[', '{']) > count([')', ']', '}']);
            if next > line + 200 || (next > line && !is_open && !part.trim_start().starts_with(['.', '?'])) {
                break;
            }
            text.push_str(part);
            text.push('\n');
        }
        text
    }
}

/// What an import can write for `file`: its name, its folder's name for an entry file or a package, or
/// something that the file declares.
fn import_names(file: &str, nodes: &[Node]) -> Vec<String> {
    let mut parts = file.rsplit('/');
    let name = parts.next().unwrap_or("");
    let stem = name.split_once('.').map_or(name, |(stem, _)| stem);
    let folders = file.split('/').rev().skip(1).filter(|folder| *folder != "src").take(1);
    let declared = nodes.iter().filter(|n| n.file_path == file && n.kind.is_code_symbol()).map(|n| n.name.as_str());
    folders.chain([stem]).chain(declared).map(str::to_lowercase).collect()
}

/// Where a name has to stand for a claim to hold
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// In the recorded line
    Line,
    /// In the statement that starts there
    Statement,
}

/// Checks every claim of a project's graph, and returns how many nodes, links and unresolved calls it saw.
///
/// A link has to name its target in the source node's file: a call, test or parent type by the target's
/// name, because the resolver never follows an alias, and an import by one of [`import_names`].
fn check(project: &str, root: &Path, store: &GraphStore, place: Place) -> (usize, usize, usize) {
    let sources = Sources::read(root, store);
    let nodes = store.list_nodes().unwrap();
    let by_id: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut wrong = Vec::new();

    let symbols: Vec<&Node> = nodes.iter().filter(|n| n.kind.is_code_symbol()).collect();
    for n in &symbols {
        let total = sources.0.get(&n.file_path).map_or(0, Vec::len) as i64;
        let in_range = 1 <= n.start_line && n.start_line <= n.end_line && n.end_line <= total;
        let is_named = (n.start_line..=n.end_line).any(|line| sources.line(&n.file_path, line).contains(&n.name));
        if !in_range || !is_named {
            wrong.push(format!("node {} at {}..{} of {total}", n.id, n.start_line, n.end_line));
        }
    }

    let edges: Vec<Edge> = store.list_edges().unwrap();
    for e in &edges {
        let (Some(src), Some(dst)) = (by_id.get(e.src_id.as_str()), by_id.get(e.dst_id.as_str())) else {
            wrong.push(format!("dangling {} {} -> {}", e.kind.as_str(), e.src_id, e.dst_id));
            continue;
        };
        let is_guess = matches!(e.provenance, Provenance::Inferred | Provenance::Ambiguous | Provenance::AgentInferred);
        if is_guess && e.confidence >= 0.90 {
            wrong.push(format!("a guess at {:.2}: {} {} -> {}", e.confidence, e.kind.as_str(), src.id, dst.id));
        }
        if !is_link(e) {
            continue;
        }
        if e.provenance == Provenance::AstExtracted && e.confidence < 0.90 {
            wrong.push(format!("a fact at {:.2}: {} {} -> {}", e.confidence, e.kind.as_str(), src.id, dst.id));
        }
        // An import counts as a whole: its names and its path are often on different lines
        let line = match (e.kind.clone(), place) {
            (EdgeKind::Imports, _) | (_, Place::Statement) => sources.statement(&src.file_path, e.line),
            _ => sources.line(&src.file_path, e.line).to_string(),
        };
        let is_there = match e.kind {
            EdgeKind::Imports => {
                let line = line.to_lowercase().replace('-', "_");
                import_names(&dst.file_path, &nodes).iter().any(|name| line.contains(&name.replace('-', "_")))
            }
            _ => line.contains(&dst.name),
        };
        if !is_there {
            wrong.push(format!("{} {} -> {} is not in line {}: `{}`", e.kind.as_str(), src.id, dst.id, e.line, line.trim()));
        }
    }

    let unresolved = rows(store, "SELECT file_path || char(9) || line || char(9) || target_name FROM unresolved_calls");
    for call in &unresolved {
        let [file, line, name] = call.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let at = line.parse().unwrap();
        let text = match place {
            Place::Line => sources.line(file, at).to_string(),
            Place::Statement => sources.statement(file, at),
        };
        if !text.contains(name) {
            wrong.push(format!("unresolved {name} is not in {file}:{line}: `{}`", text.trim()));
        }
    }

    let links = edges.iter().filter(|e| is_link(e)).count();
    println!("{project}: {} symbols, {} edges, {links} links, {} unresolved calls", symbols.len(), edges.len(), unresolved.len());
    assert!(wrong.is_empty(), "{project}: {} wrong claims\n{}", wrong.len(), wrong.join("\n"));
    (symbols.len(), links, unresolved.len())
}

#[test]
fn fixtures_claim_only_what_their_source_says() {
    for name in ["polyglot", "product-demo"] {
        let mut project = Project::fixture(name);
        let store = project.store();
        let (symbols, links, _) = check(name, &project.root, &store, Place::Line);
        assert!(symbols > 0 && links > 0);
    }
}

#[test]
fn this_repository_claims_only_what_its_source_says() {
    let root = workspace_root();
    let store = fresh_index(&root);
    let (symbols, links, unresolved) = check("the-cartographer", &root, &store, Place::Statement);
    assert!(symbols > 1_000 && links > 1_000 && unresolved > 100);
}

#[test]
fn a_call_is_recorded_at_the_line_that_names_it() {
    let mut project = Project::new(&[(
        "src/a.ts",
        "export class Cart {\n  addLine() { return this; }\n  checkOut() {}\n}\nexport function buy(cart: Cart) {\n  cart\n    .addLine()\n    .checkOut();\n}\n",
    )]);
    let store = project.store();
    check("chain", &project.root, &store, Place::Line);
}

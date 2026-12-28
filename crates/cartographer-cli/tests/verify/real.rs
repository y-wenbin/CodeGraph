//! Certain links in this repository's own source, checked by a rule that reads only the source.

use crate::support::*;
use cartographer_store::{EdgeKind, GraphStore, Node};
use std::collections::HashMap;
use std::fs;

struct Call<'a> {
    text: String,
    line: i64,
    from: &'a Node,
    to: &'a Node,
}

#[derive(Debug, PartialEq)]
enum Verdict {
    True,
    Wrong(String),
    /// A person has to read it
    Unclear,
}

/// The type that holds a method: `Cart` for `method::a.rs::Cart::save`
fn owner(node: &Node) -> Option<&str> {
    let mut parts = node.id.rsplit("::").skip(1);
    parts.next().filter(|_| node.id.matches("::").count() > 2)
}

/// What stands before `name(` in the line: `Cart` and `::`, `cart` and `.`, or two empty texts
fn receiver<'l>(line: &'l str, name: &str) -> Option<(&'l str, &'l str)> {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    let at = line.match_indices(name).map(|(at, _)| at).find(|at| {
        let after = &line[at + name.len()..];
        !line[..*at].ends_with(is_name) && !line[..*at].ends_with("fn ") && after.starts_with(['(', ':', '<'])
    })?;
    let before = &line[..at];
    let (before, separator) = match (before.strip_suffix("::"), before.strip_suffix(['.', '?'])) {
        (Some(rest), _) => (rest, "::"),
        (_, Some(rest)) => (rest, "."),
        _ => return Some(("", "")),
    };
    // `Vec::<String>`
    let before = if before.ends_with('>') { before.split_at(before.rfind("::<")?).0 } else { before };
    let start = before.rfind(|c| !is_name(c)).map_or(0, |at| at + 1);
    Some((&before[start..], separator))
}

fn judge(call: &Call, files: &HashMap<String, String>) -> Verdict {
    let Call { text, from, to, .. } = call;
    let source = &files[&from.file_path];
    let Some((before, separator)) = receiver(text, &to.name) else {
        return if text.contains(&to.name) { Verdict::Unclear } else { Verdict::Wrong("the line does not name it".into()) };
    };
    let module = to.file_path.rsplit('/').next().unwrap().split('.').next().unwrap();
    let folder = to.file_path.rsplit('/').nth(1).unwrap_or("");
    let is_same_file = from.file_path == to.file_path;
    let is_import = |line: &str| {
        let line = line.trim_start();
        line.starts_with(['i', 'u', 'p', '}']) && (line.contains("import") || line.contains("use ") || line.contains("from "))
    };
    let is_imported = || {
        let globs = ["::*", "* as"].iter().any(|glob| source.lines().any(|l| is_import(l) && l.contains(glob)));
        globs || source.split(';').any(|s| s.lines().any(is_import) && s.contains(&to.name))
    };
    match (separator, owner(to)) {
        ("", None) if is_same_file || is_imported() => Verdict::True,
        ("", None) => Verdict::Wrong("another file that is not imported".into()),
        ("::", Some(owner)) if [owner, "Self"].contains(&before) => Verdict::True,
        ("::", _) if before == module || before == folder || before.starts_with("cartographer_") || before == "super" || before == "crate" => Verdict::True,
        ("::", Some(owner)) if before.starts_with(char::is_uppercase) && !source.contains(&format!("{owner} as {before}")) => {
            Verdict::Wrong(format!("`{before}` is not `{owner}`"))
        }
        (".", Some(owner)) if ["self", "this"].contains(&before) && from.id.contains(&format!("::{owner}::")) => Verdict::True,
        // `store: &GraphStore`, `let store = GraphStore::open(..)` or `store = new GraphStore()`
        (".", Some(owner)) => {
            let states_type = |line: &str| {
                let rest = line.split_once(before).map_or("", |(_, rest)| rest);
                !before.is_empty() && rest.trim_start().starts_with([':', '=', '!', '?']) && rest.contains(owner)
            };
            if source.lines().any(states_type) { Verdict::True } else { Verdict::Unclear }
        }
        _ => Verdict::Unclear,
    }
}

fn certain_calls(store: &GraphStore) -> (Vec<Node>, Vec<(String, String, i64)>) {
    let edges = store.list_edges().unwrap().into_iter().filter(|e| e.kind == EdgeKind::Calls && e.confidence >= 0.90);
    // The rule knows how these two import
    let edges = edges.filter(|e| e.src_id.contains(".rs::") || e.src_id.contains(".ts"));
    let mut calls: Vec<_> = edges.map(|e| (e.src_id, e.dst_id, e.line)).collect();
    calls.sort();
    (store.list_nodes().unwrap(), calls)
}

fn judge_all(pick: impl Fn(Vec<(String, String, i64)>) -> Vec<(String, String, i64)>) -> Vec<(String, Verdict)> {
    let root = workspace_root();
    let store = fresh_index(&root);
    let (nodes, calls) = certain_calls(&store);
    let nodes: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let files: HashMap<String, String> = store
        .list_files()
        .unwrap()
        .into_iter()
        .map(|f| (f.path.clone(), fs::read_to_string(root.join(&f.path)).unwrap_or_default()))
        .collect();
    let judged = pick(calls).into_iter().map(|(from, to, line)| {
        let from = nodes[from.as_str()];
        let text = files[&from.file_path].lines().nth(line as usize - 1).unwrap_or("").to_string();
        let call = Call { text, line, from, to: nodes[to.as_str()] };
        let title = format!("{}:{} -> {}: `{}`", from.file_path, call.line, call.to.id, call.text.trim());
        (title, judge(&call, &files))
    });
    judged.collect()
}

fn wrong(judged: &[(String, Verdict)]) -> Vec<String> {
    let wrong = judged.iter().filter_map(|(title, verdict)| match verdict {
        Verdict::Wrong(why) => Some(format!("{why}: {title}")),
        _ => None,
    });
    wrong.collect()
}

/// 100 of Rust and 100 of TypeScript, the same ones for the same source.
#[test]
fn a_sample_of_certain_links_agrees_with_the_source() {
    let judged = judge_all(|calls| {
        let mut state: u64 = 2;
        let mut sample = Vec::new();
        for extension in [".rs::", ".ts"] {
            let mut of_language: Vec<_> = calls.iter().filter(|(from, ..)| from.contains(extension)).cloned().collect();
            for _ in 0..100 {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                sample.push(of_language.swap_remove((state % of_language.len() as u64) as usize));
            }
        }
        sample
    });
    assert_eq!(judged.len(), 200);
    let unclear = judged.iter().filter(|(_, verdict)| *verdict == Verdict::Unclear);
    let unclear: Vec<&str> = unclear.map(|(title, _)| title.as_str()).collect();
    println!("{} to read by hand:\n{}", unclear.len(), unclear.join("\n"));
    assert!(unclear.len() < 100, "the rule decides too little");
    assert!(wrong(&judged).is_empty(), "{}", wrong(&judged).join("\n"));
}

#[test]
fn no_certain_link_contradicts_the_type_or_module_before_the_name() {
    let judged = judge_all(|calls| calls);
    assert!(judged.len() > 3_000);
    assert!(wrong(&judged).is_empty(), "{}", wrong(&judged).join("\n"));
}

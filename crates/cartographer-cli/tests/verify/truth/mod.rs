//! Call graphs that are known by construction. The source says after `@@` what each call of its line means:
//!
//! - `save => a.ts::save`: the call is certainly this symbol, and the graph has to know
//! - `save -> a.ts::save`: it is this symbol, but a guess or an entry in `unresolved_calls` is enough
//! - `save -> -`: it is none of the project's symbols that a reader could take it for
//! - `extends => ::Base`: the same for a parent type
//!
//! `::save` is short for a symbol of the same file. Two promises are checked: whatever the graph calls certain
//! is written there (nothing is invented), and every call that is written there is in the graph as a link or
//! as an unresolved call (nothing is dropped).

mod cross;
mod dotnet;
mod go;
mod jvm;
mod native;
mod python;
mod rust;
mod scripts;
mod typescript;

use crate::support::*;
use cartographer_parser::index_repository;
use cartographer_store::{EdgeKind, GraphStore, Provenance};
use tempfile::tempdir;

pub type Files<'a> = &'a [(&'a str, &'a str)];

struct Expected<'a> {
    file: &'a str,
    line: i64,
    name: &'a str,
    /// Without its kind: `a.ts::Cart::save`
    target: Option<String>,
    has_to_be_certain: bool,
}

fn expectations<'a>(files: Files<'a>) -> Vec<Expected<'a>> {
    let mut all = Vec::new();
    for &(file, text) in files {
        for (i, line) in text.lines().enumerate() {
            let Some((_, notes)) = line.split_once("@@") else { continue };
            for note in notes.split(';').map(|note| note.trim().trim_end_matches("*/").trim()) {
                let (name, target, has_to_be_certain) = match (note.split_once(" => "), note.split_once(" -> ")) {
                    (Some((name, target)), _) => (name, target, true),
                    (_, Some((name, target))) => (name, target, false),
                    _ => panic!("{file}:{}: `{note}`", i + 1),
                };
                let target = match target {
                    "-" => None,
                    _ if target.starts_with("::") => Some(format!("{file}{target}")),
                    _ => Some(target.to_string()),
                };
                all.push(Expected { file, line: i as i64 + 1, name, target, has_to_be_certain });
            }
        }
    }
    all
}

pub fn index(files: Files) -> GraphStore {
    let dir = tempdir().unwrap();
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(dir.path(), &mut store, false).unwrap();
    store
}

/// `a.ts::save` for `function::a.ts::save`
fn without_kind(id: &str) -> &str {
    id.split_once("::").map_or(id, |(_, rest)| rest)
}

fn file_of(id: &str) -> &str {
    without_kind(id).split("::").next().unwrap_or("")
}

/// Calls that the parser found and that are neither a link nor unresolved. A link stands for a call if it leads from
/// the same caller and line to what the call names, or to the class that `super()` constructs.
pub fn lost_calls(store: &GraphStore) -> Vec<String> {
    let lost = rows(
        store,
        "SELECT r.src_id || ':' || r.line || ' ' || r.target_name FROM file_refs r
         WHERE r.ref_kind = 'call'
           AND NOT EXISTS (
               SELECT 1 FROM edges e JOIN nodes n ON n.id = e.dst_id
               WHERE e.kind = 'CALLS' AND e.src_id = r.src_id AND e.line = r.line AND (n.name = r.target_name OR r.target_name = 'super')
           )
           AND NOT EXISTS (
               SELECT 1 FROM unresolved_calls u
               WHERE u.caller_id = r.src_id AND u.line = r.line AND u.target_name = r.target_name
           )",
    );
    lost.into_iter().collect()
}

/// Compares the graph of `files` with what their comments say, and returns every difference.
fn differences(files: Files) -> Vec<String> {
    let expected = expectations(files);
    let store = index(files);
    let ids: Vec<String> = store.list_nodes().unwrap().into_iter().map(|n| n.id).collect();
    let mut wrong: Vec<String> = lost_calls(&store).into_iter().map(|call| format!("LOST {call}")).collect();
    for target in expected.iter().filter_map(|e| e.target.as_deref()) {
        assert!(ids.iter().any(|id| without_kind(id) == target), "no symbol {target} in {ids:?}");
    }

    let edges: Vec<_> = store.list_edges().unwrap().into_iter().filter(|e| is_link(e) && e.kind != EdgeKind::Imports).collect();
    let is_parent = |kind: &EdgeKind| matches!(kind, EdgeKind::Extends | EdgeKind::Implements);
    for e in edges.iter().filter(|e| e.confidence >= 0.90) {
        let (file, target) = (file_of(&e.src_id), without_kind(&e.dst_id));
        let is_true = expected.iter().any(|x| {
            (x.file, x.line, x.target.as_deref()) == (file, e.line, Some(target)) && (x.name == "extends") == is_parent(&e.kind)
        });
        if !is_true {
            wrong.push(format!("INVENTED {} {file}:{} -> {} at {:.2}", e.kind.as_str(), e.line, e.dst_id, e.confidence));
        }
    }

    for e in edges.iter().filter(|e| e.confidence < 0.90) {
        let is_marked = match e.provenance {
            Provenance::Inferred => e.confidence <= 0.72,
            Provenance::Ambiguous => e.confidence == 0.40,
            _ => false,
        };
        if !is_marked {
            wrong.push(format!("UNMARKED GUESS {} -> {} {} at {}", e.src_id, e.dst_id, e.provenance.as_str(), e.confidence));
        }
    }

    let unresolved = rows(&store, "SELECT file_path || ':' || line || ' ' || target_name FROM unresolved_calls");
    for Expected { file, line, name, target, has_to_be_certain } in &expected {
        let is_here = |id: &str, at: i64| file_of(id) == *file && at == *line;
        let mut here = edges.iter().filter(|e| is_here(&e.src_id, e.line) && is_parent(&e.kind) == (*name == "extends"));
        if *has_to_be_certain {
            if !here.any(|e| e.confidence >= 0.90 && Some(without_kind(&e.dst_id)) == target.as_deref()) {
                wrong.push(format!("NOT CERTAIN {file}:{line} {name} -> {target:?}"));
            }
            continue;
        }
        let is_linked = here.any(|e| {
            let id = without_kind(&e.dst_id);
            Some(id) == target.as_deref() || id.split("@L").next().unwrap().ends_with(&format!("::{name}"))
        });
        if *name != "extends" && !is_linked && !unresolved.contains(&format!("{file}:{line} {name}")) {
            wrong.push(format!("DROPPED {file}:{line} {name} -> {target:?}"));
        }
    }
    wrong
}

#[track_caller]
pub fn check(files: Files) {
    let wrong = differences(files);
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The imports that are given as certain: `a.ts -> b.ts`
pub fn certain_imports(files: Files) -> Vec<String> {
    let edges = index(files).list_edges().unwrap();
    let imports = edges.iter().filter(|e| e.kind == EdgeKind::Imports && e.confidence >= 0.90);
    imports.map(|e| format!("{} -> {}", without_kind(&e.src_id), without_kind(&e.dst_id))).collect()
}

/// The same promise for the fixtures and for this repository. [`check`] keeps it for every project of the truth tables.
#[test]
fn every_call_is_a_link_or_unresolved() {
    for root in [Project::fixture("polyglot").root.clone(), Project::fixture("product-demo").root.clone(), workspace_root()] {
        let store = fresh_index(&root);
        assert!(!rows(&store, "SELECT src_id FROM file_refs WHERE ref_kind = 'call'").is_empty(), "{root:?}");
        assert_eq!(lost_calls(&store), [""; 0], "{root:?}");
    }
}

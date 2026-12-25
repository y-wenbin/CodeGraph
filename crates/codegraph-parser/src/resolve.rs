use crate::extract::{file_node_id, ParsedFile};
use codegraph_store::{Edge, EdgeKind, FileRefRecord, Node, NodeKind, Provenance};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Converts a parsed file's cross-file references (imports, heritage, calls) into compact
/// `FileRefRecord` rows suitable for SQLite persistence so incremental runs never re-parse clean files.
pub fn parsed_file_to_refs(pf: &ParsedFile) -> Vec<FileRefRecord> {
    let mut out =
        Vec::with_capacity(pf.imports.len() + pf.heritage.len() + pf.calls.len());
    for imp in &pf.imports {
        out.push(FileRefRecord {
            file_path: pf.file.path.clone(),
            ref_kind: "import".to_string(),
            src_id: imp.from_file.clone(),
            target_name: imp.specifier.clone(),
            extra: String::new(),
            line: imp.line,
            flags: 0,
        });
    }
    for h in &pf.heritage {
        out.push(FileRefRecord {
            file_path: pf.file.path.clone(),
            ref_kind: "heritage".to_string(),
            src_id: h.child_id.clone(),
            target_name: h.parent_name.clone(),
            extra: String::new(),
            line: h.line,
            flags: if h.is_implements { 1 } else { 0 },
        });
    }
    for c in &pf.calls {
        out.push(FileRefRecord {
            file_path: pf.file.path.clone(),
            ref_kind: "call".to_string(),
            src_id: c.caller_id.clone(),
            target_name: c.callee_name.clone(),
            extra: c.receiver_hint.clone().unwrap_or_default(),
            line: c.line,
            flags: if c.is_from_test { 1 } else { 0 },
        });
    }
    out
}

/// Resolves cross-file imports, heritage (`EXTENDS`/`IMPLEMENTS`), calls, and `TESTS` edges
/// without collapsing distinct same-named symbols across different files.
pub fn resolve_cross_file_edges(all_nodes: &[Node], parsed_files: &[ParsedFile]) -> Vec<Edge> {
    let mut refs = Vec::new();
    for pf in parsed_files {
        refs.extend(parsed_file_to_refs(pf));
    }
    resolve_cross_file_edges_from_refs(all_nodes, &refs)
}

/// Resolves cross-file edges directly from persisted `FileRefRecord` rows (zero re-parsing).
pub fn resolve_cross_file_edges_from_refs(
    all_nodes: &[Node],
    refs: &[FileRefRecord],
) -> Vec<Edge> {
    let mut file_paths: HashSet<String> = HashSet::new();
    let mut by_file_and_name: HashMap<(String, String), Vec<String>> = HashMap::new();
    let mut by_name: HashMap<String, Vec<(String, String, NodeKind)>> = HashMap::new();
    let mut node_kind_map: HashMap<String, NodeKind> = HashMap::new();
    let mut module_to_files: HashMap<String, Vec<String>> = HashMap::new();

    for n in all_nodes {
        file_paths.insert(n.file_path.clone());
        node_kind_map.insert(n.id.clone(), n.kind.clone());
        if n.kind == NodeKind::Module {
            module_to_files
                .entry(n.name.to_ascii_lowercase())
                .or_default()
                .push(n.file_path.clone());
        }
        if n.kind != NodeKind::File {
            by_file_and_name
                .entry((n.file_path.clone(), n.name.clone()))
                .or_default()
                .push(n.id.clone());
            by_name
                .entry(n.name.clone())
                .or_default()
                .push((n.id.clone(), n.file_path.clone(), n.kind.clone()));
        }
    }

    let file_list: Vec<String> = file_paths.iter().cloned().collect();
    let mut edges: Vec<Edge> = Vec::new();
    let mut imported_files_by_src: HashMap<String, HashSet<String>> = HashMap::new();

    // 1. Resolve file-level IMPORTS (by path, module/namespace declaration, or package stem)
    for r in refs.iter().filter(|r| r.ref_kind == "import") {
        let src_file = &r.file_path;
        let src_file_id = file_node_id(src_file);
        let mut matched_files = resolve_import_specifier(src_file, &r.target_name, &file_list);
        if let Some(ns_files) = module_to_files.get(&r.target_name.trim().to_ascii_lowercase()) {
            for nf in ns_files {
                if !matched_files.contains(nf) {
                    matched_files.push(nf.clone());
                }
            }
        }
        for target_file in matched_files {
            if target_file == *src_file {
                continue;
            }
            imported_files_by_src
                .entry(src_file.clone())
                .or_default()
                .insert(target_file.clone());
            edges.push(Edge::new(
                src_file_id.clone(),
                file_node_id(&target_file),
                EdgeKind::Imports,
                Provenance::AstExtracted,
                0.95,
                r.line,
            ));
        }
    }

    // 2. Resolve heritage (EXTENDS / IMPLEMENTS)
    for r in refs.iter().filter(|r| r.ref_kind == "heritage") {
        let imported = imported_files_by_src.get(&r.file_path);
        if let Some((target_id, prov, conf)) = resolve_symbol(
            &r.file_path,
            &r.target_name,
            None,
            imported,
            &by_file_and_name,
            &by_name,
            true,
        ) {
            if target_id != r.src_id {
                let kind = if r.flags != 0 {
                    EdgeKind::Implements
                } else {
                    EdgeKind::Extends
                };
                edges.push(Edge::new(
                    r.src_id.clone(),
                    target_id,
                    kind,
                    prov,
                    conf,
                    r.line,
                ));
            }
        }
    }

    // 3. Resolve CALLS + promote TESTS edges when a test calls a non-test symbol
    for r in refs.iter().filter(|r| r.ref_kind == "call") {
        let imported = imported_files_by_src.get(&r.file_path);
        let receiver_hint = if r.extra.is_empty() {
            None
        } else {
            Some(r.extra.as_str())
        };
        if let Some((target_id, prov, conf)) = resolve_symbol(
            &r.file_path,
            &r.target_name,
            receiver_hint,
            imported,
            &by_file_and_name,
            &by_name,
            false,
        ) {
            if target_id == r.src_id {
                continue;
            }
            edges.push(Edge::new(
                r.src_id.clone(),
                target_id.clone(),
                EdgeKind::Calls,
                prov.clone(),
                conf,
                r.line,
            ));

            let target_is_test = matches!(node_kind_map.get(&target_id), Some(NodeKind::Test));
            if r.flags != 0 && !target_is_test {
                edges.push(Edge::new(
                    r.src_id.clone(),
                    target_id,
                    EdgeKind::Tests,
                    prov,
                    conf,
                    r.line,
                ));
            }
        }
    }

    edges
}

fn is_ambiguous_generic_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "new"
            | "default"
            | "parse"
            | "get"
            | "set"
            | "from"
            | "into"
            | "clone"
            | "push"
            | "pop"
            | "len"
            | "is_empty"
            | "init"
            | "run"
            | "close"
            | "read"
            | "write"
            | "open"
            | "build"
            | "create"
            | "update"
            | "delete"
            | "fmt"
            | "eq"
            | "hash"
            | "next"
            | "map"
            | "filter"
            | "collect"
            | "to_string"
            | "as_str"
            | "unwrap"
            | "expect"
            | "ok"
            | "err"
            | "log"
            | "debug"
            | "info"
            | "warn"
            | "error"
            | "test"
            | "setup"
            | "main"
            | "render"
            | "handle"
            | "send"
            | "recv"
            | "start"
            | "stop"
            | "reset"
            | "clear"
            | "add"
            | "remove"
            | "insert"
            | "contains"
            | "find"
            | "load"
            | "save"
            | "check"
            | "validate"
            | "format"
            | "encode"
            | "decode"
            | "serialize"
            | "deserialize"
            | "drop"
            | "count"
            | "index"
            | "keys"
            | "values"
            | "items"
            | "join"
            | "split"
            | "trim"
            | "replace"
            | "slice"
            | "sort"
            | "reverse"
            | "apply"
            | "call"
            | "bind"
            | "exec"
            | "eval"
    )
}

fn resolve_symbol(
    src_file: &str,
    name: &str,
    receiver_hint: Option<&str>,
    imported_files: Option<&HashSet<String>>,
    by_file_and_name: &HashMap<(String, String), Vec<String>>,
    by_name: &HashMap<String, Vec<(String, String, NodeKind)>>,
    prefer_types: bool,
) -> Option<(String, Provenance, f64)> {
    // 1. Same file exact match
    if let Some(ids) = by_file_and_name.get(&(src_file.to_string(), name.to_string())) {
        if let Some(best) = pick_best_id(ids, receiver_hint) {
            return Some((best, Provenance::AstExtracted, 0.95));
        }
    }

    // 2. Imported files exact match
    if let Some(imp_set) = imported_files {
        let mut candidates = Vec::new();
        for imp_file in imp_set {
            if let Some(ids) = by_file_and_name.get(&(imp_file.clone(), name.to_string())) {
                candidates.extend(ids.iter().cloned());
            }
        }
        if let Some(best) = pick_best_id(&candidates, receiver_hint) {
            return Some((best, Provenance::AstExtracted, 0.90));
        }
    }

    // 3. Global symbol table (unique or disambiguated — never blindly attach ambiguous names!)
    let global = by_name.get(name)?;
    let filtered: Vec<&(String, String, NodeKind)> = if prefer_types {
        let t: Vec<_> = global
            .iter()
            .filter(|(_, _, k)| {
                matches!(
                    k,
                    NodeKind::Class | NodeKind::Interface | NodeKind::Struct | NodeKind::Trait | NodeKind::Enum
                )
            })
            .collect();
        if t.is_empty() {
            global.iter().collect()
        } else {
            t
        }
    } else {
        global.iter().collect()
    };

    let generic = !prefer_types && is_ambiguous_generic_name(name);

    // Disambiguate by receiver hint first
    if let Some(recv) = receiver_hint {
        let recv_low = recv.to_ascii_lowercase();
        let recv_hits: Vec<&&(String, String, NodeKind)> = filtered
            .iter()
            .filter(|(id, f, _)| {
                id.to_ascii_lowercase().contains(&recv_low)
                    || f.to_ascii_lowercase().contains(&recv_low)
            })
            .collect();
        if recv_hits.len() == 1 {
            return Some((recv_hits[0].0.clone(), Provenance::Inferred, 0.72));
        }
    }

    // Same-directory match (prefer unambiguous matches, and never attach generic names if multiple match)
    let src_dir = Path::new(src_file)
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or("");
    if !src_dir.is_empty() {
        let dir_hits: Vec<&&(String, String, NodeKind)> = filtered
            .iter()
            .filter(|(_, f, _)| Path::new(f).parent().and_then(|p| p.to_str()) == Some(src_dir))
            .collect();
        if dir_hits.len() == 1 {
            return Some((dir_hits[0].0.clone(), Provenance::Inferred, 0.65));
        }
    }

    // Globally unique non-generic symbol
    if filtered.len() == 1 && !generic {
        return Some((filtered[0].0.clone(), Provenance::AstExtracted, 0.80));
    }

    // Do NOT blindly attach unimported, globally ambiguous symbols to `filtered.first()`.
    None
}

fn pick_best_id(ids: &[String], receiver_hint: Option<&str>) -> Option<String> {
    if ids.is_empty() {
        return None;
    }
    if ids.len() == 1 {
        return Some(ids[0].clone());
    }
    if let Some(recv) = receiver_hint {
        let r = recv.to_ascii_lowercase();
        if let Some(hit) = ids.iter().find(|id| id.to_ascii_lowercase().contains(&r)) {
            return Some(hit.clone());
        }
    }
    Some(ids[0].clone())
}

fn resolve_import_specifier(from_file: &str, specifier: &str, all_files: &[String]) -> Vec<String> {
    let mut matches = Vec::new();
    let spec = specifier.trim();
    if spec.is_empty() {
        return matches;
    }

    // Direct relative path resolution (TS/JS/R/C/C++)
    if spec.starts_with('.') {
        let base_dir = Path::new(from_file).parent().unwrap_or_else(|| Path::new(""));
        let joined = normalize_path(&base_dir.join(spec));
        for f in all_files {
            if f == &joined || strip_ext(f) == strip_ext(&joined) || f.starts_with(&format!("{joined}/index.")) {
                matches.push(f.clone());
            }
        }
        if !matches.is_empty() {
            return matches;
        }
    }

    // Exact or suffix path match (R `source("R/stats.R")`, C/C++ `#include "math_ops.h"`)
    let norm_spec = spec.replace('\\', "/");
    for f in all_files {
        if f == &norm_spec || f.ends_with(&format!("/{norm_spec}")) {
            matches.push(f.clone());
        }
    }
    if !matches.is_empty() {
        return matches;
    }

    // Python / Java / C# dotted module or Rust `crate::a::b` -> path segments
    let cleaned = norm_spec
        .trim_start_matches("crate::")
        .trim_start_matches("super::")
        .trim_start_matches("self::");
    let path_like = cleaned
        .split('{')
        .next()
        .unwrap_or(cleaned)
        .trim_end_matches("::")
        .replace("::", "/")
        .replace('.', "/");

    let last_seg = path_like.rsplit('/').next().unwrap_or("").to_ascii_lowercase();

    for f in all_files {
        let f_no_ext = strip_ext(f);
        let f_low = f_no_ext.to_ascii_lowercase();
        let pl_low = path_like.to_ascii_lowercase();
        if !pl_low.is_empty()
            && (f_low == pl_low
                || f_low.ends_with(&format!("/{pl_low}"))
                || f_low.ends_with(&format!("/{pl_low}/mod"))
                || f_low.ends_with(&format!("/{pl_low}/__init__")))
        {
            matches.push(f.clone());
            continue;
        }
        // Go package folder match or C# namespace directory/file match
        if !last_seg.is_empty() {
            if let Some(parent) = Path::new(f).parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()) {
                if parent.eq_ignore_ascii_case(&last_seg) {
                    matches.push(f.clone());
                }
            }
            if let Some(stem) = Path::new(f).file_stem().and_then(|s| s.to_str()) {
                if stem.eq_ignore_ascii_case(&last_seg) && !matches.contains(f) {
                    matches.push(f.clone());
                }
            }
        }
    }

    matches.sort();
    matches.dedup();
    matches
}

fn normalize_path(path: &Path) -> String {
    let mut stack: Vec<String> = Vec::new();
    for comp in path.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                stack.pop();
            }
            std::path::Component::Normal(s) => {
                stack.push(s.to_string_lossy().to_string());
            }
            _ => {}
        }
    }
    stack.join("/")
}

fn strip_ext(p: &str) -> &str {
    p.rsplit_once('.').map(|(s, _)| s).unwrap_or(p)
}

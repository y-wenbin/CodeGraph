//! Files that import each other in a circle.

use anyhow::Result;
use cartographer_store::{Edge, EdgeKind, GraphStore};
use std::collections::{BTreeSet, HashMap};

pub fn detect_file_cycles(store: &GraphStore) -> Result<Vec<Vec<String>>> {
    Ok(file_cycles(&store.list_edges_by_kind(&EdgeKind::Imports)?))
}

/// The strongly connected components of the `IMPORTS` links in `edges`, after Tarjan. With a stack of its own,
/// because a chain of imports can be deeper than the thread's stack.
pub(crate) fn file_cycles(edges: &[Edge]) -> Vec<Vec<String>> {
    let imports = edges.iter().filter(|e| e.kind == EdgeKind::Imports && e.src_id != e.dst_id);
    let links: BTreeSet<(&str, &str)> = imports.map(|e| (e.src_id.as_str(), e.dst_id.as_str())).collect();
    let files: BTreeSet<&str> = links.iter().flat_map(|&(src, dst)| [src, dst]).collect();
    let files: Vec<&str> = files.into_iter().collect();
    let position: HashMap<&str, usize> = files.iter().enumerate().map(|(i, file)| (*file, i)).collect();
    let mut imported: Vec<Vec<usize>> = vec![Vec::new(); files.len()];
    for (src, dst) in &links {
        imported[position[src]].push(position[dst]);
    }

    /// Every index is below this
    const UNVISITED: usize = usize::MAX;
    let mut next_index = 0;
    let mut index = vec![UNVISITED; files.len()];
    let mut lowlink = vec![UNVISITED; files.len()];
    let mut on_stack = vec![false; files.len()];
    let mut stack: Vec<usize> = Vec::new();
    // A file, and how many of its imports were followed
    let mut calls: Vec<(usize, usize)> = Vec::new();
    let mut cycles: Vec<Vec<String>> = Vec::new();

    for start in 0..files.len() {
        if index[start] == UNVISITED {
            calls.push((start, 0));
        }
        while let Some((file, followed)) = calls.last_mut() {
            let file = *file;
            if *followed == 0 && index[file] == UNVISITED {
                index[file] = next_index;
                lowlink[file] = next_index;
                next_index += 1;
                stack.push(file);
                on_stack[file] = true;
            }
            if let Some(&next) = imported[file].get(*followed) {
                *followed += 1;
                if index[next] == UNVISITED {
                    calls.push((next, 0));
                } else if on_stack[next] {
                    lowlink[file] = lowlink[file].min(index[next]);
                }
                continue;
            }
            calls.pop();
            if let Some(&(importer, _)) = calls.last() {
                lowlink[importer] = lowlink[importer].min(lowlink[file]);
            }
            if lowlink[file] == index[file] {
                let first = stack.iter().rposition(|&member| member == file).unwrap_or_default();
                let members = stack.split_off(first);
                members.iter().for_each(|&member| on_stack[member] = false);
                if members.len() > 1 {
                    let mut cycle: Vec<String> = members.into_iter().map(|member| files[member].to_string()).collect();
                    cycle.sort();
                    cycles.push(cycle);
                }
            }
        }
    }
    cycles.sort();
    cycles
}

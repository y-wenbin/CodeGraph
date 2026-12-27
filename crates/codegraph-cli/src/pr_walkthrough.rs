use anyhow::{bail, Result};
use codegraph_graph::{
    detect_file_cycles, impact_analysis, CoChangeWarning, GraphDiffHealth, ImpactEntry, ProductRef,
};
use codegraph_parser::{
    decode_source, lang::Language, parse_source_file, resolve::resolve_cross_file_edges_from_refs,
    resolve::parsed_file_to_refs,
};
use codegraph_store::{EdgeKind, GraphStore, Node, SnapshotDiff, SnapshotEdgeRecord};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitRefEntry {
    pub name: String,
    pub sha: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrWalkthroughReport {
    pub base_ref: String,
    pub head_ref: String,
    pub changed_files: Vec<String>,
    pub added_files: Vec<String>,
    pub deleted_files: Vec<String>,
    pub structural_diff: SnapshotDiff,
    pub current_cycles: Vec<Vec<String>>,
    pub new_cycles: Vec<Vec<String>>,
    pub resolved_cycles: Vec<Vec<String>>,
    pub tests_to_run: Vec<ImpactEntry>,
    pub affected_ui_elements: Vec<ProductRef>,
    pub affected_prototypes: Vec<ProductRef>,
    pub affected_features: Vec<ProductRef>,
    pub related_tickets: Vec<ProductRef>,
    pub git_co_change_warnings: Vec<CoChangeWarning>,
    pub markdown: String,
}

/// Lists useful git base refs (`HEAD~1`, local branches, recent commits) for ChangesView.
pub fn list_git_refs(repo_root: &Path) -> Vec<GitRefEntry> {
    let mut refs = Vec::new();
    let mut seen = HashSet::new();

    if let Some(sha) = git_rev_parse(repo_root, "HEAD~1") {
        if seen.insert("HEAD~1".to_string()) {
            refs.push(GitRefEntry {
                name: "HEAD~1".into(),
                sha: sha.clone(),
                label: format!("Previous commit (HEAD~1 · {sha})"),
            });
        }
    }

    for candidate in ["main", "master", "develop"] {
        if let Some(sha) = git_rev_parse(repo_root, candidate) {
            if seen.insert(candidate.to_string()) {
                refs.push(GitRefEntry {
                    name: candidate.into(),
                    sha: sha.clone(),
                    label: format!("Branch {candidate} ({sha})"),
                });
            }
        }
    }

    if let Ok(out) = Command::new("git")
        .args(["log", "-n6", "--pretty=format:%h|%s"])
        .current_dir(repo_root)
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines().skip(1) {
                if let Some((sha, subj)) = line.split_once('|') {
                    if seen.insert(sha.to_string()) {
                        let short_subj: String = subj.chars().take(48).collect();
                        refs.push(GitRefEntry {
                            name: sha.to_string(),
                            sha: sha.to_string(),
                            label: format!("{sha} — {short_subj}"),
                        });
                    }
                }
            }
        }
    }

    refs
}

fn git_rev_parse(repo_root: &Path, git_ref: &str) -> Option<String> {
    let clean = git_ref.trim();
    if clean.is_empty() || clean.starts_with('-') {
        return None;
    }
    let out = Command::new("git")
        .args(["rev-parse", "--short", "--verify", "--end-of-options", clean])
        .current_dir(repo_root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn git_show_file(repo_root: &Path, git_ref: &str, rel_path: &str) -> Option<String> {
    // `./` is relative to `repo_root`, which can be a folder inside the git repo
    let spec = format!("{git_ref}:./{rel_path}");
    let out = Command::new("git")
        .args(["show", &spec])
        .current_dir(repo_root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    decode_source(out.stdout)
}

/// Computes an exact structural diff (added/removed edges + cycle delta) between a git ref
/// (`base_ref`) and the current indexed workspace, plus conclusion-first PR walkthrough details.
pub fn generate_pr_walkthrough(
    repo_root: &Path,
    store: &GraphStore,
    base_ref: &str,
) -> Result<PrWalkthroughReport> {
    let Some(base_sha) = git_rev_parse(repo_root, base_ref) else {
        bail!("invalid git ref `{base_ref}`");
    };
    let head_sha = git_rev_parse(repo_root, "HEAD").unwrap_or_else(|| "WORKING_TREE".into());

    // Against the working tree, so uncommitted edits count. With `-z`, git leaves file names as they are.
    let diff_out = Command::new("git")
        .args(["diff", "--relative", "--name-status", "-z", base_ref, "--"])
        .current_dir(repo_root)
        .output()?;
    if !diff_out.status.success() {
        bail!(
            "git diff against `{base_ref}` failed: {}",
            String::from_utf8_lossy(&diff_out.stderr).trim()
        );
    }

    let mut added_files = Vec::new();
    let mut modified_files = Vec::new();
    let mut deleted_files = Vec::new();

    // `M\0path\0`, and `R100\0old\0new\0` for renames and copies
    let listing = String::from_utf8_lossy(&diff_out.stdout);
    let mut fields = listing.split_terminator('\0');
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        let path = path.to_string();
        match status.as_bytes().first() {
            Some(b'A') => added_files.push(path),
            Some(b'D') => deleted_files.push(path),
            Some(b'R') => {
                deleted_files.push(path);
                added_files.extend(fields.next().map(String::from));
            }
            Some(b'C') => added_files.extend(fields.next().map(String::from)),
            _ => modified_files.push(path),
        }
    }

    let mut changed_set: BTreeSet<String> = BTreeSet::new();
    for p in added_files
        .iter()
        .chain(modified_files.iter())
        .chain(deleted_files.iter())
    {
        changed_set.insert(p.clone());
    }
    let changed_files: Vec<String> = changed_set.iter().cloned().collect();

    // The graph as it was at `base_ref`: old versions of changed files, plus everything unchanged
    let current_nodes = store.list_nodes()?;
    let current_edges = store.list_edges()?;
    let current_refs = store.list_file_refs()?;
    let current_cycles = detect_file_cycles(store)?;

    let mut base_store = GraphStore::open_in_memory()?;
    let mut base_nodes: Vec<Node> = current_nodes
        .iter()
        .filter(|n| !changed_set.contains(&n.file_path))
        .cloned()
        .collect();
    let mut base_local_edges = Vec::new();
    let mut base_refs: Vec<_> = current_refs
        .into_iter()
        .filter(|r| !changed_set.contains(&r.file_path))
        .collect();

    for rel in modified_files.iter().chain(deleted_files.iter()) {
        if Language::from_path(Path::new(rel)).is_none() {
            continue;
        }
        let Some(content) = git_show_file(repo_root, base_ref, rel) else {
            continue;
        };
        let Some(lang) = Language::from_path_and_content(Path::new(rel), &content) else {
            continue;
        };
        if let Ok(pf) = parse_source_file(rel, lang, &content, 0) {
            base_refs.extend(parsed_file_to_refs(&pf));
            base_nodes.extend(pf.nodes);
            base_local_edges.extend(pf.local_edges);
        }
    }

    let base_cross_edges = resolve_cross_file_edges_from_refs(&base_nodes, &base_refs);
    base_store.upsert_nodes(&base_nodes)?;
    base_store.upsert_edges(&base_local_edges)?;
    base_store.upsert_edges(&base_cross_edges)?;
    let base_cycles = detect_file_cycles(&base_store)?;

    let edge_key = |src: &str, dst: &str, kind: &str| {
        (src.to_string(), dst.to_string(), kind.to_string())
    };
    let mut base_edge_map = std::collections::BTreeMap::new();
    for e in base_store.list_edges()? {
        if e.kind == EdgeKind::Contains {
            continue;
        }
        base_edge_map.insert(
            edge_key(&e.src_id, &e.dst_id, e.kind.as_str()),
            e.provenance.as_str().to_string(),
        );
    }
    let mut cur_edge_map = std::collections::BTreeMap::new();
    for e in &current_edges {
        if e.kind == EdgeKind::Contains {
            continue;
        }
        if !matches!(
            e.kind,
            EdgeKind::Imports
                | EdgeKind::Calls
                | EdgeKind::Extends
                | EdgeKind::Implements
                | EdgeKind::Uses
                | EdgeKind::Tests
        ) {
            continue;
        }
        cur_edge_map.insert(
            edge_key(&e.src_id, &e.dst_id, e.kind.as_str()),
            e.provenance.as_str().to_string(),
        );
    }

    let mut added_edges = Vec::new();
    for (k, prov) in &cur_edge_map {
        if !base_edge_map.contains_key(k) {
            added_edges.push(SnapshotEdgeRecord {
                src_id: k.0.clone(),
                dst_id: k.1.clone(),
                kind: k.2.clone(),
                provenance: prov.clone(),
            });
        }
    }
    let mut removed_edges = Vec::new();
    for (k, prov) in &base_edge_map {
        if !cur_edge_map.contains_key(k) {
            removed_edges.push(SnapshotEdgeRecord {
                src_id: k.0.clone(),
                dst_id: k.1.clone(),
                kind: k.2.clone(),
                provenance: prov.clone(),
            });
        }
    }

    let base_cycle_set: HashSet<Vec<String>> = base_cycles.iter().cloned().collect();
    let cur_cycle_set: HashSet<Vec<String>> = current_cycles.iter().cloned().collect();
    let new_cycles: Vec<Vec<String>> = current_cycles
        .iter()
        .filter(|c| !base_cycle_set.contains(*c))
        .cloned()
        .collect();
    let resolved_cycles: Vec<Vec<String>> = base_cycles
        .iter()
        .filter(|c| !cur_cycle_set.contains(*c))
        .cloned()
        .collect();

    let touched_symbol_ids: Vec<String> = current_nodes
        .iter()
        .filter(|n| changed_set.contains(&n.file_path))
        .map(|n| n.id.clone())
        .take(80)
        .collect();

    let (
        tests_to_run,
        affected_ui_elements,
        affected_prototypes,
        affected_features,
        related_tickets,
        git_co_change_warnings,
    ) = if !touched_symbol_ids.is_empty() {
        let imp = impact_analysis(store, &touched_symbol_ids, 3)?;
        (
            imp.tests_to_run,
            imp.affected_ui_elements,
            imp.affected_prototypes,
            imp.affected_features,
            imp.related_tickets,
            imp.git_co_change_warnings,
        )
    } else {
        (
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
    };

    let structural_diff = SnapshotDiff {
        base: format!("{base_ref} ({base_sha})"),
        head: head_sha.clone(),
        added_edges,
        removed_edges,
    };

    let markdown = render_pr_walkthrough_markdown(
        base_ref,
        &base_sha,
        &head_sha,
        &changed_files,
        &structural_diff,
        &new_cycles,
        &resolved_cycles,
        &tests_to_run,
        &affected_ui_elements,
        &affected_prototypes,
        &affected_features,
        &related_tickets,
        &git_co_change_warnings,
    );

    Ok(PrWalkthroughReport {
        base_ref: base_ref.to_string(),
        head_ref: head_sha,
        changed_files,
        added_files,
        deleted_files,
        structural_diff,
        current_cycles,
        new_cycles,
        resolved_cycles,
        tests_to_run,
        affected_ui_elements,
        affected_prototypes,
        affected_features,
        related_tickets,
        git_co_change_warnings,
        markdown,
    })
}

/// Converts a git-ref PR walkthrough into `GraphDiffHealth` for `GET /api/git-diff`.
pub fn git_ref_diff_health(
    repo_root: &Path,
    store: &GraphStore,
    base_ref: &str,
) -> Result<(GraphDiffHealth, PrWalkthroughReport)> {
    let wt = generate_pr_walkthrough(repo_root, store, base_ref)?;
    let health = GraphDiffHealth {
        diff: wt.structural_diff.clone(),
        circular_dependencies: wt.current_cycles.clone(),
    };
    Ok((health, wt))
}

#[allow(clippy::too_many_arguments)]
fn render_pr_walkthrough_markdown(
    base_ref: &str,
    base_sha: &str,
    head_sha: &str,
    changed_files: &[String],
    diff: &SnapshotDiff,
    new_cycles: &[Vec<String>],
    resolved_cycles: &[Vec<String>],
    tests_to_run: &[ImpactEntry],
    ui_els: &[ProductRef],
    protos: &[ProductRef],
    features: &[ProductRef],
    tickets: &[ProductRef],
    co_changes: &[CoChangeWarning],
) -> String {
    let mut md = String::new();
    md.push_str(&format!(
        "## CodeGraph PR Architecture Walkthrough (`{base_ref}` `{base_sha}` → `{head_sha}`)\n\n"
    ));
    md.push_str(&format!(
        "- **Changed files**: {}\n- **Structural edges**: +{} added, −{} removed\n- **Cycle delta**: +{} new, −{} resolved\n- **Impacted tests**: {}\n",
        changed_files.len(),
        diff.added_edges.len(),
        diff.removed_edges.len(),
        new_cycles.len(),
        resolved_cycles.len(),
        tests_to_run.len()
    ));

    if !new_cycles.is_empty() {
        md.push_str("\n### ⚠️ New Circular Dependencies\n");
        for cyc in new_cycles {
            md.push_str(&format!("- `{}`\n", cyc.join(" -> ")));
        }
    }
    if !resolved_cycles.is_empty() {
        md.push_str("\n### ✅ Resolved Circular Dependencies\n");
        for cyc in resolved_cycles {
            md.push_str(&format!("- `{}`\n", cyc.join(" -> ")));
        }
    }
    if !tests_to_run.is_empty() {
        md.push_str("\n### 🧪 Recommended Tests to Run\n");
        for t in tests_to_run.iter().take(15) {
            md.push_str(&format!("- `{}` (`{}`)\n", t.name, t.location));
        }
    }
    if !features.is_empty() || !ui_els.is_empty() || !protos.is_empty() || !tickets.is_empty() {
        md.push_str("\n### 🎨 Impacted Product, UI, Prototypes & Tickets\n");
        for f in features {
            md.push_str(&format!("- **Feature**: {}\n", f.name));
        }
        for u in ui_els {
            md.push_str(&format!("- **UI**: {}\n", u.name));
        }
        for p in protos {
            md.push_str(&format!("- **Prototype** ({}): {} {}\n", p.provider, p.name, p.url));
        }
        for t in tickets {
            md.push_str(&format!("- **Ticket**: {} {}\n", t.name, t.status));
        }
    }
    if !co_changes.is_empty() {
        md.push_str("\n### 🔀 Git Co-Change Warnings\n");
        for w in co_changes.iter().take(10) {
            md.push_str(&format!(
                "- `{}` frequently changes with `{}` (confidence {:.2})\n",
                w.source_file, w.coupled_file, w.confidence
            ));
        }
    }
    md
}

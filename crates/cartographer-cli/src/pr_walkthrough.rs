//! What a branch changes in the graph, compared with the commit where it began.

use crate::tool_schemas::IMPACT_DEPTH;
use anyhow::{bail, Result};
use cartographer_graph::{
    by_file, detect_file_cycles, impact_analysis, markdown_code, markdown_text, AnswerReason, AnswerStatus,
    CoChangeWarning, ImpactEntry, ImpactReport, ProductRef,
};
use cartographer_parser::{
    decode_source, git_text, lang::Language, parse_source_file, resolve::parsed_file_to_refs,
    resolve::resolve_cross_file_refs, resolve_commit, run_git,
};
use cartographer_store::{EdgeKind, GraphStore, SnapshotDiff, SnapshotEdgeRecord};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitRefEntry {
    pub name: String,
    pub sha: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PrWalkthroughReport {
    pub base_ref: String,
    /// Where HEAD left `base_ref`. Everything is compared from here.
    pub merge_base_sha: String,
    pub base_tip_sha: String,
    /// `base_ref` has commits that HEAD does not have. They are not part of this report.
    pub base_moved: bool,
    pub head_ref: String,
    pub status: AnswerStatus,
    /// Why the status is `partial`
    pub reasons: Vec<AnswerReason>,
    pub changed_files: Vec<String>,
    pub added_files: Vec<String>,
    pub deleted_files: Vec<String>,
    pub structural_diff: SnapshotDiff,
    pub current_cycles: Vec<Vec<String>>,
    pub new_cycles: Vec<Vec<String>>,
    pub resolved_cycles: Vec<Vec<String>>,
    #[serde(serialize_with = "by_file")]
    pub tests_to_run: Vec<ImpactEntry>,
    /// Set whenever `tests_to_run` is empty
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_tests_reason: Option<AnswerReason>,
    pub affected_ui_elements: Vec<ProductRef>,
    pub affected_prototypes: Vec<ProductRef>,
    pub affected_features: Vec<ProductRef>,
    pub related_tickets: Vec<ProductRef>,
    pub git_co_change_warnings: Vec<CoChangeWarning>,
    pub markdown: String,
}

/// Git refs to compare with: `HEAD~1`, the usual main branches and recent commits.
pub fn list_git_refs(repo_root: &Path) -> Vec<GitRefEntry> {
    let entry = |name: &str, sha: &str, label: String| GitRefEntry { name: name.into(), sha: sha.into(), label };
    let previous = resolve_commit(repo_root, "HEAD~1")
        .map(|sha| entry("HEAD~1", &sha, format!("Previous commit (HEAD~1 · {sha})")));
    let branches = ["main", "master", "develop"].into_iter().filter_map(|name| {
        resolve_commit(repo_root, name).map(|sha| entry(name, &sha, format!("Branch {name} ({sha})")))
    });
    // The first one is HEAD
    let log = git_text(repo_root, &["log", "-n6", "--pretty=format:%h|%s"]).unwrap_or_default();
    let commits = log.lines().skip(1).filter_map(|line| line.split_once('|')).map(|(sha, subject)| {
        let subject: String = subject.chars().take(48).collect();
        entry(sha, sha, format!("{sha} — {subject}"))
    });
    previous.into_iter().chain(branches).chain(commits).collect()
}

/// The commit where HEAD left `base_ref`.
fn git_merge_base(repo_root: &Path, base_ref: &str, base_sha: &str) -> Result<String> {
    let common = git_text(repo_root, &["merge-base", base_sha, "HEAD"]);
    if let Some(sha) = common.and_then(|sha| resolve_commit(repo_root, &sha)) {
        return Ok(sha);
    }
    if git_text(repo_root, &["rev-parse", "--is-shallow-repository"]).is_some_and(|answer| answer.trim() == "true") {
        bail!("this shallow clone does not reach the commit where HEAD left `{base_ref}`; run `git fetch --unshallow` (or check out with full history in CI)");
    }
    bail!("`{base_ref}` and HEAD share no history, so there is no point to compare from")
}

fn git_show_file(repo_root: &Path, git_ref: &str, rel_path: &str) -> Option<Vec<u8>> {
    // `./` is relative to `repo_root`, which can be a folder inside the git repo
    let spec = format!("{git_ref}:./{rel_path}");
    let out = run_git(repo_root, &["show", "--no-textconv", &spec]).ok()?;
    out.status.success().then_some(out.stdout)
}

/// Source files git does not track yet. `git diff` leaves them out without a word.
fn untracked_sources(repo_root: &Path) -> usize {
    git_text(repo_root, &["ls-files", "--others", "--exclude-standard", "-z"])
        .map_or(0, |list| {
            list.split_terminator('\0').filter(|p| Language::from_path(Path::new(p)).is_some()).count()
        })
}

#[derive(Default)]
struct ChangedFiles {
    added: Vec<String>,
    modified: Vec<String>,
    deleted: Vec<String>,
}

impl ChangedFiles {
    /// Against the working tree, so uncommitted edits count.
    fn since(repo_root: &Path, commit: &str) -> Result<Self> {
        // With `-z`, git leaves file names as they are
        let out = run_git(repo_root, &["diff", "--relative", "--name-status", "-z", commit, "--"])?;
        if !out.status.success() {
            bail!("git diff against `{commit}` failed: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        let mut files = Self::default();
        // `M\0path\0`, and `R100\0old\0new\0` for renames and copies
        let listing = String::from_utf8_lossy(&out.stdout);
        let mut fields = listing.split_terminator('\0').map(String::from);
        while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
            match status.as_bytes().first() {
                Some(b'A') => files.added.push(path),
                Some(b'D') => files.deleted.push(path),
                Some(b'R') => {
                    files.deleted.push(path);
                    files.added.extend(fields.next());
                }
                Some(b'C') => files.added.extend(fields.next()),
                _ => files.modified.push(path),
            }
        }
        Ok(files)
    }

    fn all(&self) -> BTreeSet<String> {
        self.added.iter().chain(&self.modified).chain(&self.deleted).cloned().collect()
    }
}

/// The graph as it was at `commit`: old versions of changed files, plus everything unchanged. Also returns the
/// files whose old version could not be read.
fn graph_at<'a>(
    repo_root: &Path,
    store: &GraphStore,
    commit: &str,
    files: &'a ChangedFiles,
    changed: &BTreeSet<String>,
) -> Result<(GraphStore, Vec<&'a str>)> {
    let mut nodes = store.list_nodes()?;
    nodes.retain(|node| !changed.contains(&node.file_path));
    let mut refs = store.list_file_refs()?;
    refs.retain(|r| !changed.contains(&r.file_path));
    let mut edges = Vec::new();
    let mut unread = Vec::new();
    for path in files.modified.iter().chain(&files.deleted) {
        if Language::from_path(Path::new(path)).is_none() {
            continue;
        }
        let Some(bytes) = git_show_file(repo_root, commit, path) else {
            unread.push(path.as_str());
            continue;
        };
        // The index skips binaries and unknown languages too
        let Some(text) = decode_source(bytes) else { continue };
        let Some(lang) = Language::from_path_and_content(Path::new(path), &text) else { continue };
        match parse_source_file(path, lang, &text, 0) {
            Ok(file) => {
                refs.extend(parsed_file_to_refs(&file));
                nodes.extend(file.nodes);
                edges.extend(file.local_edges);
            }
            Err(_) => unread.push(path.as_str()),
        }
    }
    let mut old = GraphStore::open_in_memory()?;
    old.upsert_nodes(&nodes)?;
    old.upsert_edges(&edges)?;
    old.upsert_edges(&resolve_cross_file_refs(&nodes, &refs).edges)?;
    Ok((old, unread))
}

/// The links between symbols by source, target and kind. Without what enrichment adds, such as `USES`, because the
/// graph of an old commit has none and it would count as new in every report.
fn code_links(store: &GraphStore) -> Result<BTreeMap<(String, String, String), SnapshotEdgeRecord>> {
    let is_code = |kind: &EdgeKind| {
        matches!(kind, EdgeKind::Imports | EdgeKind::Calls | EdgeKind::Extends | EdgeKind::Implements | EdgeKind::Tests)
    };
    let edges = store.list_edges()?.into_iter().filter(|e| is_code(&e.kind));
    Ok(edges
        .map(|e| {
            let kind = e.kind.as_str().to_string();
            let key = (e.src_id.clone(), e.dst_id.clone(), kind.clone());
            (key, SnapshotEdgeRecord { src_id: e.src_id, dst_id: e.dst_id, kind, provenance: e.provenance.as_str().to_string() })
        })
        .collect())
}

/// What `items` has and `others` lacks
fn without<T: Clone + PartialEq>(items: &[T], others: &[T]) -> Vec<T> {
    items.iter().filter(|item| !others.contains(item)).cloned().collect()
}

/// Compares the indexed workspace with the commit where HEAD left `base_ref`: files, links, cycles, and what the
/// changes affect.
pub fn generate_pr_walkthrough(repo_root: &Path, store: &GraphStore, base_ref: &str) -> Result<PrWalkthroughReport> {
    let Some(base_tip_sha) = resolve_commit(repo_root, base_ref) else {
        bail!("invalid git ref `{base_ref}`");
    };
    let merge_base_sha = git_merge_base(repo_root, base_ref, &base_tip_sha)?;
    let head_sha = resolve_commit(repo_root, "HEAD").unwrap_or_else(|| "WORKING_TREE".into());

    let files = ChangedFiles::since(repo_root, &merge_base_sha)?;
    let changed = files.all();
    let (base, unread_base_files) = graph_at(repo_root, store, &merge_base_sha, &files, &changed)?;

    let (mut added, mut removed) = (code_links(store)?, code_links(&base)?);
    added.retain(|link, _| removed.remove(link).is_none());
    let (current_cycles, base_cycles) = (detect_file_cycles(store)?, detect_file_cycles(&base)?);

    let touched_symbol_ids: Vec<String> =
        store.list_nodes()?.into_iter().filter(|n| changed.contains(&n.file_path)).map(|n| n.id).collect();

    let impact = if touched_symbol_ids.is_empty() {
        ImpactReport {
            no_tests_reason: Some(AnswerReason::new(
                "no_indexed_symbols_changed",
                "The current versions of the changed files hold no indexed symbols.",
            )),
            ..Default::default()
        }
    } else {
        impact_analysis(store, &touched_symbol_ids, IMPACT_DEPTH, None)?
    };

    let mut reasons = impact.reasons;
    if !unread_base_files.is_empty() {
        reasons.push(AnswerReason::new(
            "base_files_unread",
            format!(
                "The old version of these files could not be read, so their links count as added: {}.",
                unread_base_files.join(", ")
            ),
        ));
    }
    let untracked = untracked_sources(repo_root);
    if untracked > 0 {
        reasons.push(AnswerReason::new(
            "untracked_files_not_compared",
            format!("{untracked} source files are not tracked by git. Run `git add` to include them."),
        ));
    }

    let mut report = PrWalkthroughReport {
        base_ref: base_ref.to_string(),
        base_moved: base_tip_sha != merge_base_sha,
        structural_diff: SnapshotDiff {
            base: format!("{base_ref} ({merge_base_sha})"),
            head: head_sha.clone(),
            added_edges: added.into_values().collect(),
            removed_edges: removed.into_values().collect(),
        },
        merge_base_sha,
        base_tip_sha,
        head_ref: head_sha,
        status: AnswerStatus::from_reasons(&reasons),
        reasons,
        changed_files: changed.into_iter().collect(),
        added_files: files.added,
        deleted_files: files.deleted,
        new_cycles: without(&current_cycles, &base_cycles),
        resolved_cycles: without(&base_cycles, &current_cycles),
        current_cycles,
        tests_to_run: impact.tests_to_run,
        no_tests_reason: impact.no_tests_reason,
        affected_ui_elements: impact.affected_ui_elements,
        affected_prototypes: impact.affected_prototypes,
        affected_features: impact.affected_features,
        related_tickets: impact.related_tickets,
        git_co_change_warnings: impact.git_co_change_warnings,
        markdown: String::new(),
    };
    report.markdown = render_pr_walkthrough_markdown(&report);
    Ok(report)
}

fn render_pr_walkthrough_markdown(r: &PrWalkthroughReport) -> String {
    let mut md = format!(
        "## The Cartographer PR Architecture Walkthrough ({} `{}` → `{}`)\n\n",
        markdown_code(&r.base_ref), r.merge_base_sha, r.head_ref
    );
    if r.base_moved {
        md.push_str(&format!(
            "- **Compared from**: `{}`, where this branch left {base}. Newer commits on {base} (now at `{}`) are not included.\n",
            r.merge_base_sha,
            r.base_tip_sha,
            base = markdown_code(&r.base_ref)
        ));
    }
    md.push_str(&format!(
        "- **Changed files**: {}\n- **Structural edges**: +{} added, −{} removed\n- **Cycle delta**: +{} new, −{} resolved\n- **Impacted tests**: {}\n",
        r.changed_files.len(),
        r.structural_diff.added_edges.len(),
        r.structural_diff.removed_edges.len(),
        r.new_cycles.len(),
        r.resolved_cycles.len(),
        r.tests_to_run.len()
    ));
    if let Some(reason) = &r.no_tests_reason {
        md.push_str(&format!("  - {}\n", markdown_text(&reason.message)));
    }
    if !r.reasons.is_empty() {
        md.push_str("- **Partial analysis**:\n");
        for reason in &r.reasons {
            md.push_str(&format!("  - {}\n", markdown_text(&reason.message)));
        }
    }

    for (title, cycles) in [("⚠️ New", &r.new_cycles), ("✅ Resolved", &r.resolved_cycles)] {
        if !cycles.is_empty() {
            md.push_str(&format!("\n### {title} Circular Dependencies\n"));
            push_items(&mut md, cycles, usize::MAX, |cycle| markdown_code(&cycle.join(" -> ")));
        }
    }
    if !r.tests_to_run.is_empty() {
        md.push_str("\n### 🧪 Recommended Tests to Run\n");
        push_items(&mut md, &r.tests_to_run, 15, |t| {
            let at = format!("{}:{}", t.symbol.file, t.symbol.line);
            format!("{} ({})", markdown_code(&t.symbol.name), markdown_code(&at))
        });
    }
    if !r.affected_features.is_empty()
        || !r.affected_ui_elements.is_empty()
        || !r.affected_prototypes.is_empty()
        || !r.related_tickets.is_empty()
    {
        md.push_str("\n### 🎨 Impacted Product, UI, Prototypes & Tickets\n");
        push_items(&mut md, &r.affected_features, usize::MAX, |f| format!("**Feature**: {}", markdown_text(&f.name)));
        push_items(&mut md, &r.affected_ui_elements, usize::MAX, |u| format!("**UI**: {}", markdown_text(&u.name)));
        push_items(&mut md, &r.affected_prototypes, usize::MAX, |p| {
            let [provider, name, url] = [&p.provider, &p.name, &p.url].map(|text| markdown_text(text));
            format!("**Prototype** ({provider}): {name} {url}")
        });
        push_items(&mut md, &r.related_tickets, usize::MAX, |t| {
            format!("**Ticket**: {} {}", markdown_text(&t.name), markdown_text(&t.status))
        });
    }
    if !r.git_co_change_warnings.is_empty() {
        md.push_str("\n### 🔀 Git Co-Change Warnings\n");
        push_items(&mut md, &r.git_co_change_warnings, 10, |w| {
            format!(
                "{} frequently changes with {} (confidence {:.2})",
                markdown_code(&w.source_file),
                markdown_code(&w.coupled_file),
                w.confidence
            )
        });
    }
    md
}

/// Lists the first `max` items and says how many are left.
fn push_items<T>(md: &mut String, items: &[T], max: usize, line: impl Fn(&T) -> String) {
    for item in items.iter().take(max) {
        md.push_str(&format!("- {}\n", line(item).trim_end()));
    }
    if items.len() > max {
        md.push_str(&format!("- …and {} more in the JSON report\n", items.len() - max));
    }
}

//! Runs git, and reads from its history which files change often or together.

use crate::extract::file_node_id;
use crate::tickets::tickets_of_commits;
use anyhow::Result;
use cartographer_store::{Edge, EdgeKind, GraphStore, Provenance};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::{Command, Output};

/// A commit with more files, such as a reformatting, says nothing about which of them belong together.
const MAX_FILES_OF_COMMIT: usize = 25;
const MIN_COMMON_COMMITS: usize = 2;
/// Of the commits with either file, the part that has both
const MIN_COMMON_SHARE: f64 = 0.25;

/// What a user or a system can set that would change the output of the commands used here
const GIT_SETTINGS: [&str; 21] = [
    "color.ui=false",
    "color.diff=false",
    "core.abbrev=auto",
    "core.attributesFile=/dev/null",
    "core.excludesFile=/dev/null",
    "core.quotepath=false",
    "diff.algorithm=myers",
    "diff.dstPrefix=b/",
    "diff.ignoreSubmodules=untracked",
    "diff.indentHeuristic=true",
    "diff.interHunkContext=0",
    "diff.mnemonicPrefix=false",
    "diff.noprefix=false",
    "diff.orderFile=/dev/null",
    "diff.renames=true",
    "diff.renameLimit=1000",
    "diff.srcPrefix=a/",
    "diff.submodule=short",
    "i18n.logOutputEncoding=UTF-8",
    "log.showRoot=true",
    "log.showSignature=false",
];

/// Variables that say how git runs and what it trusts. All others that start with `GIT_` can name another
/// repository, index or diff program, as in a git hook, and are not passed on. `GIT_SETTINGS` outranks the
/// settings that come from `GIT_CONFIG…`.
const KEPT_GIT_VARIABLES: [&str; 7] = [
    "GIT_ASKPASS",
    "GIT_CONFIG",
    "GIT_DISCOVERY_ACROSS_FILESYSTEM",
    "GIT_EXEC_PATH",
    "GIT_SSH",
    "GIT_SSL",
    "GIT_TERMINAL_PROMPT",
];

/// Runs git in `dir`. The output is the same whatever the settings, the environment and the language of the
/// user are.
pub fn run_git(dir: &Path, args: &[&str]) -> std::io::Result<Output> {
    let mut git = Command::new("git");
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        if text.starts_with("GIT_") && !KEPT_GIT_VARIABLES.iter().any(|kept| text.starts_with(kept)) {
            git.env_remove(&name);
        }
    }
    git.arg("--no-pager")
        .args(GIT_SETTINGS.iter().flat_map(|setting| ["-c", setting]))
        .args(args)
        .current_dir(dir)
        .env("LC_ALL", "C")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .output()
}

/// The text that git prints, or `None` if it fails.
pub fn git_text(dir: &Path, args: &[&str]) -> Option<String> {
    let out = run_git(dir, args).ok().filter(|out| out.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Whether git knows one of these paths, so that its history can say something about them.
pub(crate) fn is_any_tracked(repo_root: &Path, paths: &[&str]) -> bool {
    git_text(repo_root, &["ls-files", "-z"]).is_some_and(|list| {
        let tracked: HashSet<&str> = list.split_terminator('\0').collect();
        paths.iter().any(|path| tracked.contains(path))
    })
}

pub fn current_git_head(repo_root: &Path) -> String {
    git_text(repo_root, &["rev-parse", "--short", "HEAD"])
        .map_or_else(|| "NO_GIT".to_string(), |sha| sha.trim().to_string())
}

/// The short hash of an existing commit, from a hash, a branch or an expression like `HEAD~1`.
pub fn resolve_commit(repo_root: &Path, git_ref: &str) -> Option<String> {
    let clean = git_ref.trim();
    if clean.is_empty() || clean.starts_with('-') {
        return None;
    }
    let commit = format!("{clean}^{{commit}}");
    let sha = git_text(repo_root, &["rev-parse", "--short", "--verify", "--end-of-options", &commit])?;
    Some(sha.trim().to_string()).filter(|sha| !sha.is_empty())
}

/// Mines the last `max_commits` for file churn, modification times and `CO_CHANGES_WITH` edges, and the last
/// `diff_hunk_commits` for the tickets of the files and symbols that they touch (`TRACKED_BY`). Returns how many
/// `CO_CHANGES_WITH` edges there are.
pub(crate) fn mine_git_signals(
    repo_root: &Path,
    store: &mut GraphStore,
    max_commits: usize,
    diff_hunk_commits: usize,
) -> Result<usize> {
    let known_files: HashSet<String> = store.list_files()?.into_iter().map(|f| f.path).collect();
    let count = format!("-n{max_commits}");
    let args = ["log", &count, "--relative", "--name-only", "-z", "--pretty=format:%x00%ct"];
    let Some(log) = git_text(repo_root, &args).filter(|_| !known_files.is_empty()) else { return Ok(0) };
    let commits = files_by_commit(&log, &known_files);

    // How many commits have a file, and the time of the last one
    let mut churn: HashMap<&str, (i64, i64)> = HashMap::new();
    for (time, files) in &commits {
        for file in files {
            let (count, last) = churn.entry(file).or_default();
            *count += 1;
            *last = (*last).max(*time);
        }
    }
    for (path, (count, last)) in &churn {
        store.update_file_git_metrics(path, *count, *last)?;
    }

    let mut edges = co_changes(&commits, &churn);
    let co_change_edges = edges.len();
    if diff_hunk_commits > 0 {
        let (tickets, links) = tickets_of_commits(repo_root, store, &known_files, diff_hunk_commits)?;
        store.upsert_nodes(&tickets)?;
        edges.extend(links);
    }
    store.replace_edges_by_provenance(&Provenance::GitObserved, &edges)?;
    Ok(co_change_edges)
}

/// Edges in both directions between files that often change in the same commit.
fn co_changes(commits: &[(i64, Vec<&str>)], churn: &HashMap<&str, (i64, i64)>) -> Vec<Edge> {
    let mut common_commits: HashMap<(&str, &str), usize> = HashMap::new();
    for (_, files) in commits.iter().filter(|(_, files)| files.len() <= MAX_FILES_OF_COMMIT) {
        for (i, a) in files.iter().enumerate() {
            for b in &files[i + 1..] {
                *common_commits.entry((a, b)).or_default() += 1;
            }
        }
    }
    let mut edges = Vec::new();
    for ((a, b), common) in common_commits.into_iter().filter(|(_, common)| *common >= MIN_COMMON_COMMITS) {
        let share = common as f64 / (churn[a].0 + churn[b].0 - common as i64) as f64;
        if share < MIN_COMMON_SHARE {
            continue;
        }
        let metadata = serde_json::json!({ "co_commits": common, "jaccard": (share * 100.0).round() / 100.0 }).to_string();
        for (from, to) in [(a, b), (b, a)] {
            let (from, to) = (file_node_id(from), file_node_id(to));
            let edge = Edge::new(from, to, EdgeKind::CoChangesWith, Provenance::GitObserved, share, 0);
            edges.push(Edge { metadata_json: metadata.clone(), ..edge });
        }
    }
    edges
}

/// The time and the sorted known files of each commit that changed one, from
/// `git log -z --name-only --pretty=format:%x00%ct`.
fn files_by_commit<'a>(log: &'a str, known: &HashSet<String>) -> Vec<(i64, Vec<&'a str>)> {
    let mut commits: Vec<(i64, Vec<&str>)> = Vec::new();
    let mut is_start = false;
    for field in log.split('\0') {
        let mut path = field;
        // No path is empty, so an empty field can only stand before a commit
        if is_start && !field.is_empty() {
            let (time, first) = field.split_once('\n').unwrap_or((field, ""));
            commits.push((time.parse().unwrap_or(0), Vec::new()));
            path = first;
        }
        is_start = field.is_empty();
        if let Some((_, files)) = commits.last_mut().filter(|_| known.contains(path)) {
            files.push(path);
        }
    }
    commits.retain(|(_, files)| !files.is_empty());
    for (_, files) in &mut commits {
        files.sort();
        files.dedup();
    }
    commits
}

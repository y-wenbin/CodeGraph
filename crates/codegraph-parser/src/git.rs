use crate::source::read_source;
use crate::extract::file_node_id;
use crate::literals::SourceText;
use anyhow::Result;
use codegraph_store::{Edge, EdgeKind, GraphStore, Node, NodeKind, Provenance};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;

/// Starts the qualified name of a ticket that only comments mention.
const INLINE_TICKET: &str = "ticket::inline::";

#[derive(Debug, Clone, Default)]
pub struct GitSignalsReport {
    pub git_head: String,
    pub commits_scanned: usize,
    pub co_change_edges: usize,
    pub files_with_churn: usize,
    pub tickets_mined: usize,
    pub ticket_symbol_links: usize,
}

pub fn current_git_head(repo_root: &Path) -> String {
    let out = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(repo_root)
        .output();
    match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => "NO_GIT".to_string(),
    }
}

/// Mines local `git log` for file churn, last-modified timestamps, `CO_CHANGES_WITH` edges,
/// and Files + Diff-Hunk Symbol `TRACKED_BY` ticket attribution.
pub fn mine_git_signals(
    repo_root: &Path,
    store: &mut GraphStore,
    max_commits: usize,
) -> Result<GitSignalsReport> {
    mine_git_signals_with_hunk_limit(repo_root, store, max_commits, max_commits.min(200))
}

/// Same as `mine_git_signals`, allowing callers to specify `diff_hunk_commits` from config.
pub fn mine_git_signals_with_hunk_limit(
    repo_root: &Path,
    store: &mut GraphStore,
    max_commits: usize,
    diff_hunk_commits: usize,
) -> Result<GitSignalsReport> {
    let git_head = current_git_head(repo_root);
    if git_head == "NO_GIT" {
        return Ok(GitSignalsReport {
            git_head,
            ..Default::default()
        });
    }

    let tracked_files: HashSet<String> = store
        .list_files()?
        .into_iter()
        .map(|f| f.path)
        .collect();

    if tracked_files.is_empty() {
        return Ok(GitSignalsReport {
            git_head,
            ..Default::default()
        });
    }

    let output = Command::new("git")
        .args([
            "-c",
            "core.quotepath=false",
            "log",
            &format!("-n{max_commits}"),
            "--relative",
            "--name-only",
            "--pretty=format:__COMMIT__|%ct",
        ])
        .current_dir(repo_root)
        .output();

    let Ok(out) = output else {
        return Ok(GitSignalsReport {
            git_head,
            ..Default::default()
        });
    };
    if !out.status.success() {
        return Ok(GitSignalsReport {
            git_head,
            ..Default::default()
        });
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut commits: Vec<(i64, Vec<String>)> = Vec::new();
    let mut cur_ts: i64 = 0;
    let mut cur_files: Vec<String> = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("__COMMIT__|") {
            if !cur_files.is_empty() {
                commits.push((cur_ts, std::mem::take(&mut cur_files)));
            }
            cur_ts = rest.parse::<i64>().unwrap_or(0);
        } else if !trimmed.is_empty() && tracked_files.contains(trimmed) {
            cur_files.push(trimmed.to_string());
        }
    }
    if !cur_files.is_empty() {
        commits.push((cur_ts, cur_files));
    }

    let mut churn: HashMap<String, i64> = HashMap::new();
    let mut last_ts: HashMap<String, i64> = HashMap::new();
    let mut pair_counts: HashMap<(String, String), usize> = HashMap::new();

    for (ts, mut files) in commits.iter().cloned() {
        files.sort();
        files.dedup();
        for f in &files {
            *churn.entry(f.clone()).or_insert(0) += 1;
            let entry = last_ts.entry(f.clone()).or_insert(0);
            if ts > *entry {
                *entry = ts;
            }
        }
        if files.len() >= 2 && files.len() <= 25 {
            for i in 0..files.len() {
                for j in (i + 1)..files.len() {
                    *pair_counts
                        .entry((files[i].clone(), files[j].clone()))
                        .or_insert(0) += 1;
                }
            }
        }
    }

    for (path, count) in &churn {
        let ts = last_ts.get(path).copied().unwrap_or(0);
        store.update_file_git_metrics(path, *count, ts)?;
    }

    let mut edges = Vec::new();
    for ((a, b), co_count) in pair_counts {
        if co_count < 2 {
            continue;
        }
        let ca = churn.get(&a).copied().unwrap_or(1) as f64;
        let cb = churn.get(&b).copied().unwrap_or(1) as f64;
        let jaccard = (co_count as f64) / (ca + cb - co_count as f64).max(1.0);
        if jaccard >= 0.25 {
            let meta = serde_json::json!({
                "co_commits": co_count,
                "jaccard": (jaccard * 100.0).round() / 100.0
            })
            .to_string();
            let mut e1 = Edge::new(
                file_node_id(&a),
                file_node_id(&b),
                EdgeKind::CoChangesWith,
                Provenance::GitObserved,
                jaccard.clamp(0.25, 1.0),
                0,
            );
            e1.metadata_json = meta.clone();
            let mut e2 = Edge::new(
                file_node_id(&b),
                file_node_id(&a),
                EdgeKind::CoChangesWith,
                Provenance::GitObserved,
                jaccard.clamp(0.25, 1.0),
                0,
            );
            e2.metadata_json = meta;
            edges.push(e1);
            edges.push(e2);
        }
    }

    let co_change_edges = edges.len();

    // Mine Files + Diff-Hunk Symbols -> Ticket (`TRACKED_BY`) from recent commits
    let (ticket_nodes, ticket_edges, sym_links) = if diff_hunk_commits > 0 {
        mine_diff_hunk_tickets(repo_root, store, &tracked_files, diff_hunk_commits)?
    } else {
        (Vec::new(), Vec::new(), 0)
    };
    let tickets_mined = ticket_nodes.len();
    edges.extend(ticket_edges);

    if !ticket_nodes.is_empty() {
        store.upsert_nodes(&ticket_nodes)?;
    }
    store.replace_edges_by_provenance(&Provenance::GitObserved, &edges)?;

    Ok(GitSignalsReport {
        git_head,
        commits_scanned: commits.len(),
        co_change_edges,
        files_with_churn: churn.len(),
        tickets_mined,
        ticket_symbol_links: sym_links,
    })
}

/// Uses `git log -p --unified=0` to link tickets mentioned in commit messages to BOTH
/// touched files AND the exact functions/classes/methods overlapping each diff hunk.
fn mine_diff_hunk_tickets(
    repo_root: &Path,
    store: &GraphStore,
    tracked_files: &HashSet<String>,
    max_commits: usize,
) -> Result<(Vec<Node>, Vec<Edge>, usize)> {
    let output = Command::new("git")
        .args([
            "-c",
            "core.quotepath=false",
            "log",
            &format!("-n{max_commits}"),
            "--relative",
            "-p",
            "--unified=0",
            "--no-color",
            "--pretty=format:__COMMIT__|%h|%ct|%s",
        ])
        .current_dir(repo_root)
        .output();

    let Ok(out) = output else {
        return Ok((Vec::new(), Vec::new(), 0));
    };
    if !out.status.success() {
        return Ok((Vec::new(), Vec::new(), 0));
    }

    let all_nodes = store.list_nodes()?;
    let mut existing_tickets: HashMap<String, Node> = HashMap::new();
    let mut syms_by_file: HashMap<String, Vec<Node>> = HashMap::new();
    for n in all_nodes {
        if n.kind == NodeKind::Ticket {
            existing_tickets.insert(n.id.clone(), n);
        } else if n.kind.is_code_symbol() {
            syms_by_file.entry(n.file_path.clone()).or_default().push(n);
        }
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut ticket_nodes: HashMap<String, Node> = HashMap::new();
    let mut ticket_edges: Vec<Edge> = Vec::new();
    let mut seen_edge_keys: HashSet<(String, String)> = HashSet::new();
    let mut sym_links = 0usize;

    let mut cur_sha = String::new();
    let mut cur_tickets: Vec<String> = Vec::new();
    let mut cur_file: Option<String> = None;

    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("__COMMIT__|") {
            let mut parts = rest.splitn(3, '|');
            cur_sha = parts.next().unwrap_or("").to_string();
            let cur_ts: i64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            let cur_subject = parts.next().unwrap_or("").to_string();
            cur_tickets = extract_ticket_keys(&cur_subject);
            cur_file = None;

            for tk in &cur_tickets {
                let tid = format!("ticket::{tk}");
                // A synced ticket has more details than a commit message
                if let Some(existing) = existing_tickets.get(&tid) {
                    ticket_nodes.entry(tid).or_insert_with(|| existing.clone());
                } else {
                    ticket_nodes.entry(tid.clone()).or_insert_with(|| {
                        let mut n = Node::new(
                            tid,
                            NodeKind::Ticket,
                            tk.clone(),
                            format!("ticket::git::{tk}"),
                            ".git",
                            0,
                            0,
                        );
                        n.docstring = cur_subject.clone();
                        n.metrics_json = serde_json::json!({
                            "provider": "git_commit",
                            "latest_sha": cur_sha,
                            "latest_ts": cur_ts
                        })
                        .to_string();
                        n
                    });
                }
            }
            continue;
        }

        if cur_tickets.is_empty() {
            continue;
        }

        if let Some(rel) = line.strip_prefix("+++ b/") {
            let rel_s = rel.trim().to_string();
            if tracked_files.contains(&rel_s) {
                for tk in &cur_tickets {
                    let tid = format!("ticket::{tk}");
                    let fid = file_node_id(&rel_s);
                    if seen_edge_keys.insert((fid.clone(), tid.clone())) {
                        let mut e = Edge::new(
                            fid,
                            tid,
                            EdgeKind::TrackedBy,
                            Provenance::GitObserved,
                            0.90,
                            0,
                        );
                        e.metadata_json = serde_json::json!({
                            "commit": cur_sha,
                            "granularity": "file"
                        })
                        .to_string();
                        ticket_edges.push(e);
                    }
                }
                cur_file = Some(rel_s);
            } else {
                cur_file = None;
            }
            continue;
        }

        if let (Some(ref fpath), Some((hunk_start, hunk_end))) =
            (&cur_file, parse_unified_hunk_new_range(line))
        {
            if let Some(syms) = syms_by_file.get(fpath) {
                for sym in syms {
                    if sym.start_line <= hunk_end && sym.end_line >= hunk_start {
                        for tk in &cur_tickets {
                            let tid = format!("ticket::{tk}");
                            if seen_edge_keys.insert((sym.id.clone(), tid.clone())) {
                                let mut e = Edge::new(
                                    sym.id.clone(),
                                    tid,
                                    EdgeKind::TrackedBy,
                                    Provenance::GitObserved,
                                    0.95,
                                    hunk_start,
                                );
                                e.metadata_json = serde_json::json!({
                                    "commit": cur_sha,
                                    "granularity": "diff_hunk",
                                    "hunk": [hunk_start, hunk_end]
                                })
                                .to_string();
                                ticket_edges.push(e);
                                sym_links += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    Ok((ticket_nodes.into_values().collect(), ticket_edges, sym_links))
}

/// Scans dirty source files (`enriched_hash != content_hash`) for inline ticket comments
/// (`TODO(ENG-142)`, `@ticket LARK-88`, `Fixes #19`).
pub fn mine_inline_ticket_tags(repo_root: &Path, store: &mut GraphStore) -> Result<usize> {
    let files = store.list_files()?;
    let enriched = store.list_file_enriched_hashes()?;
    let dirty_files: Vec<_> = files
        .iter()
        .filter(|f| enriched.get(&f.path).map(|s| s.as_str()) != Some(f.content_hash.as_str()))
        .collect();

    if dirty_files.is_empty() {
        let existing_count: usize = store
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM edges WHERE kind = 'TRACKED_BY' AND provenance = 'TICKET_SYNC'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        return Ok(existing_count);
    }

    let dirty_paths: HashSet<&str> = dirty_files.iter().map(|f| f.path.as_str()).collect();
    let mut new_nodes: HashMap<String, Node> = HashMap::new();
    let mut new_edges: Vec<Edge> = Vec::new();

    for f in &dirty_files {
        let abs = repo_root.join(&f.path);
        let Some(content) = read_source(&abs) else {
            continue;
        };
        let file_nodes = store.list_nodes_in_file(&f.path)?;
        let file_syms: Vec<&Node> = file_nodes
            .iter()
            .filter(|n| n.kind.is_code_symbol())
            .collect();

        let lines: Vec<&str> = content.lines().collect();
        let text = SourceText::new(&f.path, &content);
        for (idx, (_, line_start, line)) in text.lines().enumerate() {
            let trimmed = line.trim();
            let is_standalone_comment = trimmed.starts_with("//")
                || trimmed.starts_with('#')
                || trimmed.starts_with("/*")
                || trimmed.starts_with('*')
                || trimmed.starts_with('%')
                || trimmed.starts_with("--");
            let is_comment = is_standalone_comment
                || trimmed.contains("@ticket")
                || trimmed.contains("TODO(")
                || trimmed.contains("FIXME(");
            if !is_comment {
                continue;
            }
            let keys = extract_ticket_keys(trimmed);
            if keys.is_empty() {
                continue;
            }
            // A comment quoted in a string (a fixture or code sample) tracks nothing
            let first_char = line_start + (line.len() - line.trim_start().len());
            if is_standalone_comment && text.in_string(first_char) {
                continue;
            }
            let line_no = idx as i64 + 1;

            // A comment above a declaration belongs to it, also with decorators or other comments
            // in between
            let mut leading_target: Option<String> = None;
            if is_standalone_comment {
                let mut look = idx + 1;
                while look < lines.len() {
                    let lt = lines[look].trim();
                    let skippable = lt.starts_with("//")
                        || lt.starts_with('#')
                        || lt.starts_with("/*")
                        || lt.starts_with('*')
                        || lt.starts_with("*/")
                        || lt.starts_with('%')
                        || lt.starts_with("--")
                        || lt.starts_with('@')
                        || lt.starts_with('[');
                    if skippable {
                        look += 1;
                    } else {
                        break;
                    }
                }
                if look < lines.len() {
                    let next_code_line = look as i64 + 1;
                    leading_target = file_syms
                        .iter()
                        .filter(|n| n.start_line == next_code_line)
                        .min_by_key(|n| (n.end_line - n.start_line).max(0))
                        .map(|n| n.id.clone());
                }
            }

            // Otherwise it belongs to the symbol around it
            let owner = leading_target
                .or_else(|| {
                    file_syms
                        .iter()
                        .filter(|n| n.start_line <= line_no && n.end_line >= line_no)
                        .min_by_key(|n| (n.end_line - n.start_line).max(0))
                        .map(|n| n.id.clone())
                })
                .unwrap_or_else(|| file_node_id(&f.path));

            for tk in keys {
                let tid = format!("ticket::{tk}");
                new_nodes.entry(tid.clone()).or_insert_with(|| {
                    let mut n = Node::new(
                        tid.clone(),
                        NodeKind::Ticket,
                        tk.clone(),
                        format!("{INLINE_TICKET}{tk}"),
                        f.path.clone(),
                        line_no,
                        line_no,
                    );
                    n.docstring = trimmed.chars().take(160).collect();
                    n
                });
                new_edges.push(Edge::new(
                    owner.clone(),
                    tid,
                    EdgeKind::TrackedBy,
                    Provenance::TicketSync,
                    0.92,
                    line_no,
                ));
            }
        }
    }

    {
        let tx = store.conn_mut().transaction()?;
        {
            let mut del = tx.prepare_cached(
                r#"
                DELETE FROM edges
                WHERE kind = 'TRACKED_BY'
                  AND provenance = 'TICKET_SYNC'
                  AND src_id IN (SELECT id FROM nodes WHERE file_path = ?1)
                "#,
            )?;
            for p in &dirty_paths {
                del.execute([*p])?;
            }
        }
        // A synced ticket or one from a commit has more details than a comment
        let is_from_elsewhere = |known: &Node| !known.qualified_name.starts_with(INLINE_TICKET);
        GraphStore::upsert_first_uses_in_tx(&tx, new_nodes.into_values(), is_from_elsewhere)?;
        GraphStore::upsert_edges_in_tx(&tx, &new_edges)?;
        // A ticket known only from comments goes away with its last comment
        tx.execute(
            r#"
            DELETE FROM nodes
            WHERE kind = 'ticket' AND qualified_name LIKE ?1 || '%'
              AND id NOT IN (SELECT dst_id FROM edges)
            "#,
            [INLINE_TICKET],
        )?;
        tx.commit()?;
    }

    let total_count: usize = store
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM edges WHERE kind = 'TRACKED_BY' AND provenance = 'TICKET_SYNC'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(new_edges.len());
    Ok(total_count)
}

/// Extracts canonical ticket IDs across Jira/Linear/Lark (`ENG-142`, `LARK-88`) and GitHub (`#19`, `GH-19`).
pub fn extract_ticket_keys(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        // GitHub `#123` (must be preceded by whitespace, `(`, `[`, or start)
        if bytes[i] == b'#'
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
            && i + 1 < bytes.len()
            && bytes[i + 1].is_ascii_digit()
        {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > start && (j == bytes.len() || !bytes[j].is_ascii_alphabetic()) {
                let key = format!("GH-{}", &text[start..j]);
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            i = j;
            continue;
        }

        // `PREFIX-123` (2-12 uppercase ASCII letters, `-`, 1+ digits)
        if bytes[i].is_ascii_uppercase() && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
            let p_start = i;
            while i < bytes.len() && (bytes[i].is_ascii_uppercase() || bytes[i] == b'_') {
                i += 1;
            }
            let p_len = i - p_start;
            if (2..=12).contains(&p_len)
                && i < bytes.len()
                && bytes[i] == b'-'
                && i + 1 < bytes.len()
                && bytes[i + 1].is_ascii_digit()
            {
                let d_start = i + 1;
                let mut j = d_start;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                let prefix = &text[p_start..i];
                if !matches!(prefix, "UTF" | "SHA" | "HTTP" | "RFC" | "ISO" | "CVE" | "ADR")
                    && (j == bytes.len() || !bytes[j].is_ascii_alphabetic())
                {
                    let key = text[p_start..j].to_string();
                    if !keys.contains(&key) {
                        keys.push(key);
                    }
                }
                i = j;
                continue;
            }
            continue;
        }
        i += 1;
    }

    keys
}

/// Parses `@@ -old_start,old_count +new_start,new_count @@` into `(new_start, new_end)`.
fn parse_unified_hunk_new_range(line: &str) -> Option<(i64, i64)> {
    if !line.starts_with("@@ ") {
        return None;
    }
    let plus_pos = line.find('+')?;
    let after_plus = &line[plus_pos + 1..];
    let spec = after_plus.split_whitespace().next()?;
    let (start_s, count_s) = spec
        .split_once(',')
        .map(|(a, b)| (a, Some(b)))
        .unwrap_or((spec, None));
    let start: i64 = start_s.parse().ok()?;
    let count: i64 = count_s.and_then(|c| c.parse().ok()).unwrap_or(1);
    let end = start + count.saturating_sub(1).max(0);
    Some((start.max(1), end.max(start.max(1))))
}

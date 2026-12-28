//! Links files and symbols to the tickets that commits and comments name.

use crate::diff::{changed_file, Hunk};
use crate::enrich::{by_file, changed_files, innermost, owner_of_line};
use crate::extract::file_node_id;
use crate::git::git_text;
use crate::literals::SourceText;
use crate::source::read_source;
use anyhow::Result;
use cartographer_store::{Edge, EdgeKind, GraphStore, Node, NodeKind, Provenance};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Starts the qualified name of a ticket that only comments mention.
const INLINE_TICKET: &str = "ticket::inline::";
const COMMIT: &str = "__COMMIT__|";
/// What looks like a ticket and is the name of a standard, an encoding or a vulnerability
const NO_PROJECTS: [&str; 7] = ["UTF", "SHA", "HTTP", "RFC", "ISO", "CVE", "ADR"];

/// The tickets that the messages of the last `max_commits` name, with a link from each file that these commits
/// changed and from the symbols whose lines they changed.
pub(crate) fn tickets_of_commits(
    repo_root: &Path,
    store: &GraphStore,
    known_files: &HashSet<String>,
    max_commits: usize,
) -> Result<(Vec<Node>, Vec<Edge>)> {
    let count = format!("-n{max_commits}");
    let format = format!("--pretty=format:{COMMIT}%h|%ct|%s");
    let args = ["log", &count, "--relative", "-p", "--unified=0", "--no-ext-diff", "--no-textconv", &format];
    let Some(log) = git_text(repo_root, &args) else { return Ok(Default::default()) };

    let all_nodes = store.list_nodes()?;
    let known_tickets: HashMap<&str, &Node> =
        all_nodes.iter().filter(|n| n.kind == NodeKind::Ticket).map(|n| (n.id.as_str(), n)).collect();
    let symbols = by_file(all_nodes.iter().filter(|n| n.kind.is_code_symbol()));

    let mut tickets: HashMap<String, Node> = HashMap::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut linked: HashSet<(String, String)> = HashSet::new();
    // The log starts with the newest commit, whose link stays
    let mut link = |from: &str, keys: &[String], confidence: f64, line: i64, metadata: serde_json::Value| {
        for ticket in keys.iter().map(|key| ticket_id(key)) {
            if linked.insert((from.to_string(), ticket.clone())) {
                let edge = Edge::new(from, ticket, EdgeKind::TrackedBy, Provenance::GitObserved, confidence, line);
                edges.push(Edge { metadata_json: metadata.to_string(), ..edge });
            }
        }
    };

    let mut sha = "";
    let mut keys: Vec<String> = Vec::new();
    let mut file: Option<String> = None;
    let mut hunk = Hunk::default();
    for line in log.lines() {
        // The text of a file can look like any other line of a diff
        if hunk.takes(line) {
            continue;
        }
        if let Some(commit) = line.strip_prefix(COMMIT) {
            let mut parts = commit.splitn(3, '|');
            let mut next = || parts.next().unwrap_or("");
            let (time, subject);
            (sha, time, subject) = (next(), next().parse().unwrap_or(0), next());
            keys = extract_ticket_keys(subject);
            file = None;
            for key in &keys {
                // A synced ticket has more details than a commit message
                tickets.entry(ticket_id(key)).or_insert_with_key(|id| match known_tickets.get(id.as_str()) {
                    Some(known) => (*known).clone(),
                    None => ticket_in_commit(id, key, sha, time, subject),
                });
            }
        } else if let Some(name) = line.strip_prefix("+++ ") {
            file = changed_file(name).filter(|path| known_files.contains(path));
            if let Some(path) = &file {
                link(&file_node_id(path), &keys, 0.90, 0, serde_json::json!({ "commit": sha, "granularity": "file" }));
            }
        } else if let Some(next) = Hunk::from_header(line) {
            hunk = next;
            let in_file = file.as_ref().and_then(|path| symbols.get(path.as_str())).into_iter().flatten();
            for symbol in in_file.filter(|n| !keys.is_empty() && n.start_line <= hunk.end && n.end_line >= hunk.start) {
                let metadata =
                    serde_json::json!({ "commit": sha, "granularity": "diff_hunk", "hunk": [hunk.start, hunk.end] });
                link(&symbol.id, &keys, 0.95, hunk.start, metadata);
            }
        }
    }
    Ok((tickets.into_values().collect(), edges))
}

fn ticket_id(key: &str) -> String {
    format!("ticket::{key}")
}

fn ticket_in_commit(id: &str, key: &str, sha: &str, time: i64, subject: &str) -> Node {
    let mut ticket = Node::new(id, NodeKind::Ticket, key, format!("ticket::git::{key}"), ".git", 0, 0);
    ticket.docstring = subject.to_string();
    ticket.metrics_json =
        serde_json::json!({ "provider": "git_commit", "latest_sha": sha, "latest_ts": time }).to_string();
    ticket
}

/// Links the tickets in the comments of all changed files (`TODO(ENG-142)`, `@ticket LARK-88`, `Fixes #19`), and
/// returns how many such links there are in all files.
pub fn mine_inline_ticket_tags(repo_root: &Path, store: &mut GraphStore) -> Result<usize> {
    let files = store.list_files()?;
    let changed = changed_files(store, &files)?;
    let mut tickets: HashMap<String, Node> = HashMap::new();
    let mut edges: Vec<Edge> = Vec::new();
    for f in &changed {
        let Some(content) = read_source(&repo_root.join(&f.path)) else { continue };
        let nodes = store.list_nodes_in_file(&f.path)?;
        let symbols: Vec<&Node> = nodes.iter().filter(|n| n.kind.is_code_symbol()).collect();
        let text = SourceText::new(&f.path, &content);
        let lines: Vec<_> = text.lines().collect();
        for (i, &(line_no, line_start, line)) in lines.iter().enumerate() {
            let comment = line.trim();
            let is_whole_line = is_comment(comment);
            if !is_whole_line && !["@ticket", "TODO(", "FIXME("].iter().any(|tag| comment.contains(tag)) {
                continue;
            }
            let keys = extract_ticket_keys(comment);
            // A comment quoted in a string (a fixture or code sample) tracks nothing
            let start = line_start + (line.len() - line.trim_start().len());
            if keys.is_empty() || (is_whole_line && text.in_string(start)) {
                continue;
            }
            // A comment above a declaration belongs to it, also with decorators or other comments in between
            let is_before_declaration = |line: &str| is_comment(line) || line.starts_with(['@', '[']);
            let mut below = lines[i + 1..].iter().filter(|_| is_whole_line);
            let declaration = below.find(|(_, _, line)| !is_before_declaration(line.trim()));
            let documented = declaration.and_then(|(at, ..)| innermost(&symbols, |n| n.start_line == *at));
            let owner = documented.map_or_else(|| owner_of_line(&symbols, &f.path, line_no), |n| n.id.clone());
            for key in keys {
                let id = ticket_id(&key);
                edges.push(Edge::new(&owner, &id, EdgeKind::TrackedBy, Provenance::TicketSync, 0.92, line_no));
                tickets.entry(id).or_insert_with_key(|id| {
                    let name = format!("{INLINE_TICKET}{key}");
                    let mut ticket = Node::new(id, NodeKind::Ticket, &key, name, &f.path, line_no, line_no);
                    ticket.docstring = comment.chars().take(160).collect();
                    ticket
                });
            }
        }
    }

    if !changed.is_empty() {
        let tx = store.conn_mut().transaction()?;
        {
            let mut delete = tx.prepare_cached(
                r#"
                DELETE FROM edges
                WHERE kind = 'TRACKED_BY'
                  AND provenance = 'TICKET_SYNC'
                  AND src_id IN (SELECT id FROM nodes WHERE file_path = ?1)
                "#,
            )?;
            for f in &changed {
                delete.execute([&f.path])?;
            }
        }
        // A synced ticket or one from a commit has more details than a comment
        let is_from_elsewhere = |known: &Node| !known.qualified_name.starts_with(INLINE_TICKET);
        GraphStore::upsert_first_uses_in_tx(&tx, tickets.into_values(), is_from_elsewhere)?;
        GraphStore::upsert_edges_in_tx(&tx, &edges)?;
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

    let count = "SELECT COUNT(*) FROM edges WHERE kind = 'TRACKED_BY' AND provenance = 'TICKET_SYNC'";
    Ok(store.conn().query_row(count, [], |r| r.get(0))?)
}

/// Whether a trimmed line has nothing but a comment, in any of the languages.
fn is_comment(line: &str) -> bool {
    ["//", "#", "/*", "*", "%", "--"].iter().any(|mark| line.starts_with(mark))
}

/// The ticket ids of Jira, Linear and Lark (`ENG-142`) and of GitHub (`#19` and `GH-19`, both as `GH-19`).
fn extract_ticket_keys(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let end_of = |from: usize, fits: fn(&&u8) -> bool| from + bytes.iter().skip(from).take_while(fits).count();
    let mut keys = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let is_start = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        let separator = match bytes[i] {
            b'#' if is_start => i,
            b'A'..=b'Z' if is_start => end_of(i, |b| b.is_ascii_uppercase() || **b == b'_'),
            _ => {
                i += 1;
                continue;
            }
        };
        let project = &text[i..separator];
        let end = end_of(separator + 1, |b| b.is_ascii_digit());
        let is_id = project.is_empty() || ((2..=12).contains(&project.len()) && bytes.get(separator) == Some(&b'-'));
        if !is_id || end == separator + 1 {
            i = separator.max(i + 1);
            continue;
        }
        let key = if project.is_empty() { format!("GH-{}", &text[i + 1..end]) } else { text[i..end].to_string() };
        let is_word = bytes.get(end).is_some_and(u8::is_ascii_alphabetic);
        if !is_word && !NO_PROJECTS.contains(&project) && !keys.contains(&key) {
            keys.push(key);
        }
        i = end;
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticket_ids_are_told_from_other_words() {
        for (text, keys) in [
            ("ENG-142: pay (#19, GH-19), again ENG-142", &["ENG-142", "GH-19"][..]),
            ("MY_APP-7 _LARK-88", &["MY_APP-7", "LARK-88"]),
            ("UTF-8 SHA-256 CVE-2024", &[]),
            ("A-1 xENG-1 ENG-1b a#1 #1b # ENG- ABCDEFGHIJKLM-1", &[]),
        ] {
            assert_eq!(extract_ticket_keys(text), keys, "{text}");
        }
    }
}

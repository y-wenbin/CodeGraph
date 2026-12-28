//! The code that a note is about: where it is now, and whether it still reads as it did.

use super::AgentConcept;
use crate::answer::AnswerReason;
use anyhow::{bail, Context, Result};
use cartographer_parser::extract::file_node_id;
use cartographer_parser::{current_git_head, is_path_inside, read_source, resolve_commit, Language};
use cartographer_store::{GraphStore, Node, NodeKind};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Stands for the commit in a folder without any, as in `current_git_head`.
const NO_GIT: &str = "NO_GIT";
const MAX_NEAR_SYMBOLS: usize = 2;

/// The text a note was written for: the symbol around its line or, outside of any symbol, that line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    /// See [`stable_symbol_id`]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    pub start_line: i64,
    pub hash: String,
}

/// Why a note can no longer be relied on.
pub(super) enum Stale {
    Changed(String),
    Gone(String),
}

/// Validates the mandatory `source_file`, `line` and `verified_commit` of a note that is being recorded.
pub fn validate_anchor(
    repo_root: &Path,
    source_file: &str,
    line: i64,
    verified_commit: &str,
) -> Result<()> {
    if line < 1 {
        bail!("anchor `line` must be >= 1, got {line}");
    }
    verify_commit(repo_root, verified_commit.trim())?;
    let total_lines = read_anchored_file(repo_root, source_file.trim())?.lines().count().max(1) as i64;
    if line > total_lines {
        bail!("anchor `line` {line} exceeds total lines ({total_lines}) in `{source_file}`");
    }
    Ok(())
}

/// A shallow clone lacks older commits, but always has the `HEAD` that its files can be read at. So a
/// missing commit is an error there too. Only new notes are checked: a squash or a rebase can remove the
/// commit of a note that still holds.
fn verify_commit(repo_root: &Path, commit: &str) -> Result<()> {
    if commit.is_empty() {
        bail!("anchor `verified_commit` is required");
    }
    let head = current_git_head(repo_root);
    if head == NO_GIT {
        if commit != NO_GIT {
            bail!("anchor `verified_commit` must be `{NO_GIT}` in a folder without git commits, got `{commit}`");
        }
        return Ok(());
    }
    if commit == NO_GIT {
        bail!("anchor `verified_commit` can't be `{NO_GIT}` in a git repository; use the commit you read the code at, such as HEAD `{head}`");
    }
    // Names such as `main` move, so only hashes are accepted
    let is_hash = (4..=40).contains(&commit.len()) && commit.chars().all(|c| c.is_ascii_hexdigit());
    if !is_hash || resolve_commit(repo_root, commit).is_none() {
        bail!("anchor `verified_commit` `{commit}` is not a commit hash of this repository; use the commit you read the code at, such as HEAD `{head}`");
    }
    Ok(())
}

fn read_anchored_file(repo_root: &Path, rel: &str) -> Result<String> {
    if rel.is_empty() {
        bail!("anchor `source_file` is required");
    }
    if !is_path_inside(rel) {
        bail!("anchor `source_file` must be a repository-relative path without `..`: `{rel}`");
    }
    let canon_root = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    let abs = repo_root.join(rel);
    if !abs.is_file() {
        bail!("anchor `source_file` does not exist: `{rel}`");
    }
    let canon_file = abs.canonicalize()?;
    if !canon_file.starts_with(&canon_root) {
        bail!("anchor `source_file` escapes repository root: `{rel}`");
    }
    read_source(&canon_file).with_context(|| format!("anchor `source_file` is not a text file: `{rel}`"))
}

/// Compares the code a note describes with the text it was written for, and lets the note follow code that
/// moved within its file. A note without an `anchor` gets one from the current text.
pub(super) fn refresh_anchor(
    repo_root: &Path,
    store: &GraphStore,
    source_file: &str,
    line: &mut i64,
    verified_commit: &str,
    anchor: &mut Option<Anchor>,
) -> Result<Option<Stale>> {
    let text = match read_anchored_file(repo_root, source_file) {
        Ok(text) => text,
        Err(e) => return Ok(Some(Stale::Gone(e.to_string()))),
    };
    let lines: Vec<&str> = text.lines().collect();
    let line_anchor = |(i, text): (usize, &&str)| Anchor {
        symbol: None,
        start_line: i as i64 + 1,
        hash: text_hash(&[*text], false),
    };
    let is_python = Language::from_path(Path::new(source_file)) == Some(Language::Python);
    let symbol_anchor = |n: &Node| {
        let start = (n.start_line.max(1) - 1) as usize;
        let end = lines.len().min(n.end_line.max(0) as usize);
        Anchor {
            symbol: Some(stable_symbol_id(&n.id).to_string()),
            start_line: n.start_line,
            hash: text_hash(lines.get(start..end).unwrap_or_default(), is_python),
        }
    };
    let mut symbols = store.list_nodes_in_file(source_file)?;
    symbols.retain(is_anchorable);

    let Some(saved) = anchor else {
        let innermost = symbols
            .iter()
            .filter(|n| (n.start_line..=n.end_line).contains(line))
            .min_by_key(|n| n.end_line - n.start_line);
        *anchor = match innermost {
            Some(symbol) => Some(symbol_anchor(symbol)),
            None => lines.iter().enumerate().nth((*line - 1).max(0) as usize).map(line_anchor),
        };
        let is_past_end = anchor.is_none();
        return Ok(is_past_end.then(|| Stale::Gone(format!("line {line} is past the end of `{source_file}`"))));
    };

    let candidates: Vec<Anchor> = match &saved.symbol {
        Some(id) => symbols.iter().filter(|n| stable_symbol_id(&n.id) == id).map(symbol_anchor).collect(),
        None => lines.iter().enumerate().map(line_anchor).collect(),
    };
    let mut same_text = candidates.iter().filter(|c| c.hash == saved.hash);
    // Of several equal texts, such as `}`, it isn't known which one moved
    let found = match (same_text.clone().find(|c| c.start_line == saved.start_line), same_text.next(), same_text.next()) {
        (Some(in_place), ..) => Some(in_place),
        (None, only, None) => only,
        _ => None,
    };
    if let Some(found) = found {
        *line += found.start_line - saved.start_line;
        saved.start_line = found.start_line;
        return Ok(None);
    }
    Ok(Some(match &saved.symbol {
        Some(id) if candidates.is_empty() => {
            Stale::Gone(format!("`{id}` is gone: it was renamed, moved to another file or deleted"))
        }
        Some(id) => Stale::Changed(format!("the code of `{id}` changed after it was verified at {verified_commit}")),
        None => Stale::Changed(format!("line {line} of `{source_file}` changed after it was verified at {verified_commit}")),
    }))
}

/// The node of the symbol a note was written for, or of the file for a line outside of any. Of symbols with one
/// name, the one nearest to the note.
pub(super) fn anchored_node(store: &GraphStore, source_file: &str, anchor: Option<&Anchor>) -> Result<Option<Node>> {
    let Some(anchor) = anchor else { return Ok(None) };
    let Some(symbol) = &anchor.symbol else { return store.get_node(&file_node_id(source_file)) };
    let nodes = store.list_nodes_in_file(source_file)?;
    let same_symbol = nodes.into_iter().filter(|n| stable_symbol_id(&n.id) == symbol);
    Ok(same_symbol.min_by_key(|n| (n.start_line - anchor.start_line).abs()))
}

/// What a concept is attached to when its line is in no symbol. An agent may have meant one of those nearby.
pub fn anchored_outside_symbols(store: &GraphStore, concept: &AgentConcept) -> Result<Option<AnswerReason>> {
    let (file, line) = (&concept.source_file, concept.line);
    if concept.anchor.as_ref().is_none_or(|anchor| anchor.symbol.is_some()) {
        return Ok(None);
    }
    if store.get_node(&file_node_id(file))?.is_none() {
        let message = format!("`{file}` is not in the graph, so this is shown for no symbol or file. It goes stale when line {line} changes.");
        return Ok(Some(AnswerReason::new("anchored_to_unindexed_file", message)));
    }
    let mut near = store.list_nodes_in_file(file)?;
    near.retain(is_anchorable);
    near.sort_by_key(|n| (if n.start_line > line { n.start_line - line } else { line - n.end_line }, n.start_line));
    let near: Vec<String> = near.iter().take(MAX_NEAR_SYMBOLS).map(|n| format!("`{}` (line {})", n.name, n.start_line)).collect();
    let hint = if near.is_empty() { String::new() } else { format!(" The nearest are {}.", near.join(" and ")) };
    let message = format!(
        "Line {line} is in no symbol, so this is attached to the file `{file}` and goes stale when that line changes.{hint}"
    );
    Ok(Some(AnswerReason::new("anchored_to_file", message)))
}

/// A module can be a whole file, where every edit would count.
fn is_anchorable(node: &Node) -> bool {
    node.kind.is_code_symbol() && node.kind != NodeKind::Module
}

/// A node id without the `@L<line>` that tells symbols of one name apart, because it changes when they move.
pub(super) fn stable_symbol_id(id: &str) -> &str {
    match id.rsplit_once("@L") {
        Some((base, line)) if line.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => id,
    }
}

/// Unlike `Node::content_hash`, ignores indentation, blank lines, line endings and where existing spaces wrap.
/// `keep_indent` is for Python, where indentation relative to the first line changes what the code does.
fn text_hash(lines: &[&str], keep_indent: bool) -> String {
    let indent = |line: &str| (line.len() - line.trim_start().len()) as i64;
    let first_indent = lines.first().map_or(0, |line| indent(line));
    let mut hasher = blake3::Hasher::new();
    for line in lines.iter().filter(|line| !line.trim().is_empty()) {
        if keep_indent {
            hasher.update(format!("\n{} ", indent(line) - first_indent).as_bytes());
        }
        for word in line.split_whitespace() {
            hasher.update(word.as_bytes()).update(b" ");
        }
    }
    hasher.finalize().to_hex().to_string()
}

//! What surrounds the data of an MCP answer: its size limit and how current it is.

use crate::pipeline::{run_adaptive_enrichment, ENRICHMENT_ERROR};
use anyhow::Result;
use cartographer_graph::{
    clip, config_warning, drop_empty_fields, fit, json_len, sync_annotations, AnswerReason, LeftOut,
    MAX_ANSWER_CHARS,
};
use cartographer_parser::{sync_dirty_files, FailedFile};
use cartographer_store::GraphStore;
use serde::Serialize;
use serde_json::Value;
use std::cmp::Reverse;
use std::path::Path;

const MAX_LISTED_FILES: usize = 10;
const MAX_ERROR_CHARS: usize = 300;

/// In the order of the fields, so that an agent reads the warning first.
#[derive(Debug, Default, Serialize)]
pub(crate) struct ToolAnswer {
    #[serde(skip)]
    pub tool: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_out: Option<LeftOut>,
    /// Set by `locate` when more nodes match than its `limit` lets through
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matches_total: Option<usize>,
    /// What has to be said about `data` that has no place for it: a list, or a note as it is stored
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<AnswerReason>,
    pub freshness: Value,
    pub repo_context: Value,
    pub data: Value,
}

impl ToolAnswer {
    /// The size of the answer without its data. `sync_ms` counts as five digits, because what fits, and what an answer
    /// says about its size, must not depend on how fast the machine is.
    pub fn envelope_len(&self) -> usize {
        const CLOCK_DIGITS: usize = 5;
        json_len(self) + CLOCK_DIGITS.saturating_sub(json_len(&self.freshness["sync_ms"]))
    }

    /// Compact JSON of at most `MAX_ANSWER_CHARS`.
    pub fn into_text(mut self) -> String {
        let mut data = self.data.take();
        drop_empty_fields(&mut data);
        let room = MAX_ANSWER_CHARS.saturating_sub(self.envelope_len());
        (self.data, self.left_out) = fit(data, room, next_step(&self.tool));
        serde_json::to_string(&self).unwrap_or_default()
    }
}

/// How to get what did not fit into the answer of `tool`. `context_pack` has its own budget and advice.
fn next_step(tool: &str) -> &'static str {
    match tool {
        "locate" => "Use a lower `limit`, or a more specific `query` or `kind`.",
        "arch_map" => "Pass the name of one domain or module as `scope`.",
        "full_graph_overview" => "Pass the name of one domain as `scope`, or a lower `max_nodes`.",
        "product_map" => "Pass a feature name as `scope`, or find single items with `locate` and a `kind` such as `ticket`.",
        "impact_analysis" => "Use a lower `max_depth`, or fewer `targets` per call.",
        "trace_flow" | "trace_ux" | "sequence_trace" => {
            "Use a lower `max_depth`, or start another trace at the last step shown."
        }
        "data_erd_map" => "Call `impact_analysis` with the id of one table or event.",
        "list_repos" => "Pass the name of the project you want as `repo` to the other tools.",
        _ => "Look up single items with `locate`, then call `context_pack` with their id.",
    }
}

/// JSON of a resource, with the same limit as the answers of tools.
pub(crate) fn resource_text<T: Serialize>(resource: &T) -> Result<String> {
    let (mut data, left_out) = fit(
        serde_json::to_value(resource)?,
        MAX_ANSWER_CHARS,
        "Call the tool of the same name with a `scope`.",
    );
    if let (Some(left_out), Some(map)) = (left_out, data.as_object_mut()) {
        map.insert("left_out".to_string(), serde_json::to_value(left_out)?);
    }
    Ok(data.to_string())
}

#[derive(Debug, Serialize)]
struct ListedFiles {
    total: usize,
    files: Vec<FailedFile>,
}

impl ListedFiles {
    fn new(files: Vec<FailedFile>) -> Option<Self> {
        let total = files.len();
        (total > 0).then(|| Self { total, files: files.into_iter().take(MAX_LISTED_FILES).collect() })
    }
}

/// How far the graph matches the files on disk.
#[derive(Debug, Serialize)]
pub(crate) struct Freshness {
    git_head: String,
    dirty_files_reindexed: usize,
    files_deleted: usize,
    sync_ms: u128,
    #[serde(skip_serializing_if = "Option::is_none")]
    files_not_refreshed: Option<ListedFiles>,
    /// Current, but symbols and calls can be missing
    #[serde(skip_serializing_if = "Option::is_none")]
    files_partly_read: Option<ListedFiles>,
    enrichment: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    enrichment_error: Option<String>,
    /// Why the notes are those of an earlier `annotations.yaml`
    #[serde(skip_serializing_if = "Option::is_none")]
    notes_error: Option<String>,
    #[serde(skip)]
    config_warning: Option<String>,
    #[serde(skip)]
    failed_paths: Vec<String>,
    #[serde(skip)]
    partly_read_paths: Vec<String>,
}

impl Freshness {
    /// Indexes what changed on disk. What fails is reported, because the rest can still be answered.
    pub fn refresh(repo_root: &Path, store: &mut GraphStore) -> Result<Self> {
        let mut sync = sync_dirty_files(repo_root, store)?;
        if sync.needs_enrichment {
            if let Err(e) = run_adaptive_enrichment(repo_root, store, None) {
                eprintln!("[cartographer-mcp] warning: enrichment failed after dirty sync: {e}");
            }
        }
        let enrichment_error = store.get_meta(ENRICHMENT_ERROR)?.map(|e| clip(&e, MAX_ERROR_CHARS));
        let notes_error = sync_annotations(repo_root, store).err().map(|e| clip(&e.to_string(), MAX_ERROR_CHARS));
        let paths = |files: &[FailedFile]| files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
        // Those with unread lines are listed as partly read
        sync.files_failed.retain(|file| file.unread.is_none());
        let partly_read = partly_read_files(store)?;
        Ok(Self {
            git_head: sync.git_head,
            dirty_files_reindexed: sync.files_indexed,
            files_deleted: sync.files_deleted,
            sync_ms: sync.elapsed_ms,
            failed_paths: paths(&sync.files_failed),
            partly_read_paths: paths(&partly_read),
            files_not_refreshed: ListedFiles::new(sync.files_failed),
            files_partly_read: ListedFiles::new(partly_read),
            enrichment: match (&enrichment_error, sync.needs_enrichment) {
                (Some(_), _) => "failed",
                (None, true) => "updated",
                (None, false) => "current",
            },
            enrichment_error,
            notes_error,
            config_warning: config_warning(repo_root),
        })
    }

    /// What in this answer can be out of date. `uses` tells whether the answer draws on a file.
    pub fn warning(&self, uses: impl Fn(&str) -> bool) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(named) = name_used(&self.failed_paths, &uses) {
            parts.push(format!(
                "This answer may be out of date for {named}: the current text could not be indexed. Read the files before you rely on it."
            ));
        }
        if let Some(named) = name_used(&self.partly_read_paths, &uses) {
            parts.push(format!(
                "Symbols and calls can be missing from {named}: some lines could not be read; see `freshness.files_partly_read`."
            ));
        }
        if self.enrichment == "failed" {
            parts.push(
                "Routes, tables, UI, designs and tickets may be out of date; see `freshness.enrichment_error`.".to_string(),
            );
        }
        if self.notes_error.is_some() {
            parts.push("Notes can be missing or out of date; see `freshness.notes_error`.".to_string());
        }
        parts.extend(self.config_warning.clone());
        (!parts.is_empty()).then(|| parts.join(" "))
    }
}

/// Those with the most unread lines come first, because only a few are listed.
fn partly_read_files(store: &GraphStore) -> Result<Vec<FailedFile>> {
    let mut files = store.list_partly_read_files()?;
    files.sort_by_key(|(_, _, unread)| Reverse(unread.lines));
    Ok(files.into_iter().map(|(path, loc, unread)| FailedFile::partly_read(path, loc, &unread)).collect())
}

/// The first few of the `paths` that an answer draws on.
fn name_used(paths: &[String], uses: impl Fn(&str) -> bool) -> Option<String> {
    const NAMED: usize = 3;
    let used: Vec<&str> = paths.iter().map(String::as_str).filter(|p| uses(p)).collect();
    let named = used[..used.len().min(NAMED)].join(", ");
    match used.len().saturating_sub(NAMED) {
        _ if used.is_empty() => None,
        0 => Some(named),
        more => Some(format!("{named} and {more} more")),
    }
}

/// Whether the JSON `text` names the file `path`, by itself or in an id or a location.
pub(crate) fn mentions_file(text: &str, path: &str) -> bool {
    let is_path_char = |c: char| c.is_alphanumeric() || matches!(c, '/' | '.' | '_' | '-');
    text.match_indices(path).any(|(at, _)| {
        !text[..at].ends_with(is_path_char) && !text[at + path.len()..].starts_with(is_path_char)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_slow_sync_does_not_change_what_fits() {
        let size = |ms: u32| ToolAnswer { freshness: json!({ "sync_ms": ms }), ..ToolAnswer::default() }.envelope_len();
        assert!([9, 10, 1_000, 99_999].iter().all(|ms| size(*ms) == size(0)));
    }

    #[test]
    fn only_whole_paths_are_mentioned() {
        let text = r#"{"id":"function::src/a.ts::run","location":"lib/b.ts:12"}"#;
        assert!(mentions_file(text, "src/a.ts") && mentions_file(text, "lib/b.ts"));
        for other in ["a.ts", "b.ts", "src/a.t", "lib/b"] {
            assert!(!mentions_file(text, other), "{other}");
        }
    }
}

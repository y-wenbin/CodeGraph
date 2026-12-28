//! `.cartographer/annotations.yaml`: what people wrote about a node or a domain.

use crate::project_files::{lock_project_files, parse_yaml, read_text, write_yaml};
use crate::targets::{code_first, resolve_target, TargetMatch};
use anyhow::{bail, Result};
use cartographer_parser::extract::file_node_id;
use cartographer_store::names::{dir_in, moved_path, project_path};
use cartographer_store::{unix_now, Annotation, GraphStore, Node, OtherKeys};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// A note that was just saved, and how its target was found if that is a node.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinnedNote {
    pub saved: Annotation,
    pub total_annotations: usize,
    #[serde(default, rename = "match", skip_serializing_if = "Option::is_none")]
    pub matched: Option<TargetMatch>,
}

fn annotations_yaml_path(repo_root: &Path) -> PathBuf {
    project_path(repo_root, "annotations.yaml")
}

pub fn load_annotations(repo_root: &Path) -> Result<Vec<Annotation>> {
    let path = annotations_yaml_path(repo_root);
    parse_annotations(repo_root, &path, &read_text(&path)?)
}

/// A note on a cluster of project files follows it when their folder was renamed.
fn parse_annotations(repo_root: &Path, path: &Path, text: &str) -> Result<Vec<Annotation>> {
    let mut notes: Vec<Annotation> = parse_yaml(path, text)?;
    let dir = dir_in(repo_root);
    for note in &mut notes {
        note.target_id = moved_path(&note.target_id, dir).unwrap_or_else(|| std::mem::take(&mut note.target_id));
    }
    Ok(notes)
}

/// Gives the graph the notes of `.cartographer/annotations.yaml`, and no others. When the file can't be read,
/// the graph keeps the notes it has.
pub fn sync_annotations(repo_root: &Path, store: &mut GraphStore) -> Result<()> {
    let path = annotations_yaml_path(repo_root);
    let text = read_text(&path)?;
    let version = blake3::hash(text.as_bytes()).to_hex();
    if store.annotations_version()?.as_deref() == Some(version.as_str()) {
        return Ok(());
    }
    store.replace_annotations(&parse_annotations(repo_root, &path, &text)?, &version)
}

/// The notes on a node, its file and its module.
pub(crate) fn notes_about(store: &GraphStore, node: &Node) -> Result<Vec<Annotation>> {
    // Older notes are stored under the short name
    let keys = [Some(&node.id), Some(&file_node_id(&node.file_path)), node.community_id.as_ref(), Some(&node.name)];
    let mut seen = HashSet::new();
    let mut notes = Vec::new();
    for key in keys.into_iter().flatten().filter(|key| seen.insert(*key)) {
        notes.extend(store.list_annotations(Some(key))?);
    }
    Ok(notes)
}

/// Saves a note on a node or a domain, in `.cartographer/annotations.yaml` and in the graph. Fails with
/// [`crate::UnresolvedTarget`] for a target that isn't known, because nobody would find the note again.
pub fn pin_annotation(
    repo_root: &Path,
    store: &mut GraphStore,
    target: &str,
    body: &str,
    kind: &str,
    author: &str,
) -> Result<PinnedNote> {
    let target = target.trim();
    // An empty name would be that of the files outside of every folder
    if target.is_empty() || body.trim().is_empty() {
        bail!("a note needs a `target_id` and a `body`");
    }
    let community = store
        .list_communities()?
        .into_iter()
        .find(|c| c.id == target || c.name.eq_ignore_ascii_case(target));
    let (target_id, matched) = match community {
        Some(community) if store.get_node(target)?.is_none() => (community.id, None),
        _ => {
            let found = resolve_target(store, target, code_first)?;
            (found.node.id, Some(found.matched))
        }
    };

    let _lock = lock_project_files(repo_root)?;
    let mut notes = load_annotations(repo_root)?;
    let saved = Annotation {
        id: new_note_id(&target_id, &notes),
        target_id,
        author: author.to_string(),
        kind: kind.to_string(),
        body: body.to_string(),
        updated_at: unix_now(),
        other: OtherKeys::new(),
    };
    notes.push(saved.clone());
    // By target, so that notes from two branches seldom touch the same lines
    notes.sort_by(|a, b| a.target_id.cmp(&b.target_id).then(b.updated_at.cmp(&a.updated_at)));
    write_yaml(&annotations_yaml_path(repo_root), &notes)?;
    sync_annotations(repo_root, store)?;
    Ok(PinnedNote { saved, total_annotations: notes.len(), matched })
}

/// Nanoseconds tell notes from two branches apart, and the search those that share even one.
fn new_note_id(target_id: &str, notes: &[Annotation]) -> String {
    let target = target_id.replace([':', '/'], "_");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let mut ids = (now..).map(|n| format!("ann-{target}-{n}"));
    ids.find(|id| notes.iter().all(|note| note.id != *id)).expect("there are more numbers than notes")
}

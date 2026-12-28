//! The files in `.cartographer` that people edit, that git merges, and that several processes of The Cartographer write.
//!
//! A writer holds the lock from reading a file to replacing it, so that it keeps what others wrote. A file
//! that can't be read is never replaced.

use crate::config::load_config;
use crate::knowledge::{load_annotations, load_knowledge_manifest};
use crate::policy::load_policy;
use crate::product_manifest::load_product_manifest;
use crate::yaml_edit::{self, Detail};
use anyhow::{anyhow, Context, Result};
use cartographer_store::names::project_path;
use serde::{de::DeserializeOwned, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Waits for the lock of the files that a project shares. Not reentrant: a second call waits for the first.
/// The name is one that git ignores, as it does the database.
pub fn lock_project_files(repo_root: &Path) -> Result<File> {
    lock_file(&project_path(repo_root, "graph.db.lock"))
}

/// Waits until no other process holds the lock at `path`. It ends when the returned file is dropped, and with
/// the process, so a crash leaves nothing locked. A separate file, because the locked one gets replaced.
#[must_use = "the lock ends when it is dropped"]
pub fn lock_file(path: &Path) -> Result<File> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    // NFS only locks files that are open for writing. Elsewhere reading is enough, so a file that
    // `sudo the-cartographer` created works as well.
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .or_else(|e| File::open(path).map_err(|_| e))
        .with_context(|| format!("could not open {}", path.display()))?;
    match lock.lock() {
        // Some network drives have no locks
        Err(e) if e.kind() != ErrorKind::Unsupported => {
            Err(anyhow!(e).context(format!("could not lock {}", path.display())))
        }
        _ => Ok(lock),
    }
}

/// Readers see the old text or the new one, also after a crash. Writers hold the lock, because they share
/// the name of the temporary file.
pub fn replace_file(path: &Path, text: &str) -> Result<()> {
    let new = with_suffix(path, "tmp");
    let mut file = File::create(&new)?;
    file.write_all(text.as_bytes())?;
    // Otherwise a power cut can leave an empty file under the final name
    file.sync_all()?;
    fs::rename(&new, path)?;
    Ok(())
}

pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    name.into()
}

/// The text of a file, empty without one.
pub(crate) fn read_text(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
        text => text.map_err(|e| unreadable(path, e)),
    }
}

/// A file without any entries counts as empty.
pub(crate) fn parse_yaml<T: DeserializeOwned + Default>(path: &Path, text: &str) -> Result<T> {
    let parsed: Option<T> = serde_yaml::from_str(text).map_err(|e| unreadable(path, e))?;
    Ok(parsed.unwrap_or_default())
}

pub(crate) fn read_yaml<T: DeserializeOwned + Default>(path: &Path) -> Result<T> {
    parse_yaml(path, &read_text(path)?)
}

/// Changes only what differs from the file, so that comments and the order of entries stay. A file with a
/// layout that [`yaml_edit`] can't follow is written anew, with its comments at the top.
pub(crate) fn write_yaml<T: Serialize + DeserializeOwned + Default>(path: &Path, value: &T) -> Result<()> {
    let text = read_text(path)?;
    let before = serde_yaml::to_value(parse_yaml::<T>(path, &text)?)?;
    let after = serde_yaml::to_value(value)?;
    let holds_after = |text: &String| {
        let read = parse_yaml::<T>(path, text).ok().and_then(|value| serde_yaml::to_value(value).ok());
        read.as_ref() == Some(&after)
    };
    let new = [Detail::Values, Detail::Entries]
        .into_iter()
        .filter_map(|detail| yaml_edit::edit(&text, &before, &after, detail))
        .find(holds_after);
    replace_file(path, &new.unwrap_or_else(|| yaml_edit::rewrite(&text, &after)))
}

/// In one text, because answers only show the outermost error.
fn unreadable(path: &Path, reason: impl std::fmt::Display) -> anyhow::Error {
    anyhow!("{} can't be read, and stays as it is until it is corrected: {reason}", path.display())
}

/// Why files in `.cartographer` can't be read, for each that can't.
pub fn project_file_problems(repo_root: &Path) -> Vec<String> {
    let errors = [
        load_annotations(repo_root).err(),
        load_knowledge_manifest(repo_root).err(),
        load_product_manifest(repo_root).err(),
        load_config(repo_root).err(),
        load_policy(repo_root, None).err(),
    ];
    errors.into_iter().flatten().map(|e| e.to_string()).collect()
}

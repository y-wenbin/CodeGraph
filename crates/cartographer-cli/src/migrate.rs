//! `the-cartographer migrate`: gives what still has the old name of the product on disk the new one. Every step looks
//! for itself whether it is due, so that a second run finishes one that was interrupted.

use crate::workspace::{
    build_repo_identity, drop_old_git_exclude, ensure_git_info_exclude, move_registered_databases, RepoRoot, StorageMode,
};
use anyhow::{bail, Context, Result};
use cartographer_graph::replace_file;
use cartographer_store::names::{DIR, IGNORE_FILE, OLD_DIR, OLD_IGNORE_FILE};
use cartographer_store::GraphStore;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

const PROJECT_NAMES: [(&str, &str); 2] = [(OLD_DIR, DIR), (OLD_IGNORE_FILE, IGNORE_FILE)];

#[derive(Debug, Serialize)]
pub struct MigrationReport {
    /// False when nothing was left to do
    pub migrated: bool,
    /// What was done, in words
    pub changed: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

impl MigrationReport {
    fn new(changed: Vec<String>, next: Option<&str>) -> Self {
        let next = next.filter(|_| !changed.is_empty()).map(str::to_string);
        Self { migrated: !changed.is_empty(), changed, next }
    }
}

pub fn migrate_project(
    project: &RepoRoot,
    custom_db: Option<&Path>,
    storage_mode: StorageMode,
    cartographer_home: &Path,
) -> Result<MigrationReport> {
    let root = project.as_path();
    let database = || build_repo_identity(project, custom_db, storage_mode, cartographer_home).db_path;
    refuse_both(root, &PROJECT_NAMES)?;
    let [old, new] = [OLD_DIR, DIR].map(|dir| root.join(dir));
    if old.is_dir() {
        refuse_in_use([old.join("graph.db"), database()])?;
    }

    let mut done = Vec::new();
    for (old, new) in PROJECT_NAMES {
        done.extend(rename(root, old, new)?);
    }
    if update_gitignore(root)? {
        done.push("Updated .gitignore.".to_string());
    }
    if drop_old_git_exclude(root)? {
        ensure_git_info_exclude(root)?;
        done.push("Updated .git/info/exclude.".to_string());
    }
    let database = database();
    if database.is_file() {
        let paths = GraphStore::open(&database)?.follow_project_dir(DIR)?;
        if paths > 0 {
            done.push(format!("Rewrote {paths} stored paths in the graph."));
        }
    }
    if move_registered_databases(cartographer_home, &old, &new)? {
        done.push("Updated the list of projects.".to_string());
    }
    Ok(MigrationReport::new(
        done,
        Some(
            "Commit the new names if git tracks these files. The graph brings the rest up to date with the next \
             question, or with `the-cartographer index`.",
        ),
    ))
}

/// As [`migrate_project`], for the folder in the home folder that all projects share.
pub fn migrate_home(user_home: &Path) -> Result<MigrationReport> {
    refuse_both(user_home, &PROJECT_NAMES[..1])?;
    let [old, new] = [OLD_DIR, DIR].map(|dir| user_home.join(dir));
    if old.is_dir() {
        let projects = fs::read_dir(old.join("repos")).into_iter().flatten().flatten();
        refuse_in_use(projects.map(|project| project.path().join("graph.db")))?;
    }
    let mut done: Vec<String> = rename(user_home, OLD_DIR, DIR)?.into_iter().collect();
    if move_registered_databases(&new, &old, &new)? {
        done.push("Updated the list of projects.".to_string());
    }
    let next = new.join("bin").is_dir().then_some(
        "Run `the-cartographer setup --scope global`, because coding tools may still start the program from the old folder.",
    );
    Ok(MigrationReport::new(done, next))
}

fn refuse_both(folder: &Path, names: &[(&str, &str)]) -> Result<()> {
    for (old, new) in names {
        if folder.join(old).exists() && folder.join(new).exists() {
            bail!(
                "{} has both {old} and {new}. Nothing was changed. Move what you still need from {old} to {new}, \
                 delete {old}, and run this again.",
                folder.display()
            );
        }
    }
    Ok(())
}

/// A server would go on writing under the old name.
fn refuse_in_use(databases: impl IntoIterator<Item = PathBuf>) -> Result<()> {
    let databases: Vec<PathBuf> = databases.into_iter().filter(|database| database.is_file()).collect();
    if let Some(database) = GraphStore::find_in_use(&databases)? {
        bail!(
            "{} is in use, by a coding tool or by `the-cartographer serve`. Nothing was changed. Close it, and run this again.",
            database.display()
        );
    }
    Ok(())
}

fn rename(folder: &Path, old: &str, new: &str) -> Result<Option<String>> {
    if !folder.join(old).exists() {
        return Ok(None);
    }
    fs::rename(folder.join(old), folder.join(new)).with_context(|| format!("could not rename {old} to {new}"))?;
    Ok(Some(format!("Renamed {old} to {new} in {}.", folder.display())))
}

fn update_gitignore(root: &Path) -> Result<bool> {
    let path = root.join(".gitignore");
    let Ok(text) = fs::read_to_string(&path) else { return Ok(false) };
    let updated: String = text.split_inclusive('\n').map(rename_in_pattern).collect();
    if updated == text {
        return Ok(false);
    }
    replace_file(&path, &updated)?;
    Ok(true)
}

/// Only whole names: `.codegraph-notes` belongs to somebody else.
fn rename_in_pattern(line: &str) -> String {
    if line.starts_with('#') {
        return line.to_string();
    }
    let rename = |part: &str| {
        let name = part.trim_start_matches('!').trim_end();
        PROJECT_NAMES.iter().find(|(old, _)| name == *old || name.strip_suffix('*') == Some(old)).map(|(old, new)| part.replace(old, new))
    };
    line.split('/').map(|part| rename(part).unwrap_or_else(|| part.to_string())).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
    use super::rename_in_pattern;

    #[test]
    fn gitignore_patterns_change_only_where_they_name_our_files() {
        for (before, after) in [
            ("/.codegraph\n", "/.cartographer\n"),
            ("**/.codegraph/graph.db*\r\n", "**/.cartographer/graph.db*\r\n"),
            ("!.codegraph/config.yaml", "!.cartographer/config.yaml"),
            (".codegraph*\n", ".cartographer*\n"),
            (".codegraphignore\n", ".cartographerignore\n"),
            (".codegraph-notes/\n", ".codegraph-notes/\n"),
            ("# .codegraph/ is local\n", "# .codegraph/ is local\n"),
        ] {
            assert_eq!(rename_in_pattern(before), after);
        }
    }
}

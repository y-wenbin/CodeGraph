//! Repositories that may run commands of their own.

use crate::state_file::{read_state, update_state};
use crate::workspace::{canonical, compute_repo_id};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct TrustedReposFile {
    version: u32,
    trusted: BTreeMap<String, String>,
}

fn trust_file_path(cartographer_home: &Path) -> PathBuf {
    cartographer_home.join("trusted_repos.json")
}

/// Checks whether a repository has been explicitly trusted by the user for executing
/// custom shell adapters (`--provider-cmd`).
pub fn is_repo_trusted(repo_root: &Path, cartographer_home: &Path) -> bool {
    let file: TrustedReposFile = read_state(&trust_file_path(cartographer_home));
    file.trusted.contains_key(&compute_repo_id(&canonical(repo_root)))
}

pub fn trust_repo(repo_root: &Path, cartographer_home: &Path) -> Result<String> {
    let root = canonical(repo_root);
    let id = compute_repo_id(&root);
    update_state(&trust_file_path(cartographer_home), |file: &mut TrustedReposFile| {
        file.version = 1;
        file.trusted.insert(id.clone(), root.to_string_lossy().to_string());
        ((), true)
    })?;
    Ok(id)
}

pub fn untrust_repo(repo_root: &Path, cartographer_home: &Path) -> Result<bool> {
    let id = compute_repo_id(&canonical(repo_root));
    update_state(&trust_file_path(cartographer_home), |file: &mut TrustedReposFile| {
        let removed = file.trusted.remove(&id).is_some();
        (removed, removed)
    })
}

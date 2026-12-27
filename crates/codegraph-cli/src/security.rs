use crate::state_file::{read_state, update_state};
use crate::workspace::compute_repo_id;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct TrustedReposFile {
    version: u32,
    trusted: BTreeMap<String, String>,
}

fn trust_file_path(codegraph_home: &Path) -> PathBuf {
    codegraph_home.join("trusted_repos.json")
}

/// Checks whether a repository has been explicitly trusted by the user for executing
/// custom shell adapters (`--provider-cmd`).
pub fn is_repo_trusted(repo_root: &Path, codegraph_home: &Path) -> bool {
    let canonical = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    let id = compute_repo_id(&canonical);
    let file: TrustedReposFile = read_state(&trust_file_path(codegraph_home));
    file.trusted.contains_key(&id)
}

pub fn trust_repo(repo_root: &Path, codegraph_home: &Path) -> Result<String> {
    let canonical = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    let id = compute_repo_id(&canonical);
    update_state(&trust_file_path(codegraph_home), |file: &mut TrustedReposFile| {
        file.version = 1;
        file.trusted.insert(id.clone(), canonical.to_string_lossy().to_string());
        ((), true)
    })?;
    Ok(id)
}

pub fn untrust_repo(repo_root: &Path, codegraph_home: &Path) -> Result<bool> {
    let canonical = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    let id = compute_repo_id(&canonical);
    update_state(&trust_file_path(codegraph_home), |file: &mut TrustedReposFile| {
        let removed = file.trusted.remove(&id).is_some();
        (removed, removed)
    })
}

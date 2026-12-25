use crate::workspace::compute_repo_id;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct TrustedReposFile {
    version: u32,
    trusted: BTreeMap<String, String>,
}

fn trust_file_path(codegraph_home: &Path) -> PathBuf {
    codegraph_home.join("trusted_repos.json")
}

fn load_trusted(codegraph_home: &Path) -> TrustedReposFile {
    let p = trust_file_path(codegraph_home);
    fs::read_to_string(&p)
        .ok()
        .and_then(|raw| serde_json::from_str::<TrustedReposFile>(&raw).ok())
        .unwrap_or(TrustedReposFile {
            version: 1,
            trusted: BTreeMap::new(),
        })
}

fn save_trusted(codegraph_home: &Path, file: &TrustedReposFile) -> Result<()> {
    fs::create_dir_all(codegraph_home)?;
    let p = trust_file_path(codegraph_home);
    fs::write(&p, serde_json::to_string_pretty(file)?)?;
    Ok(())
}

/// Checks whether a repository has been explicitly trusted by the user for executing
/// custom shell adapters (`--provider-cmd`).
pub fn is_repo_trusted(repo_root: &Path, codegraph_home: &Path) -> bool {
    let canonical = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    let id = compute_repo_id(&canonical);
    let file = load_trusted(codegraph_home);
    file.trusted.contains_key(&id)
}

pub fn trust_repo(repo_root: &Path, codegraph_home: &Path) -> Result<String> {
    let canonical = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    let id = compute_repo_id(&canonical);
    let mut file = load_trusted(codegraph_home);
    file.version = 1;
    file.trusted
        .insert(id.clone(), canonical.to_string_lossy().to_string());
    save_trusted(codegraph_home, &file)?;
    Ok(id)
}

pub fn untrust_repo(repo_root: &Path, codegraph_home: &Path) -> Result<bool> {
    let canonical = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    let id = compute_repo_id(&canonical);
    let mut file = load_trusted(codegraph_home);
    let removed = file.trusted.remove(&id).is_some();
    if removed {
        save_trusted(codegraph_home, &file)?;
    }
    Ok(removed)
}

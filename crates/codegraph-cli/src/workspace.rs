use crate::pipeline::run_adaptive_enrichment;
use anyhow::Result;
use codegraph_parser::{discover_source_files, index_repository};
use codegraph_store::{unix_now, GraphStats, GraphStore};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageMode {
    Local,
    Central,
}

impl StorageMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            StorageMode::Local => "local",
            StorageMode::Central => "central",
        }
    }

    pub fn from_env_or_flag(central_flag: bool) -> Self {
        if central_flag {
            return StorageMode::Central;
        }
        if std::env::var("CODEGRAPH_STORAGE")
            .map(|v| v.eq_ignore_ascii_case("central"))
            .unwrap_or(false)
        {
            return StorageMode::Central;
        }
        StorageMode::Local
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoIdentity {
    pub repo_id: String,
    pub repo_name: String,
    pub repo_root: PathBuf,
    pub db_path: PathBuf,
    pub storage_mode: StorageMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoRegistryEntry {
    pub repo_id: String,
    pub repo_name: String,
    pub repo_root: String,
    pub db_path: String,
    pub storage_mode: String,
    pub last_indexed_at: i64,
    pub files_count: usize,
    pub nodes_count: usize,
    pub edges_count: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct RepoRegistryFile {
    version: u32,
    repos: BTreeMap<String, RepoRegistryEntry>,
}

/// Deterministic 16-hex-char identifier derived from the canonical repository root path.
/// Ensures two projects on the same device sharing a folder basename (e.g. `work/api` vs
/// `personal/api`) never collide in the device registry, central store, or MCP session pool.
pub fn compute_repo_id(canonical_root: &Path) -> String {
    let raw = canonical_root.to_string_lossy().replace('\\', "/");
    let norm = raw.strip_prefix("//?/").unwrap_or(&raw);
    let hash = blake3::hash(norm.as_bytes()).to_hex();
    hash[..16].to_string()
}

/// Resolves the device-wide CodeGraph home directory (`CODEGRAPH_HOME` or `~/.codegraph`).
pub fn default_codegraph_home() -> PathBuf {
    if let Ok(custom) = std::env::var("CODEGRAPH_HOME") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    user_home_dir().join(".codegraph")
}

pub fn user_home_dir() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

/// Walks upward from `start` to find the nearest repository root containing `.codegraph` or `.git`.
pub fn find_repo_root(start: &Path) -> PathBuf {
    let base = start.canonicalize().unwrap_or_else(|_| start.to_path_buf());
    let mut cur = if base.is_file() {
        base.parent().unwrap_or(&base).to_path_buf()
    } else {
        base.clone()
    };
    loop {
        if cur.join(".codegraph").is_dir() || cur.join(".git").exists() {
            return cur;
        }
        match cur.parent() {
            Some(p) if p != cur => cur = p.to_path_buf(),
            _ => return base,
        }
    }
}

pub fn build_repo_identity(
    repo_root: &Path,
    custom_db: Option<&Path>,
    storage_mode: StorageMode,
    codegraph_home: &Path,
) -> RepoIdentity {
    let canonical = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    let repo_id = compute_repo_id(&canonical);
    let repo_name = canonical
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("repo")
        .to_string();

    let db_path = if let Some(custom) = custom_db {
        custom.to_path_buf()
    } else {
        match storage_mode {
            StorageMode::Local => canonical.join(".codegraph/graph.db"),
            StorageMode::Central => codegraph_home
                .join("repos")
                .join(&repo_id)
                .join("graph.db"),
        }
    };

    RepoIdentity {
        repo_id,
        repo_name,
        repo_root: canonical,
        db_path,
        storage_mode,
    }
}

/// Appends `.codegraph/graph.db*` to `<repo>/.git/info/exclude` if the repo is a git repository,
/// keeping `git status` clean without modifying the repo's tracked `.gitignore`.
pub fn ensure_git_info_exclude(repo_root: &Path) -> Result<bool> {
    let git_dir = repo_root.join(".git");
    if !git_dir.is_dir() {
        return Ok(false);
    }
    let info_dir = git_dir.join("info");
    fs::create_dir_all(&info_dir)?;
    let exclude_path = info_dir.join("exclude");
    let existing = fs::read_to_string(&exclude_path).unwrap_or_default();
    let marker = ".codegraph/graph.db*";
    if existing.lines().any(|l| l.trim() == marker) {
        return Ok(false);
    }
    let mut updated = existing;
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str("# CodeGraph local SQLite WAL database\n");
    updated.push_str(marker);
    updated.push('\n');
    fs::write(&exclude_path, updated)?;
    Ok(true)
}

fn registry_path(codegraph_home: &Path) -> PathBuf {
    codegraph_home.join("registry.json")
}

fn load_registry(codegraph_home: &Path) -> RepoRegistryFile {
    let p = registry_path(codegraph_home);
    fs::read_to_string(&p)
        .ok()
        .and_then(|raw| serde_json::from_str::<RepoRegistryFile>(&raw).ok())
        .unwrap_or(RepoRegistryFile {
            version: 1,
            repos: BTreeMap::new(),
        })
}

fn save_registry(codegraph_home: &Path, reg: &RepoRegistryFile) -> Result<()> {
    fs::create_dir_all(codegraph_home)?;
    let p = registry_path(codegraph_home);
    let tmp = codegraph_home.join("registry.json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(reg)?)?;
    fs::rename(&tmp, &p)?;
    Ok(())
}

/// Registers or updates a repository entry in the device-wide registry (`~/.codegraph/registry.json`).
pub fn register_repo(
    codegraph_home: &Path,
    identity: &RepoIdentity,
    stats: &GraphStats,
) -> Result<RepoRegistryEntry> {
    let mut reg = load_registry(codegraph_home);
    reg.version = 1;
    let entry = RepoRegistryEntry {
        repo_id: identity.repo_id.clone(),
        repo_name: identity.repo_name.clone(),
        repo_root: identity.repo_root.to_string_lossy().to_string(),
        db_path: identity.db_path.to_string_lossy().to_string(),
        storage_mode: identity.storage_mode.as_str().to_string(),
        last_indexed_at: unix_now(),
        files_count: stats.files,
        nodes_count: stats.nodes,
        edges_count: stats.edges,
    };
    reg.repos.insert(identity.repo_id.clone(), entry.clone());
    save_registry(codegraph_home, &reg)?;
    Ok(entry)
}

pub fn list_registered_repos(codegraph_home: &Path) -> Vec<RepoRegistryEntry> {
    let reg = load_registry(codegraph_home);
    let mut entries: Vec<RepoRegistryEntry> = reg.repos.into_values().collect();
    entries.sort_by(|a, b| {
        b.last_indexed_at
            .cmp(&a.last_indexed_at)
            .then_with(|| a.repo_name.cmp(&b.repo_name))
    });
    entries
}

/// Removes registry entries whose repository root directory no longer exists on disk.
pub fn prune_missing_repos(codegraph_home: &Path) -> Result<usize> {
    let mut reg = load_registry(codegraph_home);
    let before = reg.repos.len();
    reg.repos
        .retain(|_, entry| Path::new(&entry.repo_root).is_dir());
    let removed = before.saturating_sub(reg.repos.len());
    if removed > 0 {
        save_registry(codegraph_home, &reg)?;
    }
    Ok(removed)
}

/// Parses a `file://` URI (as sent by MCP `roots/list`) into a local filesystem `PathBuf`.
pub fn parse_file_uri(uri: &str) -> Option<PathBuf> {
    let stripped = uri.strip_prefix("file://")?;
    let decoded = percent_decode_uri(stripped);
    let cleaned = decoded
        .strip_prefix("//?/")
        .or_else(|| decoded.strip_prefix(r"\\?\"))
        .unwrap_or(&decoded);
    // Handle Windows `file:///C:/...`
    let path_str = if cleaned.len() >= 3
        && cleaned.starts_with('/')
        && cleaned.as_bytes()[2] == b':'
    {
        &cleaned[1..]
    } else {
        cleaned
    };
    Some(PathBuf::from(path_str))
}

fn percent_decode_uri(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Resolves a repository reference passed via MCP `repo` argument or CLI:
/// accepts a registered `repo_id`, a unique `repo_name`, a `file://` URI, or a path.
pub fn resolve_repo_reference(
    reference: &str,
    default_root: &Path,
    codegraph_home: &Path,
) -> PathBuf {
    let trimmed = reference.trim();
    if trimmed.is_empty() {
        return default_root.to_path_buf();
    }
    if let Some(p) = parse_file_uri(trimmed) {
        return p.canonicalize().unwrap_or(p);
    }

    let entries = list_registered_repos(codegraph_home);
    if let Some(by_id) = entries.iter().find(|e| e.repo_id == trimmed) {
        return PathBuf::from(&by_id.repo_root);
    }
    let name_matches: Vec<&RepoRegistryEntry> = entries
        .iter()
        .filter(|e| e.repo_name.eq_ignore_ascii_case(trimmed))
        .collect();
    if name_matches.len() == 1 {
        return PathBuf::from(&name_matches[0].repo_root);
    }

    let candidate = PathBuf::from(trimmed);
    let abs = if candidate.is_absolute() {
        candidate
    } else {
        default_root.join(candidate)
    };
    abs.canonicalize().unwrap_or(abs)
}

/// Stores canonical repository metadata into SQLite `meta`, ensures `.git/info/exclude` is set,
/// auto-indexes an empty database on first access, and updates the device-wide registry.
pub fn ensure_repo_bootstrapped(
    identity: &RepoIdentity,
    store: &mut GraphStore,
    codegraph_home: &Path,
) -> Result<bool> {
    store.set_meta("repo_id", &identity.repo_id)?;
    store.set_meta("repo_name", &identity.repo_name)?;
    store.set_meta("repo_root", &identity.repo_root.to_string_lossy())?;
    store.set_meta("storage_mode", identity.storage_mode.as_str())?;

    if identity.storage_mode == StorageMode::Local {
        let _ = ensure_git_info_exclude(&identity.repo_root);
    }

    let ann_yaml = identity.repo_root.join(".codegraph/annotations.yaml");
    if ann_yaml.exists() {
        let _ = store.import_annotations_yaml(&ann_yaml);
    }

    let stats_before = store.stats()?;
    let mut bootstrapped = false;
    if stats_before.files == 0 && !discover_source_files(&identity.repo_root).is_empty() {
        let _ = index_repository(&identity.repo_root, store, true)?;
        let _ = run_adaptive_enrichment(&identity.repo_root, store, None)?;
        bootstrapped = true;
    }

    let stats_after = store.stats()?;
    let _ = register_repo(codegraph_home, identity, &stats_after);
    Ok(bootstrapped)
}

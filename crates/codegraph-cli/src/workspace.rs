use crate::pipeline::run_adaptive_enrichment;
use crate::state_file::{read_state, update_state};
use anyhow::{anyhow, bail, Result};
use codegraph_parser::{discover_source_files, index_repository};
use codegraph_store::{unix_now, GraphStats, GraphStore};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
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
    let named = |key| std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from);
    named("HOME")
        .or_else(|| named("USERPROFILE"))
        .or_else(std::env::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The root of a project that may be indexed. Every entry point (MCP, HTTP, CLI and hooks) needs one to
/// open a database, and can only get one through the checks in this type's constructors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRoot(PathBuf);

impl RepoRoot {
    /// The project that `path` belongs to.
    pub fn locate(path: &Path) -> Result<Self> {
        let path = path
            .canonicalize()
            .map_err(|_| anyhow!("`{}` does not exist", path.display()))?;
        let root = find_repo_root(&path);
        if is_too_broad_to_index(&root) {
            bail!(
                "{} is not a project folder. Open a project, or pass `repo` (MCP) or `--repo <path>` (CLI)",
                root.display()
            );
        }
        Ok(Self(root))
    }

    /// The project that a `repo` argument names: a `file://` URI, a `repo_id`, a unique `repo_name`, or
    /// a path, which may be relative to `base`.
    pub fn from_reference(reference: &str, base: &Path, codegraph_home: &Path) -> Result<Self> {
        let reference = reference.trim();
        if reference.is_empty() {
            return Self::locate(base);
        }
        if let Some(path) = parse_file_uri(reference) {
            return Self::locate(&path);
        }

        let registered = list_registered_repos(codegraph_home);
        if let Some(entry) = registered.iter().find(|e| e.repo_id == reference) {
            return Self::locate(Path::new(&entry.repo_root));
        }
        // Several entries can lead to one project, and a deleted project can't be meant
        let mut named: Vec<Self> = registered
            .iter()
            .filter(|e| e.repo_name.eq_ignore_ascii_case(reference))
            .filter_map(|e| Self::locate(Path::new(&e.repo_root)).ok())
            .collect();
        named.sort_by(|a, b| a.0.cmp(&b.0));
        named.dedup();

        let path = base.join(reference);
        match named.as_slice() {
            [only] => Ok(only.clone()),
            [] if !path.exists() => bail!(
                "`{reference}` is not an indexed project, and {} does not exist. Call `list_repos` or pass a full path",
                path.display()
            ),
            [_, ..] if !path.is_dir() => {
                let choices: Vec<String> = named
                    .iter()
                    .map(|r| format!("{} ({})", compute_repo_id(&r.0), r.0.display()))
                    .collect();
                bail!(
                    "ambiguous repository name `{reference}` matches multiple indexed repositories: {}. Pass the exact `repo_id` or full path instead.",
                    choices.join(", ")
                )
            }
            _ => Self::locate(&path),
        }
    }

    /// The project that `--repo` or `CODEGRAPH_REPO` names. An existing path comes first, as in every
    /// other command-line tool.
    pub fn from_cli(repo: &Path, codegraph_home: &Path) -> Result<Self> {
        if repo.exists() {
            return Self::locate(repo);
        }
        Self::from_reference(&repo.to_string_lossy(), Path::new("."), codegraph_home)
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

/// Walks upward from `start` to the nearest folder with `.git`, or outside git, with `.codegraph`.
///
/// Inside a git repo, a nested `.codegraph` only marks a project when somebody put settings or notes
/// in it. One that holds nothing but a database was left there by an index of a subfolder.
pub fn find_repo_root(start: &Path) -> PathBuf {
    let base = start.canonicalize().unwrap_or_else(|_| start.to_path_buf());
    let base = if base.is_file() { base.parent().unwrap_or(&base).to_path_buf() } else { base };
    let canonical = |p: PathBuf| p.canonicalize().unwrap_or(p);
    let device_home = canonical(default_codegraph_home());

    let mut database_only = None;
    // A folder below `~` stays its own project when `~` is a git repo for dotfiles
    for dir in base.ancestors().take_while(|dir| !is_too_broad_to_index(dir)) {
        let marker = dir.join(".codegraph");
        if marker.is_dir() && canonical(marker.clone()) != device_home {
            if has_project_files(&marker) {
                return dir.to_path_buf();
            }
            database_only.get_or_insert(dir);
        }
        if dir.join(".git").exists() {
            return dir.to_path_buf();
        }
    }
    database_only.unwrap_or(&base).to_path_buf()
}

fn has_project_files(marker: &Path) -> bool {
    fs::read_dir(marker)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .any(|name| !name.starts_with("graph.db") && !name.starts_with('.'))
}

/// True for the filesystem root, the home directory and the folders above it, such as `/Users`.
pub fn is_too_broad_to_index(root: &Path) -> bool {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let home = user_home_dir();
    let home = home.canonicalize().unwrap_or(home);
    home.starts_with(&root) || root.parent().is_none()
}

pub fn build_repo_identity(
    repo_root: &RepoRoot,
    custom_db: Option<&Path>,
    storage_mode: StorageMode,
    codegraph_home: &Path,
) -> RepoIdentity {
    let canonical = repo_root.0.clone();
    let repo_id = compute_repo_id(&canonical);
    let repo_name = canonical
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("repo")
        .to_string();

    let db_path = if let Some(custom) = custom_db {
        // The registry hands it to processes that run elsewhere
        std::path::absolute(custom).unwrap_or_else(|_| custom.to_path_buf())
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

/// Resolves the Git admin directory for `<repo>/.git`, handling both standard repositories
/// (where `.git` is a directory) and Git worktrees / submodules (where `.git` is a `gitdir:` file).
/// For worktrees with a `commondir` pointer, returns the common git directory so `info/exclude`
/// applies cleanly to the worktree.
fn resolve_git_exclude_dir(repo_root: &Path) -> Option<PathBuf> {
    let dot_git = repo_root.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    if dot_git.is_file() {
        let raw = fs::read_to_string(&dot_git).ok()?;
        let line = raw.lines().find(|l| l.trim_start().starts_with("gitdir:"))?;
        let target = line.trim_start().strip_prefix("gitdir:")?.trim();
        if target.is_empty() {
            return None;
        }
        let target_path = PathBuf::from(target);
        let git_dir = if target_path.is_absolute() {
            target_path
        } else {
            repo_root.join(target_path)
        };
        let git_dir = git_dir.canonicalize().unwrap_or(git_dir);
        // Git worktrees share `info/exclude` inside the common git dir (`commondir`).
        let commondir_file = git_dir.join("commondir");
        if commondir_file.is_file() {
            if let Ok(common_rel) = fs::read_to_string(&commondir_file) {
                let common_rel = common_rel.trim();
                if !common_rel.is_empty() {
                    let cp = PathBuf::from(common_rel);
                    let common = if cp.is_absolute() { cp } else { git_dir.join(cp) };
                    let common = common.canonicalize().unwrap_or(common);
                    if common.is_dir() {
                        return Some(common);
                    }
                }
            }
        }
        if git_dir.is_dir() {
            return Some(git_dir);
        }
    }
    None
}

/// Appends `.codegraph/graph.db*` to `<git-common-dir>/info/exclude` if the repo is a git
/// repository (including worktrees and submodules), keeping `git status` clean without modifying
/// the repo's tracked `.gitignore`.
pub fn ensure_git_info_exclude(repo_root: &Path) -> Result<bool> {
    let Some(git_dir) = resolve_git_exclude_dir(repo_root) else {
        return Ok(false);
    };
    let info_dir = git_dir.join("info");
    fs::create_dir_all(&info_dir)?;
    let mut file = fs::OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(info_dir.join("exclude"))?;
    let mut existing = Vec::new();
    file.read_to_end(&mut existing)?;
    let marker = ".codegraph/graph.db*";
    if existing.split(|b| *b == b'\n').any(|line| line.trim_ascii() == marker.as_bytes()) {
        return Ok(false);
    }
    let line_break = if existing.is_empty() || existing.ends_with(b"\n") { "" } else { "\n" };
    file.write_all(
        format!("{line_break}# CodeGraph local SQLite WAL database\n{marker}\n").as_bytes(),
    )?;
    Ok(true)
}

fn registry_path(codegraph_home: &Path) -> PathBuf {
    codegraph_home.join("registry.json")
}

/// Registers or updates a repository entry in the device-wide registry (`~/.codegraph/registry.json`).
/// The project works without its entry, so a failure is only reported.
pub fn register_repo(codegraph_home: &Path, identity: &RepoIdentity, stats: &GraphStats) {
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
    let saved = update_state(&registry_path(codegraph_home), |reg: &mut RepoRegistryFile| {
        reg.version = 1;
        reg.repos.insert(entry.repo_id.clone(), entry);
        ((), true)
    });
    if let Err(e) = saved {
        eprintln!("[codegraph] warning: this project is missing from the list of projects: {e:#}");
    }
}

pub fn list_registered_repos(codegraph_home: &Path) -> Vec<RepoRegistryEntry> {
    let reg: RepoRegistryFile = read_state(&registry_path(codegraph_home));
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
    update_state(&registry_path(codegraph_home), |reg: &mut RepoRegistryFile| {
        let before = reg.repos.len();
        reg.repos.retain(|_, entry| Path::new(&entry.repo_root).is_dir());
        let removed = before - reg.repos.len();
        (removed, removed > 0)
    })
}

/// Parses a `file://` URI (as sent by MCP `roots/list`) into a local filesystem `PathBuf`.
pub fn parse_file_uri(uri: &str) -> Option<PathBuf> {
    let stripped = uri.strip_prefix("file://")?;
    let stripped = stripped.strip_prefix("localhost").filter(|p| p.starts_with('/')).unwrap_or(stripped);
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

/// Opens a project's database, and indexes the project if that never happened. The flag says whether it did.
pub fn open_repo(identity: &RepoIdentity, codegraph_home: &Path) -> Result<(GraphStore, bool)> {
    let mut store = GraphStore::open(&identity.db_path)?;
    let is_new = bootstrap_repo(identity, &mut store, codegraph_home)?;
    Ok((store, is_new))
}

fn bootstrap_repo(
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
    register_repo(codegraph_home, identity, &stats_after);
    Ok(bootstrapped)
}

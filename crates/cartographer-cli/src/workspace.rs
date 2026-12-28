//! Which project a path belongs to, where its database is, and the list of all projects on the device.

use crate::http::percent_decode;
use crate::pipeline::run_adaptive_enrichment;
use crate::state_file::{read_state, update_state};
use anyhow::{anyhow, bail, Result};
use cartographer_graph::{replace_file, sync_annotations};
use cartographer_parser::{discover_source_files, index_repository};
use cartographer_store::names::{dir_in, env_var, project_path, OLD_DIR};
use cartographer_store::{unix_now, GraphStats, GraphStore};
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
        if env_var("STORAGE").is_some_and(|mode| mode.eq_ignore_ascii_case("central")) {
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

impl RepoIdentity {
    /// Notes in the database whose it is.
    pub fn save(&self, store: &GraphStore) -> Result<()> {
        store.set_meta("repo_id", &self.repo_id)?;
        store.set_meta("repo_name", &self.repo_name)?;
        store.set_meta("repo_root", &self.repo_root.to_string_lossy())?;
        store.set_meta("storage_mode", self.storage_mode.as_str())
    }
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

/// The folder that all projects on the device share (`CARTOGRAPHER_HOME` or `~/.cartographer`).
pub fn default_cartographer_home() -> PathBuf {
    env_var("HOME").map(PathBuf::from).unwrap_or_else(|| {
        let home = user_home_dir();
        home.join(dir_in(&home))
    })
}

fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    if let Some(stripped) = path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        if !stripped.starts_with("UNC\\") {
            return PathBuf::from(stripped);
        }
    }
    path
}

/// The path without links and `..`, or as it is when nothing is there.
pub(crate) fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().map(strip_verbatim_prefix).unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn repo_name(root: &Path) -> &str {
    root.file_name().and_then(|name| name.to_str()).unwrap_or("repo")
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
            .map(strip_verbatim_prefix)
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
    pub fn from_reference(reference: &str, base: &Path, cartographer_home: &Path) -> Result<Self> {
        let reference = reference.trim();
        if reference.is_empty() {
            return Self::locate(base);
        }
        if let Some(path) = parse_file_uri(reference) {
            return Self::locate(&path);
        }

        let registered = list_registered_repos(cartographer_home);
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

    /// The project that `--repo` or `CARTOGRAPHER_REPO` names. An existing path comes first, as in every
    /// other command-line tool.
    pub fn from_cli(repo: &Path, cartographer_home: &Path) -> Result<Self> {
        if repo.exists() {
            return Self::locate(repo);
        }
        Self::from_reference(&repo.to_string_lossy(), Path::new("."), cartographer_home)
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

/// Walks upward from `start` to the nearest folder with `.git`, or outside git, with `.cartographer`.
///
/// Inside a git repo, a nested `.cartographer` only marks a project when somebody put settings or notes
/// in it. One that holds nothing but a database was left there by an index of a subfolder.
pub fn find_repo_root(start: &Path) -> PathBuf {
    let base = canonical(start);
    let base = if base.is_file() { base.parent().unwrap_or(&base).to_path_buf() } else { base };
    let device_home = canonical(&default_cartographer_home());

    let mut database_only = None;
    // A folder below `~` stays its own project when `~` is a git repo for dotfiles
    for dir in base.ancestors().take_while(|dir| !is_too_broad_to_index(dir)) {
        let marker = dir.join(dir_in(dir));
        if marker.is_dir() && canonical(&marker) != device_home {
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
    let root = canonical(root);
    canonical(&user_home_dir()).starts_with(&root) || root.parent().is_none()
}

pub fn build_repo_identity(
    repo_root: &RepoRoot,
    custom_db: Option<&Path>,
    storage_mode: StorageMode,
    cartographer_home: &Path,
) -> RepoIdentity {
    let root = repo_root.0.clone();
    let repo_id = compute_repo_id(&root);

    let db_path = if let Some(custom) = custom_db {
        // The registry hands it to processes that run elsewhere
        std::path::absolute(custom).unwrap_or_else(|_| custom.to_path_buf())
    } else {
        match storage_mode {
            StorageMode::Local => project_path(&root, "graph.db"),
            StorageMode::Central => cartographer_home
                .join("repos")
                .join(&repo_id)
                .join("graph.db"),
        }
    };

    RepoIdentity {
        repo_id,
        repo_name: repo_name(&root).to_string(),
        repo_root: root,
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
        let git_dir = canonical(&git_dir);
        // Git worktrees share `info/exclude` inside the common git dir (`commondir`).
        let commondir_file = git_dir.join("commondir");
        if commondir_file.is_file() {
            if let Ok(common_rel) = fs::read_to_string(&commondir_file) {
                let common_rel = common_rel.trim();
                if !common_rel.is_empty() {
                    let cp = PathBuf::from(common_rel);
                    let common = if cp.is_absolute() { cp } else { git_dir.join(cp) };
                    let common = canonical(&common);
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

/// Ends the comment above our line in `info/exclude`. The product's name before it changed once.
const EXCLUDE_NOTE: &str = " local SQLite WAL database";

/// Appends `.cartographer/graph.db*` to `<git-common-dir>/info/exclude` if the repo is a git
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
    let marker = format!("{}/graph.db*", dir_in(repo_root));
    if existing.split(|b| *b == b'\n').any(|line| line.trim_ascii() == marker.as_bytes()) {
        return Ok(false);
    }
    let line_break = if existing.is_empty() || existing.ends_with(b"\n") { "" } else { "\n" };
    file.write_all(
        format!("{line_break}# The Cartographer{EXCLUDE_NOTE}\n{marker}\n").as_bytes(),
    )?;
    Ok(true)
}

/// Removes the line for the old project folder, with the comment that shows that we wrote it.
pub(crate) fn drop_old_git_exclude(repo_root: &Path) -> Result<bool> {
    let Some(git_dir) = resolve_git_exclude_dir(repo_root) else { return Ok(false) };
    let path = git_dir.join("info/exclude");
    let Ok(text) = fs::read_to_string(&path) else { return Ok(false) };
    let old = format!("{OLD_DIR}/graph.db*");
    let mut kept: Vec<&str> = Vec::new();
    for line in text.split_inclusive('\n') {
        let is_note = |above: &&str| above.starts_with('#') && above.trim_end().ends_with(EXCLUDE_NOTE);
        if line.trim() == old && kept.last().is_some_and(is_note) {
            kept.pop();
        } else {
            kept.push(line);
        }
    }
    let kept = kept.concat();
    if kept == text {
        return Ok(false);
    }
    replace_file(&path, &kept)?;
    Ok(true)
}

fn registry_path(cartographer_home: &Path) -> PathBuf {
    cartographer_home.join("registry.json")
}

/// Registers or updates a repository entry in the device-wide registry (`~/.cartographer/registry.json`).
/// The project works without its entry, so a failure is only reported.
pub fn register_repo(cartographer_home: &Path, identity: &RepoIdentity, stats: &GraphStats) {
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
    let saved = update_state(&registry_path(cartographer_home), |reg: &mut RepoRegistryFile| {
        reg.version = 1;
        reg.repos.insert(entry.repo_id.clone(), entry);
        ((), true)
    });
    if let Err(e) = saved {
        eprintln!("[the-cartographer] warning: this project is missing from the list of projects: {e:#}");
    }
}

pub fn list_registered_repos(cartographer_home: &Path) -> Vec<RepoRegistryEntry> {
    let reg: RepoRegistryFile = read_state(&registry_path(cartographer_home));
    let mut entries: Vec<RepoRegistryEntry> = reg.repos.into_values().collect();
    entries.sort_by(|a, b| {
        b.last_indexed_at
            .cmp(&a.last_indexed_at)
            .then_with(|| a.repo_name.cmp(&b.repo_name))
    });
    entries
}

/// Removes registry entries whose repository root directory no longer exists on disk.
pub fn prune_missing_repos(cartographer_home: &Path) -> Result<usize> {
    update_state(&registry_path(cartographer_home), |reg: &mut RepoRegistryFile| {
        let before = reg.repos.len();
        reg.repos.retain(|_, entry| Path::new(&entry.repo_root).is_dir());
        let removed = before - reg.repos.len();
        (removed, removed > 0)
    })
}

/// Corrects the entries of databases that moved along with the folder `old`. Says whether there were any.
pub(crate) fn move_registered_databases(cartographer_home: &Path, old: &Path, new: &Path) -> Result<bool> {
    let moved = |entry: &RepoRegistryEntry| Path::new(&entry.db_path).strip_prefix(old).ok().map(|rest| new.join(rest));
    if !list_registered_repos(cartographer_home).iter().any(|entry| moved(entry).is_some()) {
        return Ok(false);
    }
    update_state(&registry_path(cartographer_home), |reg: &mut RepoRegistryFile| {
        for entry in reg.repos.values_mut() {
            if let Some(db_path) = moved(entry) {
                entry.db_path = db_path.to_string_lossy().into_owned();
            }
        }
        (true, true)
    })
}

/// Parses a `file://` URI (as sent by MCP `roots/list`) into a local filesystem `PathBuf`.
pub fn parse_file_uri(uri: &str) -> Option<PathBuf> {
    let stripped = uri.strip_prefix("file://")?;
    let stripped = stripped.strip_prefix("localhost").filter(|p| p.starts_with('/')).unwrap_or(stripped);
    let decoded = percent_decode(stripped);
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

/// Opens a project's database, and indexes the project if that never happened. The flag says whether it did.
pub fn open_repo(identity: &RepoIdentity, cartographer_home: &Path) -> Result<(GraphStore, bool)> {
    let mut store = GraphStore::open(&identity.db_path)?;
    let is_new = bootstrap_repo(identity, &mut store, cartographer_home)?;
    Ok((store, is_new))
}

/// Without its latest notes, the graph can still answer everything else.
pub fn sync_annotations_or_warn(repo_root: &Path, store: &mut GraphStore) {
    if let Err(e) = sync_annotations(repo_root, store) {
        eprintln!("[the-cartographer] warning: {e:#}");
    }
}

fn bootstrap_repo(
    identity: &RepoIdentity,
    store: &mut GraphStore,
    cartographer_home: &Path,
) -> Result<bool> {
    identity.save(store)?;

    // With a central database too, because the lock of the notes lies beside them
    let _ = ensure_git_info_exclude(&identity.repo_root);
    sync_annotations_or_warn(&identity.repo_root, store);

    let is_new = store.stats()?.files == 0 && !discover_source_files(&identity.repo_root).is_empty();
    if is_new {
        index_repository(&identity.repo_root, store, true)?;
        // As after a later edit, the code can be answered for without the rest
        if let Err(e) = run_adaptive_enrichment(&identity.repo_root, store, None) {
            eprintln!("[the-cartographer] warning: enrichment failed: {e:#}");
        }
    }
    register_repo(cartographer_home, identity, &store.stats()?);
    Ok(is_new)
}

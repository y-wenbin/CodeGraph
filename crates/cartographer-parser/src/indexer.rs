use crate::deep_stack::on_deep_stack;
use crate::design_extract::{
    is_prototype_file, DesignExtractConfig, DESIGN_TOKEN_FILES,
};
use crate::extract::{file_node_id, parse_source_file};
use crate::git::{current_git_head, is_any_tracked, mine_git_signals};
use crate::lang::{is_ambiguous, Language, DECIDING_CHARS};
use crate::resolve::{parsed_file_to_refs, resolve_cross_file_refs};
use crate::source::{decode_source, read_source_prefix};
use anyhow::Result;
use cartographer_store::names::{self, project_file, project_path};
use cartographer_store::{unix_now, FileRefRecord, GraphStore, IndexedFile, UnreadCause, UnreadLines};
use ignore::{DirEntry, WalkBuilder};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::Metadata;
use std::path::{Path, PathBuf, MAIN_SEPARATOR};
use std::time::{Instant, UNIX_EPOCH};

/// The version of the rules that turn a source file into nodes and references. A database that was built with
/// lower ones parses every file again, so raise it once per release in which unchanged files give another graph.
const EXTRACTION_RULES: u32 = 7;
const GIT_SIGNALS_PENDING: &str = "git_signals_pending";
const GIT_SIGNALS_MINED: &str = "git_signals_mined";
/// What the enrichment reads in the project folder, besides the source files, the prototypes and the configuration
const ENRICHMENT_INPUTS: [&str; 4] = [names::PRODUCT_MANIFEST, "knowledge.yaml", names::SYNCED_DESIGNS, "scip.json"];

/// A file whose current text is not, or not fully, in the graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedFile {
    pub path: String,
    pub reason: String,
    /// Set when the graph has the current text, except for some lines
    #[serde(skip)]
    pub unread: Option<UnreadCause>,
}

impl FailedFile {
    fn new(path: &str, reason: String) -> Self {
        Self { path: path.to_string(), reason, unread: None }
    }

    /// For a file of `loc` lines.
    pub fn partly_read(path: String, loc: i64, unread: &UnreadLines) -> Self {
        Self { path, reason: unread.reason(loc), unread: Some(unread.cause) }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexReport {
    pub files_scanned: usize,
    pub files_indexed: usize,
    pub files_skipped_cached: usize,
    pub files_deleted: usize,
    /// The graph still shows what they contained before, if it ever read them
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_failed: Vec<FailedFile>,
    /// Some files' routes, tables, UI, designs or tickets are out of date
    #[serde(default)]
    pub needs_enrichment: bool,
    pub nodes_total: usize,
    pub edges_total: usize,
    pub git_head: String,
    pub git_co_change_edges: usize,
    pub elapsed_ms: u128,
}

struct IndexOptions {
    max_file_bytes: u64,
    diff_hunk_commits: usize,
    prototype_dirs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DiscoveredFile {
    rel_path: String,
    abs_path: PathBuf,
    lang: Language,
    mtime_ns: i64,
    /// `None` without readable metadata
    disk_stamp: Option<String>,
}

/// Generated and minified files are larger
const DEFAULT_MAX_FILE_BYTES: u64 = 1_048_576;
const DEFAULT_DIFF_HUNK_COMMITS: usize = 200;
const GIT_HISTORY_COMMITS: usize = 300;
const PARSE_BATCH_SIZE: usize = 256;
const MAX_CHAR_BYTES: u64 = 4;

#[derive(Debug, Default, Deserialize)]
struct PartialRepoConfig {
    #[serde(default)]
    index: PartialIndexConfig,
    #[serde(default)]
    tickets: PartialTicketConfig,
    #[serde(default)]
    designs: PartialDesignConfig,
}

#[derive(Debug, Default, Deserialize)]
struct PartialIndexConfig {
    max_file_bytes: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
struct PartialTicketConfig {
    diff_hunk_commits: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
struct PartialDesignConfig {
    prototype_dirs: Option<Vec<String>>,
}

/// The options in the configuration of a repository. One that is missing or can't be read gives the defaults.
fn load_index_options(repo_root: &Path) -> IndexOptions {
    let text = std::fs::read_to_string(project_path(repo_root, names::CONFIG)).unwrap_or_default();
    let config: PartialRepoConfig = serde_yaml::from_str(&text).unwrap_or_default();
    IndexOptions {
        max_file_bytes: config.index.max_file_bytes.filter(|limit| *limit > 0).unwrap_or(DEFAULT_MAX_FILE_BYTES),
        diff_hunk_commits: config.tickets.diff_hunk_commits.unwrap_or(DEFAULT_DIFF_HUNK_COMMITS),
        prototype_dirs: config.designs.prototype_dirs.unwrap_or_else(|| DesignExtractConfig::default().prototype_dirs),
    }
}

fn is_minified_or_generated(rel_path: &str) -> bool {
    let path = rel_path.to_ascii_lowercase();
    [".min.js", ".min.mjs", ".bundle.js", ".chunk.js"].iter().any(|end| path.ends_with(end))
}

/// All files that neither git nor `.cartographerignore`, also under its old name, ignores.
pub(crate) fn walk_repo(repo_root: &Path) -> impl Iterator<Item = DirEntry> {
    WalkBuilder::new(repo_root)
        .hidden(true)
        .parents(false)
        .ignore(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(true)
        .require_git(false)
        .add_custom_ignore_filename(names::OLD_IGNORE_FILE)
        .add_custom_ignore_filename(names::IGNORE_FILE)
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            let name = entry.file_name().to_string_lossy();
            !matches!(
                name.as_ref(),
                ".git"
                    | names::DIR
                    | names::OLD_DIR
                    | "target"
                    | "node_modules"
                    | "__pycache__"
                    | ".venv"
                    | "dist"
                    | "build"
                    | "vendor"
            )
        })
        .build()
        .flatten()
        .filter(|entry| entry.file_type().is_some_and(|t| t.is_file()))
}

pub(crate) fn relative_path(repo_root: &Path, path: &Path) -> Option<String> {
    Some(path.strip_prefix(repo_root).ok()?.to_string_lossy().replace(MAIN_SEPARATOR, "/"))
}

/// Another text whenever the file changes. The modification time alone misses edits by tools that restore
/// it. On Unix, no tool can set the time of the last change of the file or its metadata. On platforms
/// without an unforgeable change time (such as Windows), return `None` so callers verify content hashes.
fn disk_stamp(meta: &Metadata) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(format!("{}:{}:{}.{}", mtime_ns(meta), meta.len(), meta.ctime(), meta.ctime_nsec()))
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        None
    }
}

pub(crate) fn mtime_ns(meta: &Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i64)
}

/// [`disk_stamp`] with the path, or a content hash when the OS has no unforgeable change time.
/// `None` without a file.
fn file_stamp(repo_root: &Path, rel_path: &str) -> Option<String> {
    let abs = repo_root.join(rel_path);
    let meta = std::fs::metadata(&abs).ok()?;
    let stamp = match disk_stamp(&meta) {
        Some(stamp) => stamp,
        None => blake3::hash(&std::fs::read(&abs).ok()?).to_hex().to_string(),
    };
    Some(format!("{rel_path}:{stamp}"))
}

/// The files that [`index_repository`] reads.
pub fn discover_source_files(repo_root: &Path) -> Vec<DiscoveredFile> {
    let opts = load_index_options(repo_root);
    discover_files(repo_root, &opts).sources
}

struct RepoFiles {
    sources: Vec<DiscoveredFile>,
    too_large: Vec<FailedFile>,
    /// Paths of design prototypes. Some are sources too.
    prototypes: Vec<String>,
    go_modules: Vec<FileRefRecord>,
}

/// What a `go.mod` calls its folder in the imports of Go files.
fn go_module(rel_path: String, path: &Path) -> Option<FileRefRecord> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = text.lines().zip(1..);
    let (name, line) = lines.find_map(|(text, line)| Some((text.trim().strip_prefix("module ")?, line)))?;
    let name = name.split("//").next().unwrap_or(name).trim().trim_matches('"');
    Some(FileRefRecord {
        src_id: file_node_id(&rel_path),
        file_path: rel_path,
        ref_kind: "module".to_string(),
        target_name: name.to_string(),
        extra: String::new(),
        line,
        flags: 0,
    })
}

fn discover_files(repo_root: &Path, opts: &IndexOptions) -> RepoFiles {
    let mut out = Vec::new();
    let mut too_large = Vec::new();
    let mut prototypes = Vec::new();
    let mut go_modules = Vec::new();
    for entry in walk_repo(repo_root) {
        let abs = entry.path().to_path_buf();
        let Some(rel_path) = relative_path(repo_root, &abs) else {
            continue;
        };
        if is_prototype_file(&rel_path, &opts.prototype_dirs) {
            prototypes.push(rel_path.clone());
        }
        if entry.file_name() == "go.mod" {
            go_modules.extend(go_module(rel_path, &abs));
            continue;
        }
        let Some(mut lang) = Language::from_path(&abs) else {
            continue;
        };
        if is_minified_or_generated(&rel_path) {
            continue;
        }
        let meta = std::fs::metadata(&abs).ok();
        let size = meta.as_ref().map_or(0, Metadata::len);
        if size > opts.max_file_bytes {
            let limit = opts.max_file_bytes;
            let reason = format!("it has {size} bytes, more than `index.max_file_bytes` ({limit})");
            too_large.push(FailedFile::new(&rel_path, reason));
            continue;
        }
        if is_ambiguous(&abs) {
            // Without a readable start, the indexer reports or skips the file
            if let Some(start) = read_source_prefix(&abs, MAX_CHAR_BYTES * DECIDING_CHARS as u64) {
                match Language::from_path_and_content(&abs, &start) {
                    Some(refined) => lang = refined,
                    None => continue,
                }
            }
        }
        out.push(DiscoveredFile {
            rel_path,
            abs_path: abs,
            lang,
            mtime_ns: meta.as_ref().map_or(0, mtime_ns),
            disk_stamp: meta.as_ref().and_then(disk_stamp),
        });
    }
    out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    too_large.sort_by(|a, b| a.path.cmp(&b.path));
    prototypes.sort();
    go_modules.sort_by(|a, b| a.file_path.cmp(&b.file_path));
    RepoFiles { sources: out, too_large, prototypes, go_modules }
}

/// Edits of the manifests, the designs and the configuration need no code change to be noticed.
fn check_enrichment_inputs(repo_root: &Path, store: &mut GraphStore, prototypes: &[String]) -> Result<()> {
    let project_files = ENRICHMENT_INPUTS.map(|name| project_file(repo_root, name));
    let inputs = project_files.iter().map(String::as_str).chain(DESIGN_TOKEN_FILES);
    let stamps: Vec<String> = inputs
        .chain(prototypes.iter().map(String::as_str))
        .filter_map(|path| file_stamp(repo_root, path))
        .collect();
    store.check_enrichment_input("enrichment_inputs", &stamps.join("\n"), false)?;
    // Its URL patterns decide what counts as a design in any file
    let config = file_stamp(repo_root, &project_file(repo_root, names::CONFIG)).unwrap_or_default();
    store.check_enrichment_input("enrichment_config", &config, true)
}

/// Full or incremental index of a repository into SQLite WAL + FTS5.
/// Reads `.cartographer/config.yaml` (`index.max_file_bytes`, `tickets.diff_hunk_commits`) when present.
/// Unchanged files (same size and times on disk, or same `blake3` content hash) are skipped automatically.
pub fn index_repository(
    repo_root: &Path,
    store: &mut GraphStore,
    include_git_signals: bool,
) -> Result<IndexReport> {
    let t0 = Instant::now();
    let opts = load_index_options(repo_root);
    let RepoFiles { sources: discovered, too_large, prototypes, go_modules } = discover_files(repo_root, &opts);
    store.follow_project_dir(names::dir_in(repo_root))?;
    store.apply_extraction_rules(EXTRACTION_RULES)?;
    store.replace_modules(&go_modules)?;
    check_enrichment_inputs(repo_root, store, &prototypes)?;
    if include_git_signals {
        store.set_meta(GIT_SIGNALS_PENDING, "1")?;
    }
    let existing = store.list_disk_stamps()?;

    let discovered_set: HashSet<&str> = discovered.iter().map(|d| d.rel_path.as_str()).collect();
    let mut files_deleted = 0usize;
    for old_path in existing.keys() {
        if !discovered_set.contains(old_path.as_str()) {
            store.delete_file(old_path)?;
            files_deleted += 1;
        }
    }

    let mut dirty: Vec<(&DiscoveredFile, String)> = Vec::new();
    let mut touched: Vec<(&str, &str)> = Vec::new();
    let mut files_skipped_cached = 0usize;
    let mut files_failed: Vec<FailedFile> = Vec::new();
    for df in &discovered {
        let known = existing.get(&df.rel_path);
        if known.is_some_and(|(stamp, _)| Some(stamp) == df.disk_stamp.as_ref()) {
            files_skipped_cached += 1;
            continue;
        }
        let bytes = match std::fs::read(&df.abs_path) {
            Ok(bytes) => bytes,
            Err(e) => {
                files_failed.push(FailedFile::new(&df.rel_path, e.to_string()));
                continue;
            }
        };
        let Some(content) = decode_source(bytes) else {
            if known.is_some() {
                store.delete_file(&df.rel_path)?;
                files_deleted += 1;
            }
            continue;
        };
        if known.is_some_and(|(_, hash)| blake3::hash(content.as_bytes()).to_hex().as_str() == hash) {
            touched.extend(df.disk_stamp.as_deref().map(|stamp| (df.rel_path.as_str(), stamp)));
            files_skipped_cached += 1;
            continue;
        }
        dirty.push((df, content));
    }
    if !touched.is_empty() {
        store.set_disk_stamps(touched)?;
    }
    // Deleting a file took its history along
    if store.get_meta(GIT_SIGNALS_MINED)?.is_some() {
        let new: Vec<&str> =
            dirty.iter().map(|(df, _)| df.rel_path.as_str()).filter(|path| !existing.contains_key(*path)).collect();
        if !new.is_empty() && is_any_tracked(repo_root, &new) {
            store.set_meta(GIT_SIGNALS_PENDING, "1")?;
        }
    }

    // Bounded batches keep peak memory flat on large repos
    let mut files_indexed = 0usize;
    for chunk in dirty.chunks(PARSE_BATCH_SIZE) {
        let parsed: Vec<_> = on_deep_stack(|| {
            chunk.par_iter().map(|(df, content)| parse_source_file(&df.rel_path, df.lang, content, df.mtime_ns)).collect()
        });
        let mut batch: Vec<IndexedFile> = Vec::with_capacity(parsed.len());
        for ((df, _), parsed) in chunk.iter().zip(parsed) {
            files_failed.extend(match &parsed {
                // Syntax errors are common while someone types, so only answers name them
                Ok(pf) => pf.unread.as_ref().filter(|unread| unread.cause == UnreadCause::TooDeep).map(|unread| {
                    FailedFile::partly_read(df.rel_path.clone(), pf.file.loc, unread)
                }),
                Err(e) => Some(FailedFile::new(&df.rel_path, e.to_string())),
            });
            batch.extend(parsed.ok().map(|pf| IndexedFile {
                refs: parsed_file_to_refs(&pf),
                file: pf.file,
                nodes: pf.nodes,
                edges: pf.local_edges,
                disk_stamp: df.disk_stamp.clone().unwrap_or_default(),
            }));
        }
        store.replace_files(&batch)?;
        files_indexed += batch.len();
    }
    for FailedFile { path, reason, .. } in &files_failed {
        eprintln!("[cartographer-parser] warning: could not fully index {path}: {reason}");
    }
    // Not a warning, because it would be repeated at every update
    files_failed.extend(too_large);

    // Always from the saved references of all files, so that an update gives the same graph as a new
    // index, and unchanged files are not parsed again
    while let Some(token) = store.stale_cross_file_edges()? {
        let resolved = resolve_cross_file_refs(&store.list_nodes()?, &store.list_file_refs()?);
        if store.replace_cross_file_edges(&token, &resolved.edges, &resolved.unresolved)? {
            break;
        }
    }

    // Also when an earlier index was interrupted before it got here
    let mut git_co_change_edges = 0;
    if store.get_meta(GIT_SIGNALS_PENDING)?.is_some() {
        git_co_change_edges = mine_git_signals(repo_root, store, GIT_HISTORY_COMMITS, opts.diff_hunk_commits)?;
        store.delete_meta(GIT_SIGNALS_PENDING)?;
        store.set_meta(GIT_SIGNALS_MINED, "1")?;
    }

    let git_head = current_git_head(repo_root);
    store.set_meta("git_head", &git_head)?;
    store.set_meta("indexed_at", &unix_now().to_string())?;

    let stats = store.stats()?;
    Ok(IndexReport {
        files_scanned: discovered.len(),
        files_indexed,
        files_skipped_cached,
        files_deleted,
        files_failed,
        needs_enrichment: store.is_enrichment_pending()?,
        nodes_total: stats.nodes,
        edges_total: stats.edges,
        git_head,
        git_co_change_edges,
        elapsed_ms: t0.elapsed().as_millis(),
    })
}

/// [`index_repository`] without the git history, which is fast enough to run before every query. Changed manifests
/// and prototypes set `needs_enrichment`.
pub fn sync_dirty_files(repo_root: &Path, store: &mut GraphStore) -> Result<IndexReport> {
    index_repository(repo_root, store, false)
}

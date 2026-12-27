use crate::design_extract::{
    is_prototype_file, DesignExtractConfig, DESIGN_TOKEN_FILES, SYNCED_DESIGNS_PATH,
};
use crate::extract::parse_source_file;
use crate::git::{current_git_head, mine_git_signals_with_hunk_limit};
use crate::lang::{Language, DECIDING_CHARS};
use crate::resolve::{parsed_file_to_refs, resolve_cross_file_edges_from_refs};
use crate::source::{read_source, read_source_prefix};
use anyhow::Result;
use codegraph_store::{unix_now, GraphStore, IndexedFile, PRODUCT_MANIFEST_PATH};
use ignore::{DirEntry, WalkBuilder};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

/// Raise this when unchanged files would give a different graph: every file is then parsed again.
const EXTRACTION_RULES: u32 = 5;
const GIT_SIGNALS_PENDING: &str = "git_signals_pending";
const CONFIG_PATH: &str = ".codegraph/config.yaml";
/// What the enrichment reads besides the source files, the prototypes and the configuration
const ENRICHMENT_INPUTS: [&str; 4] = [
    PRODUCT_MANIFEST_PATH,
    ".codegraph/knowledge.yaml",
    SYNCED_DESIGNS_PATH,
    ".codegraph/scip.json",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexReport {
    pub files_scanned: usize,
    pub files_indexed: usize,
    pub files_skipped_cached: usize,
    pub files_deleted: usize,
    /// Some files' routes, tables, UI, designs or tickets are out of date
    #[serde(default)]
    pub needs_enrichment: bool,
    pub nodes_total: usize,
    pub edges_total: usize,
    pub git_head: String,
    pub git_co_change_edges: usize,
    pub elapsed_ms: u128,
}

#[derive(Debug, Clone)]
pub struct IndexOptions {
    pub include_git_signals: bool,
    pub max_file_bytes: u64,
    pub diff_hunk_commits: usize,
    pub prototype_dirs: Vec<String>,
}

impl Default for IndexOptions {
    fn default() -> Self {
        Self {
            include_git_signals: true,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            diff_hunk_commits: DEFAULT_DIFF_HUNK_COMMITS,
            prototype_dirs: DesignExtractConfig::default().prototype_dirs,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DiscoveredFile {
    rel_path: String,
    abs_path: PathBuf,
    lang: Language,
    mtime_ns: i64,
}

const DEFAULT_MAX_FILE_BYTES: u64 = 1_048_576; // 1 MiB guard against generated/minified blobs
const DEFAULT_DIFF_HUNK_COMMITS: usize = 200;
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

fn load_repo_index_options(repo_root: &Path, include_git_signals: bool) -> IndexOptions {
    let mut opts = IndexOptions {
        include_git_signals,
        ..Default::default()
    };
    let cfg_path = repo_root.join(CONFIG_PATH);
    if let Ok(raw) = std::fs::read_to_string(&cfg_path) {
        if let Ok(parsed) = serde_yaml::from_str::<PartialRepoConfig>(&raw) {
            if let Some(limit) = parsed.index.max_file_bytes {
                if limit > 0 {
                    opts.max_file_bytes = limit;
                }
            }
            if let Some(commits) = parsed.tickets.diff_hunk_commits {
                opts.diff_hunk_commits = commits;
            }
            if let Some(dirs) = parsed.designs.prototype_dirs {
                opts.prototype_dirs = dirs;
            }
        }
    }
    opts
}

fn is_minified_or_generated(rel_path: &str) -> bool {
    let low = rel_path.to_ascii_lowercase();
    low.ends_with(".min.js")
        || low.ends_with(".min.mjs")
        || low.ends_with(".bundle.js")
        || low.ends_with(".chunk.js")
}

/// All files that neither git nor `.codegraphignore` ignores.
pub(crate) fn walk_repo(repo_root: &Path) -> impl Iterator<Item = DirEntry> {
    WalkBuilder::new(repo_root)
        .hidden(true)
        .parents(false)
        .ignore(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(true)
        .require_git(false)
        .add_custom_ignore_filename(".codegraphignore")
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            let name = entry.file_name().to_string_lossy();
            !matches!(
                name.as_ref(),
                ".git"
                    | ".codegraph"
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
    Some(path.strip_prefix(repo_root).ok()?.to_string_lossy().replace('\\', "/"))
}

fn mtime_ns(meta: &Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i64)
}

/// Another text whenever the file is written. `None` without a file.
fn file_stamp(repo_root: &Path, rel_path: &str) -> Option<String> {
    let meta = std::fs::metadata(repo_root.join(rel_path)).ok()?;
    Some(format!("{rel_path}:{}:{}", mtime_ns(&meta), meta.len()))
}

pub fn discover_source_files(repo_root: &Path) -> Vec<DiscoveredFile> {
    let opts = load_repo_index_options(repo_root, false);
    discover_files(repo_root, &opts).sources
}

pub fn discover_source_files_with_limit(
    repo_root: &Path,
    max_file_bytes: u64,
) -> Vec<DiscoveredFile> {
    let opts = IndexOptions { max_file_bytes, ..Default::default() };
    discover_files(repo_root, &opts).sources
}

struct RepoFiles {
    sources: Vec<DiscoveredFile>,
    /// Paths of design prototypes. Some are sources too.
    prototypes: Vec<String>,
}

fn discover_files(repo_root: &Path, opts: &IndexOptions) -> RepoFiles {
    let mut out = Vec::new();
    let mut prototypes = Vec::new();
    for entry in walk_repo(repo_root) {
        let abs = entry.path().to_path_buf();
        let Some(rel_path) = relative_path(repo_root, &abs) else {
            continue;
        };
        if is_prototype_file(&rel_path, &opts.prototype_dirs) {
            prototypes.push(rel_path.clone());
        }
        let Some(mut lang) = Language::from_path(&abs) else {
            continue;
        };
        if is_minified_or_generated(&rel_path) {
            continue;
        }
        let meta = std::fs::metadata(&abs).ok();
        if meta.as_ref().map(|m| m.len()).unwrap_or(0) > opts.max_file_bytes {
            continue;
        }
        let is_ambiguous = abs
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("m") || ext.eq_ignore_ascii_case("h"));
        if is_ambiguous {
            let refined = read_source_prefix(&abs, MAX_CHAR_BYTES * DECIDING_CHARS as u64)
                .and_then(|start| Language::from_path_and_content(&abs, &start));
            match refined {
                Some(refined) => lang = refined,
                None => continue,
            }
        }
        let mtime_ns = meta.as_ref().map_or(0, mtime_ns);

        out.push(DiscoveredFile {
            rel_path,
            abs_path: abs,
            lang,
            mtime_ns,
        });
    }
    out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    prototypes.sort();
    RepoFiles { sources: out, prototypes }
}

/// Edits of the manifests, the designs and the configuration need no code change to be noticed.
fn check_enrichment_inputs(repo_root: &Path, store: &mut GraphStore, prototypes: &[String]) -> Result<()> {
    let inputs = ENRICHMENT_INPUTS.into_iter().chain(DESIGN_TOKEN_FILES);
    let stamps: Vec<String> = inputs
        .chain(prototypes.iter().map(String::as_str))
        .filter_map(|path| file_stamp(repo_root, path))
        .collect();
    store.check_enrichment_input("enrichment_inputs", &stamps.join("\n"), false)?;
    // Its URL patterns decide what counts as a design in any file
    let config = file_stamp(repo_root, CONFIG_PATH).unwrap_or_default();
    store.check_enrichment_input("enrichment_config", &config, true)
}

/// Full or incremental index of a repository into SQLite WAL + FTS5.
/// Reads `.codegraph/config.yaml` (`index.max_file_bytes`, `tickets.diff_hunk_commits`) when present.
/// Unchanged files (same `mtime_ns` or same `blake3` content hash) are skipped automatically.
pub fn index_repository(
    repo_root: &Path,
    store: &mut GraphStore,
    include_git_signals: bool,
) -> Result<IndexReport> {
    let opts = load_repo_index_options(repo_root, include_git_signals);
    index_repository_with_options(repo_root, store, &opts)
}

/// Full or incremental index with explicit `IndexOptions`.
pub fn index_repository_with_options(
    repo_root: &Path,
    store: &mut GraphStore,
    opts: &IndexOptions,
) -> Result<IndexReport> {
    let t0 = Instant::now();
    let RepoFiles { sources: discovered, prototypes } = discover_files(repo_root, opts);
    store.apply_extraction_rules(EXTRACTION_RULES)?;
    check_enrichment_inputs(repo_root, store, &prototypes)?;
    if opts.include_git_signals {
        store.set_meta(GIT_SIGNALS_PENDING, "1")?;
    }
    let existing: HashMap<String, (i64, String)> = store
        .list_files()?
        .into_iter()
        .map(|f| (f.path, (f.mtime_ns, f.content_hash)))
        .collect();

    let discovered_set: HashSet<&str> = discovered.iter().map(|d| d.rel_path.as_str()).collect();
    let mut files_deleted = 0usize;
    for old_path in existing.keys() {
        if !discovered_set.contains(old_path.as_str()) {
            store.delete_file(old_path)?;
            files_deleted += 1;
        }
    }

    let mut dirty: Vec<(&DiscoveredFile, String)> = Vec::new();
    let mut files_skipped_cached = 0usize;
    for df in &discovered {
        let known = existing.get(&df.rel_path);
        if known.is_some_and(|(mtime, _)| *mtime == df.mtime_ns && *mtime != 0) {
            files_skipped_cached += 1;
            continue;
        }
        let Some(content) = read_source(&df.abs_path) else {
            if known.is_some() {
                store.delete_file(&df.rel_path)?;
                files_deleted += 1;
            }
            continue;
        };
        if known.is_some_and(|(_, hash)| blake3::hash(content.as_bytes()).to_hex().as_str() == hash) {
            files_skipped_cached += 1;
            continue;
        }
        dirty.push((df, content));
    }

    // Bounded batches keep peak memory flat on large repos
    let mut files_indexed = 0usize;
    for chunk in dirty.chunks(PARSE_BATCH_SIZE) {
        let batch: Vec<IndexedFile> = chunk
            .par_iter()
            .filter_map(|(df, content)| {
                match parse_source_file(&df.rel_path, df.lang, content, df.mtime_ns) {
                    Ok(pf) => Some(IndexedFile {
                        refs: parsed_file_to_refs(&pf),
                        file: pf.file,
                        nodes: pf.nodes,
                        edges: pf.local_edges,
                    }),
                    Err(e) => {
                        eprintln!("[codegraph-parser] warning: failed to parse {}: {e}", df.rel_path);
                        None
                    }
                }
            })
            .collect();
        store.replace_files(&batch)?;
        files_indexed += batch.len();
    }

    // Always from the saved references of all files, so that an update gives the same graph as a new
    // index, and unchanged files are not parsed again
    while let Some(token) = store.stale_cross_file_edges()? {
        let edges = resolve_cross_file_edges_from_refs(&store.list_nodes()?, &store.list_file_refs()?);
        if store.replace_cross_file_edges(&token, &edges)? {
            break;
        }
    }

    // Also when an earlier index was interrupted before it got here
    let git_report = if store.get_meta(GIT_SIGNALS_PENDING)?.is_some() {
        let report = mine_git_signals_with_hunk_limit(repo_root, store, 300, opts.diff_hunk_commits)?;
        store.delete_meta(GIT_SIGNALS_PENDING)?;
        report
    } else {
        crate::git::GitSignalsReport {
            git_head: current_git_head(repo_root),
            ..Default::default()
        }
    };

    store.set_meta("git_head", &git_report.git_head)?;
    store.set_meta("indexed_at", &unix_now().to_string())?;

    let stats = store.stats()?;
    Ok(IndexReport {
        files_scanned: discovered.len(),
        files_indexed,
        files_skipped_cached,
        files_deleted,
        needs_enrichment: store.is_enrichment_pending()?,
        nodes_total: stats.nodes,
        edges_total: stats.edges,
        git_head: git_report.git_head,
        git_co_change_edges: git_report.co_change_edges,
        elapsed_ms: t0.elapsed().as_millis(),
    })
}

/// Zero-staleness pre-check intended to run before every agent query:
/// Checks mtime/blake3 hash and incrementally re-indexes only dirty/added/deleted files. Changed
/// manifests and prototypes set `needs_enrichment`.
pub fn sync_dirty_files(repo_root: &Path, store: &mut GraphStore) -> Result<IndexReport> {
    index_repository(repo_root, store, false)
}

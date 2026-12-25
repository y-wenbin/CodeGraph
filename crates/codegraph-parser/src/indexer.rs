use crate::extract::{parse_source_file, ParsedFile};
use crate::git::{current_git_head, mine_git_signals_with_hunk_limit};
use crate::lang::Language;
use crate::resolve::{
    parsed_file_to_refs, resolve_cross_file_edges, resolve_cross_file_edges_from_refs,
};
use anyhow::Result;
use codegraph_store::{unix_now, FileRefRecord, GraphStore};
use ignore::WalkBuilder;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexReport {
    pub files_scanned: usize,
    pub files_indexed: usize,
    pub files_skipped_cached: usize,
    pub files_deleted: usize,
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
}

impl Default for IndexOptions {
    fn default() -> Self {
        Self {
            include_git_signals: true,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            diff_hunk_commits: DEFAULT_DIFF_HUNK_COMMITS,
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

#[derive(Debug, Default, Deserialize)]
struct PartialRepoConfig {
    #[serde(default)]
    index: PartialIndexConfig,
    #[serde(default)]
    tickets: PartialTicketConfig,
}

#[derive(Debug, Default, Deserialize)]
struct PartialIndexConfig {
    max_file_bytes: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
struct PartialTicketConfig {
    diff_hunk_commits: Option<usize>,
}

fn load_repo_index_options(repo_root: &Path, include_git_signals: bool) -> IndexOptions {
    let mut opts = IndexOptions {
        include_git_signals,
        ..Default::default()
    };
    let cfg_path = repo_root.join(".codegraph/config.yaml");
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

pub fn discover_source_files(repo_root: &Path) -> Vec<DiscoveredFile> {
    let opts = load_repo_index_options(repo_root, false);
    discover_source_files_with_limit(repo_root, opts.max_file_bytes)
}

pub fn discover_source_files_with_limit(
    repo_root: &Path,
    max_file_bytes: u64,
) -> Vec<DiscoveredFile> {
    let mut out = Vec::new();
    let mut builder = WalkBuilder::new(repo_root);
    builder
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
        });
    let walker = builder.build();

    for entry in walker.flatten() {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let abs = entry.path().to_path_buf();
        let Some(lang) = Language::from_path(&abs) else {
            continue;
        };
        let Ok(rel) = abs.strip_prefix(repo_root) else {
            continue;
        };
        let rel_path = rel.to_string_lossy().replace('\\', "/");
        if is_minified_or_generated(&rel_path) {
            continue;
        }
        let meta = std::fs::metadata(&abs).ok();
        if meta.as_ref().map(|m| m.len()).unwrap_or(0) > max_file_bytes {
            continue;
        }
        let mtime_ns = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as i64)
            .unwrap_or(0);

        out.push(DiscoveredFile {
            rel_path,
            abs_path: abs,
            lang,
            mtime_ns,
        });
    }
    out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    out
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
    let discovered = discover_source_files_with_limit(repo_root, opts.max_file_bytes);
    let existing: HashMap<String, (i64, String)> = store
        .list_files()?
        .into_iter()
        .map(|f| (f.path, (f.mtime_ns, f.content_hash)))
        .collect();

    let discovered_set: HashSet<String> = discovered.iter().map(|d| d.rel_path.clone()).collect();
    let mut files_deleted = 0usize;
    for old_path in existing.keys() {
        if !discovered_set.contains(old_path) {
            store.delete_file(old_path)?;
            files_deleted += 1;
        }
    }

    // Identify files whose mtime or blake3 content hash changed
    let mut dirty: Vec<(DiscoveredFile, String)> = Vec::new();
    let mut files_skipped_cached = 0usize;

    for df in &discovered {
        if let Some((old_mtime, old_hash)) = existing.get(&df.rel_path) {
            if *old_mtime == df.mtime_ns && *old_mtime != 0 {
                files_skipped_cached += 1;
                continue;
            }
            if let Ok(content) = std::fs::read_to_string(&df.abs_path) {
                let hash = blake3::hash(content.as_bytes()).to_hex().to_string();
                if hash == *old_hash {
                    files_skipped_cached += 1;
                    continue;
                }
                dirty.push((df.clone(), content));
            }
        } else if let Ok(content) = std::fs::read_to_string(&df.abs_path) {
            dirty.push((df.clone(), content));
        }
    }

    // Parse dirty files in bounded parallel batches to keep peak memory flat on large repos
    let mut parsed_dirty: Vec<ParsedFile> = Vec::with_capacity(dirty.len());
    for chunk in dirty.chunks(PARSE_BATCH_SIZE) {
        let batch: Vec<ParsedFile> = chunk
            .par_iter()
            .filter_map(|(df, content)| {
                match parse_source_file(&df.rel_path, df.lang, content, df.mtime_ns) {
                    Ok(pf) => Some(pf),
                    Err(e) => {
                        eprintln!(
                            "[codegraph-parser] warning: failed to parse {}: {e}",
                            df.rel_path
                        );
                        None
                    }
                }
            })
            .collect();
        let mut refs_batch: Vec<(String, Vec<FileRefRecord>)> = Vec::with_capacity(batch.len());
        for pf in &batch {
            store.replace_file_graph(&pf.file, &pf.nodes, &pf.local_edges)?;
            refs_batch.push((pf.file.path.clone(), parsed_file_to_refs(pf)));
        }
        store.replace_file_refs_batch(&refs_batch)?;
        parsed_dirty.extend(batch);
    }

    let files_indexed = parsed_dirty.len();

    // Cross-file resolution using persisted `file_refs` so untouched files are never re-parsed:
    // 1. Large-repo small incremental edit (>200 files, <=8 dirty, 0 deleted): targeted resolution
    //    only on dirty files for <30ms live sync!
    // 2. Initial full index (nothing cached): reuse `parsed_dirty` directly.
    // 3. Otherwise (incremental edits or deletes): load lightweight `file_refs` from SQLite
    //    (backfilling once if migrating from a pre-v3 DB without `file_refs`).
    if files_indexed > 0 || files_deleted > 0 {
        let all_nodes = store.list_nodes()?;
        if files_deleted == 0 && files_indexed > 0 && files_indexed <= 8 && discovered.len() > 200 {
            for pf in &parsed_dirty {
                store.conn().execute(
                    r#"
                    DELETE FROM edges
                    WHERE src_id IN (SELECT id FROM nodes WHERE file_path = ?1)
                      AND kind IN ('IMPORTS', 'CALLS', 'EXTENDS', 'IMPLEMENTS', 'TESTS')
                      AND provenance IN ('AST_EXTRACTED', 'INFERRED', 'AMBIGUOUS')
                    "#,
                    [pf.file.path.as_str()],
                )?;
            }
            let cross_edges = resolve_cross_file_edges(&all_nodes, &parsed_dirty);
            store.upsert_edges(&cross_edges)?;
        } else {
            let cross_edges = if files_skipped_cached == 0 && files_deleted == 0 {
                resolve_cross_file_edges(&all_nodes, &parsed_dirty)
            } else {
                // Backfill `file_refs` once if migrating from a pre-v3 DB where cached files had no refs
                let cached_refs = store.list_file_refs()?;
                let have_ref_files: HashSet<&str> =
                    cached_refs.iter().map(|r| r.file_path.as_str()).collect();
                let need_backfill = cached_refs.is_empty() && files_skipped_cached > 0;
                let all_refs = if need_backfill {
                    let dirty_set: HashSet<&str> =
                        parsed_dirty.iter().map(|p| p.file.path.as_str()).collect();
                    let backfill_parsed: Vec<ParsedFile> = discovered
                        .par_iter()
                        .filter(|df| {
                            !dirty_set.contains(df.rel_path.as_str())
                                && !have_ref_files.contains(df.rel_path.as_str())
                        })
                        .filter_map(|df| {
                            let content = std::fs::read_to_string(&df.abs_path).ok()?;
                            parse_source_file(&df.rel_path, df.lang, &content, df.mtime_ns).ok()
                        })
                        .collect();
                    let backfill_batch: Vec<(String, Vec<FileRefRecord>)> = backfill_parsed
                        .iter()
                        .map(|pf| (pf.file.path.clone(), parsed_file_to_refs(pf)))
                        .collect();
                    store.replace_file_refs_batch(&backfill_batch)?;
                    store.list_file_refs()?
                } else {
                    cached_refs
                };
                resolve_cross_file_edges_from_refs(&all_nodes, &all_refs)
            };

            store.conn().execute(
                r#"
                DELETE FROM edges
                WHERE kind IN ('IMPORTS', 'CALLS', 'EXTENDS', 'IMPLEMENTS', 'TESTS')
                  AND provenance IN ('AST_EXTRACTED', 'INFERRED', 'AMBIGUOUS')
                "#,
                [],
            )?;
            store.upsert_edges(&cross_edges)?;
        }
    }

    let git_report = if opts.include_git_signals {
        mine_git_signals_with_hunk_limit(repo_root, store, 300, opts.diff_hunk_commits)?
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
        nodes_total: stats.nodes,
        edges_total: stats.edges,
        git_head: git_report.git_head,
        git_co_change_edges: git_report.co_change_edges,
        elapsed_ms: t0.elapsed().as_millis(),
    })
}

/// Zero-staleness pre-check intended to run before every agent query:
/// Checks mtime/blake3 hash and incrementally re-indexes only dirty/added/deleted files.
pub fn sync_dirty_files(repo_root: &Path, store: &mut GraphStore) -> Result<IndexReport> {
    index_repository(repo_root, store, false)
}

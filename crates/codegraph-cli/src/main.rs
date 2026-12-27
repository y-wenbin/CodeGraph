use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use codegraph_cli::harness_config::LaunchCommand;
use codegraph_cli::http::AccessRules;
use codegraph_cli::mcp::{run_http_mcp_server, run_stdio_mcp_server, McpSession};
use codegraph_cli::pipeline::run_adaptive_enrichment;
use codegraph_cli::pr_walkthrough::generate_pr_walkthrough;
use codegraph_cli::security::{is_repo_trusted, trust_repo, untrust_repo};
use codegraph_cli::server::{run_http_server, ServerConfig};
use codegraph_cli::setup::{run_doctor, run_setup, HarnessTarget, InstallScope};
use codegraph_cli::workspace::{
    build_repo_identity, default_codegraph_home, ensure_git_info_exclude, find_repo_root,
    list_registered_repos, open_repo, prune_missing_repos, register_repo, RepoRoot, StorageMode,
};
use codegraph_graph::{
    arch_map, compute_design_drift, context_pack, data_erd_map, evaluate_policy,
    export_offline_html_to_path, feature_coverage, full_graph_overview,
    generate_bounded_markdown_report, graph_diff_with_health, impact_analysis, load_config,
    probe_capabilities, product_map, resolve_annotation_target, sequence_trace,
    sync_design_from_file, sync_tickets_from_custom_cmd, sync_tickets_from_file,
    sync_tickets_from_github_cli, ticket_context, trace_flow, trace_ux, ContextIntent,
};
use codegraph_parser::{index_repository, sync_dirty_files};
use codegraph_store::{unix_now, Annotation, GraphStore, NodeKind};
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    name = "codegraph",
    version,
    about = "The free, agnostic and local knowledge graph for you and your agents"
)]
struct Cli {
    /// Project to work on: a path, repo_id or unique project name (default: the project around the
    /// current folder)
    #[arg(long, global = true)]
    repo: Option<PathBuf>,

    /// Optional custom path to SQLite DB (defaults to <repo>/.codegraph/graph.db or central store)
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    /// Store SQLite DB in ~/.codegraph/repos/<repo_id>/graph.db instead of inside <repo>/.codegraph/
    #[arg(long, global = true)]
    central_store: bool,

    /// Print compact single-line JSON (ideal for shell-based AI agent harnesses)
    #[arg(long, global = true)]
    compact: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum HookEvent {
    /// Bring the index of the opened projects up to date
    SessionStart,
}

#[derive(Subcommand)]
enum ReposAction {
    /// List all CodeGraph-indexed repositories on this device
    List,
    /// Remove deleted or moved repository paths from the device registry
    Prune,
    /// Trust the target repository to allow custom shell ticket adapters (--provider-cmd)
    Trust,
    /// Revoke custom shell command trust for the target repository
    Untrust,
}

#[derive(Subcommand)]
enum Commands {
    /// Index or incrementally update a repository (auto-adapts to available layers)
    Index {
        /// Skip git log co-change & diff-hunk ticket mining
        #[arg(long)]
        no_git: bool,
        /// Optional path to a SCIP JSON index for compiler-verified edge upgrades
        #[arg(long)]
        scip: Option<PathBuf>,
        /// Optionally save a named snapshot after indexing
        #[arg(long)]
        snapshot: Option<String>,
    },
    /// Run adaptive enrichment (framework, UI, prototypes, product.yaml, SCIP, clustering, summaries)
    Enrich {
        #[arg(long)]
        scip: Option<PathBuf>,
    },
    /// Report dynamically detected capabilities and tool tiers for this repository
    Capabilities,
    /// Show compact architectural map
    Arch {
        #[arg(long, default_value = "domains")]
        level: String,
        #[arg(long)]
        scope: Option<String>,
    },
    /// Show top-down Product & Design map (Features -> Prototypes -> UI -> Tickets)
    Product {
        #[arg(long)]
        scope: Option<String>,
    },
    /// Search symbols, UI controls, prototypes, features, or tickets via FTS5 BM25
    Locate {
        query: String,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Build a deterministic, token-budgeted context pack around a symbol
    Context {
        target: String,
        #[arg(long, default_value = "edit")]
        intent: String,
        #[arg(long, default_value_t = 2000)]
        budget: usize,
    },
    /// Compute blast radius, impacted tests, UI buttons, prototypes, features, and git warnings
    Impact {
        targets: Vec<String>,
        #[arg(long, default_value_t = 3)]
        depth: i64,
    },
    /// Trace directed execution flow from a code entry point
    Trace {
        entry_point: String,
        #[arg(long, default_value_t = 6)]
        depth: usize,
    },
    /// Trace end-to-end Design/Prototype -> UI Button -> Route -> Backend -> DB Table flow
    TraceUx {
        query: String,
        #[arg(long, default_value_t = 8)]
        depth: usize,
    },
    /// Inspect ticket context and exact diff-hunk symbols/UI/prototypes linked to a ticket
    Ticket { query: String },
    /// Sync tickets from a JSON/YAML/CSV file, GitHub CLI, or custom shell command
    SyncTickets {
        #[arg(long)]
        from_file: Option<PathBuf>,
        #[arg(long, default_value = "custom")]
        provider: String,
        #[arg(long)]
        mapping: Option<String>,
        #[arg(long)]
        provider_cmd: Option<String>,
        /// Explicitly allow executing --provider-cmd even if repo is not yet in trusted_repos.json
        #[arg(long)]
        allow_custom_cmd: bool,
    },
    /// Sync design/prototype metadata snapshot (.codegraph/design.json)
    SyncDesign {
        #[arg(long)]
        from_file: Option<PathBuf>,
    },
    /// Report design-to-code drift across Figma, Framer, Claude Artifacts, and local prototypes
    DesignDrift,
    /// Report feature coverage, unmapped UI elements, and orphaned feature flags
    FeatureCoverage,
    /// Save a named edge snapshot for later structural diffs
    Snapshot { name: String },
    /// Diff current graph against a saved snapshot
    Diff { base_snapshot: String },
    /// Generate a conclusion-first PR Architecture Walkthrough against a git ref (e.g. main, HEAD~1)
    PrWalkthrough {
        #[arg(long, default_value = "HEAD~1")]
        base: String,
        /// Output format: json or md
        #[arg(long, default_value = "json")]
        format: String,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Enforce .codegraph/policy.yaml architecture gates in CI (exits non-zero on violation)
    Check {
        /// Optional path to policy YAML (defaults to <repo>/.codegraph/policy.yaml)
        #[arg(long)]
        policy: Option<PathBuf>,
    },
    /// Return a token-bounded whole-repository topology overview
    Overview {
        #[arg(long, default_value_t = 150)]
        max_nodes: usize,
        #[arg(long)]
        scope: Option<String>,
    },
    /// Trace ordered cross-layer swimlane interactions from an entry point
    Sequence {
        query: String,
        #[arg(long, default_value_t = 8)]
        depth: usize,
    },
    /// Map all SQL tables (readers/writers) and pub/sub events (publishers/subscribers)
    Erd,
    /// Pin an architectural note/ADR onto a node or domain
    Annotate {
        target_id: String,
        #[arg(long)]
        body: String,
        #[arg(long, default_value = "note")]
        kind: String,
        #[arg(long, default_value = "human")]
        author: String,
    },
    /// Generate a bounded Markdown + Mermaid architecture report
    Report {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Export a self-contained offline single-file HTML viewer (zero CDN, atomic write)
    Export {
        /// Output path for the standalone offline HTML file
        #[arg(long)]
        html: PathBuf,
        /// Optional title override (defaults to repository name)
        #[arg(long)]
        title: Option<String>,
    },
    /// Print SQLite graph statistics
    Stats,
    /// Run the multi-repo JSON-RPC 2.0 MCP server (stdio or Streamable HTTP)
    Mcp {
        /// Transport mode: stdio (default) or http (Streamable HTTP for remote/open-source harnesses)
        #[arg(long, default_value = "stdio")]
        transport: String,
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 7421)]
        port: u16,
        /// Also accept HTTP requests for this host name, and from web pages on it (repeatable)
        #[arg(long)]
        allow_host: Vec<String>,
        /// Disable write operations (e.g. annotate) for locked-down or review-only agents
        #[arg(long)]
        read_only: bool,
    },
    /// Run a shared multi-repo Streamable HTTP MCP daemon serving all projects on this device
    Daemon {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 7421)]
        port: u16,
        /// Also accept requests for this host name, and from web pages on it (repeatable)
        #[arg(long)]
        allow_host: Vec<String>,
        #[arg(long)]
        read_only: bool,
    },
    /// Start the local Semantic-Zoom Explorer HTTP + SSE server (uses embedded UI by default)
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 7420)]
        port: u16,
        /// Optional external UI dist directory override (for frontend development)
        #[arg(long)]
        ui_dist: Option<PathBuf>,
        /// Also accept requests for this host name, and from web pages on it (repeatable)
        #[arg(long)]
        allow_host: Vec<String>,
    },
    /// Configure CodeGraph MCP & skills for Claude Code, Antigravity, Codex, OpenCode, Cursor, VS Code / Copilot, or OSS harnesses
    Setup {
        #[arg(long, default_value = "auto")]
        harness: String,
        #[arg(long, default_value = "global")]
        scope: String,
        /// Binary path or command name to write into harness configs (default: `codegraph` when it is
        /// on PATH, otherwise the path of this executable, or `npx` with `--scope project`)
        #[arg(long)]
        binary: Option<String>,
        /// Make harnesses start CodeGraph through `npx -y @y-wenbin/codegraph` (needs Node.js, no install)
        #[arg(long, conflicts_with = "binary")]
        npx: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Entry points for harness hooks
    #[command(hide = true)]
    Hook {
        #[command(subcommand)]
        event: HookEvent,
    },
    /// Diagnose CodeGraph installation, SQLite WAL/FTS5 health, embedded UI, and detected harnesses
    Doctor,
    /// Manage multi-repository CodeGraph registry and trust policy on this device
    Repos {
        #[command(subcommand)]
        action: ReposAction,
    },
}

fn print_json<T: Serialize>(val: &T, compact: bool) -> Result<()> {
    if compact {
        println!("{}", serde_json::to_string(val)?);
    } else {
        println!("{}", serde_json::to_string_pretty(val)?);
    }
    Ok(())
}

/// Syncs dirty/deleted files and runs incremental `O(dirty)` enrichment so CLI queries
/// retain UI surfaces, routes, tables, prototypes, and tickets without `codegraph index`.
fn sync_and_enrich_if_dirty(repo_root: &std::path::Path, store: &mut GraphStore) -> Result<()> {
    let sync = sync_dirty_files(repo_root, store)?;
    if sync.needs_enrichment {
        run_adaptive_enrichment(repo_root, store, None)?;
    }
    Ok(())
}

/// Projects a harness session has open, from the JSON it sends to hooks. Folders that are not projects
/// are left out, so a session started in `~/Downloads` is never indexed.
fn hook_repos(input: impl std::io::Read + std::io::IsTerminal) -> Vec<RepoRoot> {
    let mut raw = String::new();
    if !input.is_terminal() {
        let _ = input.take(1 << 20).read_to_string(&mut raw);
    }
    let event: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    let listed = event["workspacePaths"].as_array().into_iter().flatten();
    let mut folders: Vec<PathBuf> =
        listed.chain([&event["cwd"]]).filter_map(|v| v.as_str()).map(PathBuf::from).collect();
    if folders.is_empty() {
        folders.extend(std::env::current_dir());
    }
    let mut repos: Vec<RepoRoot> = folders
        .iter()
        .filter_map(|f| RepoRoot::locate(f).ok())
        .filter(|r| {
            let root = r.as_path();
            root.join(".git").exists() || root.join(".codegraph").is_dir()
        })
        .collect();
    repos.sort_by(|a, b| a.as_path().cmp(b.as_path()));
    repos.dedup();
    repos
}

fn refresh_repo(repo: &RepoRoot, storage_mode: StorageMode, codegraph_home: &Path) -> Result<()> {
    let identity = build_repo_identity(repo, None, storage_mode, codegraph_home);
    let (mut store, is_new) = open_repo(&identity, codegraph_home)?;
    if !is_new {
        sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let codegraph_home = default_codegraph_home();
    let storage_mode = StorageMode::from_env_or_flag(cli.central_store);

    let repo_arg = cli.repo.or_else(|| std::env::var_os("CODEGRAPH_REPO").filter(|v| !v.is_empty()).map(PathBuf::from));
    let find_repo = || match &repo_arg {
        Some(repo) => RepoRoot::from_cli(repo, &codegraph_home),
        None => RepoRoot::locate(Path::new(".")),
    };
    // For commands that also work outside a project, such as `setup` in `~`
    let folder = || match &repo_arg {
        Some(_) => find_repo().map(|r| r.as_path().to_path_buf()),
        None => Ok(find_repo_root(Path::new("."))),
    };

    // The roots that a client sends replace the default, so a wrong one must not stop the server.
    // `McpSession` checks it again when a tool needs it.
    let mcp_default = || {
        folder().unwrap_or_else(|e| {
            eprintln!("[codegraph] warning: {e:#}");
            repo_arg.clone().unwrap_or_else(|| PathBuf::from("."))
        })
    };

    // Commands that don't open a project
    match cli.command {
        Commands::Setup {
            harness,
            scope,
            binary,
            npx,
            dry_run,
        } => {
            let h = HarnessTarget::parse(&harness)?;
            let sc = InstallScope::parse(&scope)?;
            let launch = LaunchCommand::resolve(
                binary.as_deref(),
                npx,
                sc,
                std::env::var_os("PATH").as_deref(),
                std::env::current_exe().ok(),
            );
            let rep = run_setup(h, sc, &folder()?, None, launch, dry_run)?;
            print_json(&rep, cli.compact)?;
            let unfinished = rep.unfinished();
            for a in &unfinished {
                eprintln!("[codegraph] {} {}: {}", a.harness, a.path, a.note);
            }
            if !unfinished.is_empty() {
                std::process::exit(1);
            }
            return Ok(());
        }
        Commands::Hook { event: HookEvent::SessionStart } => {
            for repo in hook_repos(std::io::stdin()) {
                if let Err(e) = refresh_repo(&repo, storage_mode, &codegraph_home) {
                    eprintln!("[codegraph] {}: {e:#}", repo.as_path().display());
                }
            }
            // An empty JSON object is a valid "nothing to add" answer in every harness
            println!("{{}}");
            return Ok(());
        }
        Commands::Doctor => {
            let rep = run_doctor(&folder()?, None, &codegraph_home)?;
            return print_json(&rep, cli.compact);
        }
        Commands::Repos { action } => match action {
            ReposAction::List => {
                let entries = list_registered_repos(&codegraph_home);
                return print_json(
                    &serde_json::json!({
                        "codegraph_home": codegraph_home.to_string_lossy(),
                        "count": entries.len(),
                        "repos": entries
                    }),
                    cli.compact,
                );
            }
            ReposAction::Prune => {
                let removed = prune_missing_repos(&codegraph_home)?;
                return print_json(
                    &serde_json::json!({ "pruned": removed }),
                    cli.compact,
                );
            }
            ReposAction::Trust => {
                let repo = find_repo()?;
                let id = trust_repo(repo.as_path(), &codegraph_home)?;
                return print_json(
                    &serde_json::json!({
                        "trusted": true,
                        "repo_id": id,
                        "repo_root": repo.as_path().to_string_lossy()
                    }),
                    cli.compact,
                );
            }
            ReposAction::Untrust => {
                let repo = find_repo()?;
                let removed = untrust_repo(repo.as_path(), &codegraph_home)?;
                return print_json(
                    &serde_json::json!({
                        "trusted": false,
                        "removed": removed,
                        "repo_root": repo.as_path().to_string_lossy()
                    }),
                    cli.compact,
                );
            }
        },
        Commands::Mcp {
            transport,
            host,
            port,
            allow_host,
            read_only,
        } => {
            let mut session = McpSession::new(
                mcp_default(),
                read_only,
                storage_mode,
                codegraph_home,
                cli.db,
            );
            if transport.eq_ignore_ascii_case("http") {
                return run_http_mcp_server(session, &host, port, AccessRules { allowed_hosts: allow_host });
            }
            return run_stdio_mcp_server(&mut session);
        }
        Commands::Daemon {
            host,
            port,
            allow_host,
            read_only,
        } => {
            let session = McpSession::new(
                mcp_default(),
                read_only,
                storage_mode,
                codegraph_home,
                cli.db,
            );
            return run_http_mcp_server(session, &host, port, AccessRules { allowed_hosts: allow_host });
        }
        other_cmd => {
            let identity =
                build_repo_identity(&find_repo()?, cli.db.as_deref(), storage_mode, &codegraph_home);
            // `index` and `enrich` report the indexing they do, and `stats` shows what is there
            let mut store = match other_cmd {
                Commands::Index { .. } | Commands::Enrich { .. } | Commands::Stats => {
                    let store = GraphStore::open(&identity.db_path)?;
                    let ann_yaml = identity.repo_root.join(".codegraph/annotations.yaml");
                    if ann_yaml.exists() {
                        let _ = store.import_annotations_yaml(&ann_yaml);
                    }
                    store
                }
                _ => open_repo(&identity, &codegraph_home)?.0,
            };

            match other_cmd {
                Commands::Index {
                    no_git,
                    scip,
                    snapshot,
                } => {
                    if identity.storage_mode == StorageMode::Local {
                        let _ = ensure_git_info_exclude(&identity.repo_root);
                    }
                    let idx = index_repository(&identity.repo_root, &mut store, !no_git)?;
                    let enriched =
                        run_adaptive_enrichment(&identity.repo_root, &mut store, scip.as_deref())?;
                    store.set_meta("repo_id", &identity.repo_id)?;
                    store.set_meta("repo_name", &identity.repo_name)?;
                    store.set_meta("repo_root", &identity.repo_root.to_string_lossy())?;
                    store.set_meta("storage_mode", identity.storage_mode.as_str())?;
                    if let Some(snap) = snapshot {
                        store.save_snapshot(&snap, &idx.git_head)?;
                    }
                    let stats = store.stats()?;
                    register_repo(&codegraph_home, &identity, &stats);
                    print_json(
                        &serde_json::json!({
                            "repo_id": identity.repo_id,
                            "repo_root": identity.repo_root.to_string_lossy(),
                            "db_path": identity.db_path.to_string_lossy(),
                            "storage_mode": identity.storage_mode.as_str(),
                            "index": idx,
                            "enrichment": enriched
                        }),
                        cli.compact,
                    )?;
                }
                Commands::Enrich { scip } => {
                    let enriched =
                        run_adaptive_enrichment(&identity.repo_root, &mut store, scip.as_deref())?;
                    print_json(&enriched, cli.compact)?;
                }
                Commands::Capabilities => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let cap = probe_capabilities(&identity.repo_root, &store)?;
                    print_json(&cap, cli.compact)?;
                }
                Commands::Arch { level, scope } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res = arch_map(&store, &level, scope.as_deref())?;
                    print_json(&res, cli.compact)?;
                }
                Commands::Product { scope } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res = product_map(&store, scope.as_deref())?;
                    print_json(&res, cli.compact)?;
                }
                Commands::Locate { query, kind, limit } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let kf = kind.as_deref().map(NodeKind::parse);
                    let res = store.locate(&query, kf.as_ref(), limit)?;
                    print_json(&res, cli.compact)?;
                }
                Commands::Context {
                    target,
                    intent,
                    budget,
                } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res =
                        context_pack(&store, &target, ContextIntent::parse(&intent), budget)?;
                    print_json(&res, cli.compact)?;
                }
                Commands::Impact { targets, depth } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res = impact_analysis(&store, &targets, depth)?;
                    print_json(&res, cli.compact)?;
                }
                Commands::Trace { entry_point, depth } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res = trace_flow(&store, &entry_point, depth)?;
                    print_json(&res, cli.compact)?;
                }
                Commands::TraceUx { query, depth } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res = trace_ux(&store, &query, depth)?;
                    print_json(&res, cli.compact)?;
                }
                Commands::Ticket { query } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res = ticket_context(&store, &query)?;
                    print_json(&res, cli.compact)?;
                }
                Commands::SyncTickets {
                    from_file,
                    provider,
                    mapping,
                    provider_cmd,
                    allow_custom_cmd,
                } => {
                    let cfg = load_config(&identity.repo_root).unwrap_or_default();
                    let map_key = mapping.as_deref().unwrap_or(&provider);
                    let field_map = cfg.tickets.field_mappings.get(map_key);

                    let rep = if let Some(cmd) = provider_cmd {
                        if !allow_custom_cmd
                            && !is_repo_trusted(&identity.repo_root, &codegraph_home)
                        {
                            bail!(
                                "refusing to execute --provider-cmd in untrusted repository `{}`; pass --allow-custom-cmd or run `codegraph --repo {} repos trust` first",
                                identity.repo_root.display(),
                                identity.repo_root.display()
                            );
                        }
                        sync_tickets_from_custom_cmd(
                            &identity.repo_root,
                            &mut store,
                            &cmd,
                            &provider,
                            field_map,
                        )?
                    } else if let Some(path) = from_file {
                        sync_tickets_from_file(&mut store, &path, &provider, field_map)?
                    } else if provider.eq_ignore_ascii_case("github") {
                        sync_tickets_from_github_cli(&identity.repo_root, &mut store)?
                    } else {
                        let default_file = identity.repo_root.join(".codegraph/tickets.json");
                        sync_tickets_from_file(&mut store, &default_file, &provider, field_map)?
                    };
                    let _ = probe_capabilities(&identity.repo_root, &store);
                    print_json(&rep, cli.compact)?;
                }
                Commands::SyncDesign { from_file } => {
                    let path = from_file
                        .unwrap_or_else(|| identity.repo_root.join(".codegraph/design.json"));
                    let rep = sync_design_from_file(&mut store, &path)?;
                    let _ = probe_capabilities(&identity.repo_root, &store);
                    print_json(&rep, cli.compact)?;
                }
                Commands::DesignDrift => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res = compute_design_drift(&store)?;
                    print_json(&res, cli.compact)?;
                }
                Commands::FeatureCoverage => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res = feature_coverage(&store)?;
                    print_json(&res, cli.compact)?;
                }
                Commands::Snapshot { name } => {
                    let head = store.get_meta("git_head")?.unwrap_or_default();
                    let count = store.save_snapshot(&name, &head)?;
                    print_json(
                        &serde_json::json!({
                            "snapshot": name,
                            "git_head": head,
                            "edges_saved": count
                        }),
                        cli.compact,
                    )?;
                }
                Commands::Diff { base_snapshot } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res = graph_diff_with_health(&store, &base_snapshot)?;
                    print_json(&res, cli.compact)?;
                }
                Commands::PrWalkthrough { base, format, out } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let rep = generate_pr_walkthrough(&identity.repo_root, &store, &base)?;
                    if format.eq_ignore_ascii_case("md") || format.eq_ignore_ascii_case("markdown") {
                        if let Some(p) = out {
                            std::fs::write(&p, &rep.markdown)?;
                            println!("Wrote PR walkthrough to {}", p.display());
                        } else {
                            println!("{}", rep.markdown);
                        }
                    } else if let Some(p) = out {
                        std::fs::write(&p, serde_json::to_string_pretty(&rep)?)?;
                        println!("Wrote PR walkthrough JSON to {}", p.display());
                    } else {
                        print_json(&rep, cli.compact)?;
                    }
                }
                Commands::Check { policy } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let rep = evaluate_policy(&identity.repo_root, &store, policy.as_deref())?;
                    print_json(&rep, cli.compact)?;
                    if !rep.passed {
                        std::process::exit(1);
                    }
                }
                Commands::Overview { max_nodes, scope } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res = full_graph_overview(&store, max_nodes, scope.as_deref())?;
                    print_json(&res, cli.compact)?;
                }
                Commands::Sequence { query, depth } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res = sequence_trace(&store, &query, depth)?;
                    print_json(&res, cli.compact)?;
                }
                Commands::Erd => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let res = data_erd_map(&store)?;
                    print_json(&res, cli.compact)?;
                }
                Commands::Annotate {
                    target_id,
                    body,
                    kind,
                    author,
                } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let resolved_target = resolve_annotation_target(&store, &target_id);
                    let now = unix_now();
                    let ann = Annotation {
                        id: format!("ann-{}-{now}", resolved_target.replace([':', '/'], "_")),
                        target_id: resolved_target,
                        author,
                        kind,
                        body,
                        updated_at: now,
                    };
                    store.upsert_annotation(&ann)?;
                    store.export_annotations_yaml(
                        &identity.repo_root.join(".codegraph/annotations.yaml"),
                    )?;
                    print_json(&ann, cli.compact)?;
                }
                Commands::Report { out } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let md = generate_bounded_markdown_report(&store, &identity.repo_name)?;
                    if let Some(p) = out {
                        std::fs::write(&p, &md)?;
                        println!("Wrote architecture report to {}", p.display());
                    } else {
                        println!("{md}");
                    }
                }
                Commands::Export { html, title } => {
                    sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
                    let doc_title = title.as_deref().unwrap_or(&identity.repo_name);
                    let rep = export_offline_html_to_path(&store, doc_title, &html)?;
                    print_json(&rep, cli.compact)?;
                }
                Commands::Stats => {
                    let stats = store.stats()?;
                    print_json(
                        &serde_json::json!({
                            "repo_id": identity.repo_id,
                            "repo_root": identity.repo_root.to_string_lossy(),
                            "db_path": identity.db_path.to_string_lossy(),
                            "stats": stats
                        }),
                        cli.compact,
                    )?;
                }
                Commands::Serve {
                    host,
                    port,
                    ui_dist,
                    allow_host,
                } => {
                    drop(store);
                    run_http_server(
                        ServerConfig {
                            repo_root: identity.repo_root,
                            db_path: identity.db_path,
                            ui_dist_dir: ui_dist,
                            watch_interval_ms: 1200,
                        },
                        &host,
                        port,
                        AccessRules { allowed_hosts: allow_host },
                    )?;
                }
                Commands::Setup { .. }
                | Commands::Hook { .. }
                | Commands::Doctor
                | Commands::Repos { .. }
                | Commands::Mcp { .. }
                | Commands::Daemon { .. } => unreachable!(),
            }
        }
    }
    Ok(())
}

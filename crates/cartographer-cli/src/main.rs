mod cli;

use anyhow::{bail, Result};
use clap::Parser;
use cli::{Cli, Commands, HookEvent, McpServerOptions, ProjectCommand, ReposAction};
use cartographer_cli::harness_config::LaunchCommand;
use cartographer_cli::http::AccessRules;
use cartographer_cli::mcp::{run_stdio_mcp_server, McpSession};
use cartographer_cli::mcp_http::run_http_mcp_server;
use cartographer_cli::migrate::{migrate_home, migrate_project};
use cartographer_cli::pipeline::run_adaptive_enrichment;
use cartographer_cli::pr_walkthrough::generate_pr_walkthrough;
use cartographer_cli::security::{is_repo_trusted, trust_repo, untrust_repo};
use cartographer_cli::server::{run_http_server, ServerConfig};
use cartographer_cli::setup::{run_doctor, run_setup, HarnessTarget, InstallScope};
use cartographer_cli::workspace::{
    build_repo_identity, default_cartographer_home, ensure_git_info_exclude, find_repo_root, list_registered_repos,
    open_repo, prune_missing_repos, register_repo, sync_annotations_or_warn, user_home_dir, RepoIdentity, RepoRoot, StorageMode,
};
use cartographer_graph::{
    arch_map, compute_design_drift, config_warning, context_pack, data_erd_map, evaluate_policy,
    export_offline_html_to_path, feature_coverage, full_graph_overview, generate_bounded_markdown_report,
    graph_diff_with_health, impact_analysis, load_config, locate, pin_annotation, probe_capabilities, product_map,
    sequence_trace, sync_design_from_file, sync_tickets_from_custom_cmd, sync_tickets_from_file,
    sync_tickets_from_github_cli, ticket_context, trace_flow, trace_ux, ByFile,
};
use cartographer_parser::{index_repository, sync_dirty_files};
use cartographer_store::names::{dir_in, env_var, project_path, DIR, OLD_DIR, SYNCED_DESIGNS};
use cartographer_store::GraphStore;
use serde::Serialize;
use serde_json::json;
use std::io::Read;
use std::path::{Path, PathBuf};

const WATCH_INTERVAL_MS: u64 = 1_200;

fn main() -> Result<()> {
    let cli = Cli::parse();
    let compact = cli.compact;
    let cartographer_home = default_cartographer_home();
    let storage_mode = StorageMode::from_env_or_flag(cli.central_store);

    let repo_arg = cli.repo.or_else(|| env_var("REPO").map(PathBuf::from));
    let find_repo = || match &repo_arg {
        Some(repo) => RepoRoot::from_cli(repo, &cartographer_home),
        None => RepoRoot::locate(Path::new(".")),
    };
    // For commands that also work outside a project, such as `setup` in `~`
    let folder = || match &repo_arg {
        Some(_) => find_repo().map(|r| r.as_path().to_path_buf()),
        None => Ok(find_repo_root(Path::new("."))),
    };
    let mcp_session = |read_only| {
        // The roots that a client sends replace the default, so a wrong one must not stop the server.
        // `McpSession` checks it again when a tool needs it.
        let default_repo = folder().unwrap_or_else(|e| {
            eprintln!("[the-cartographer] warning: {e:#}");
            repo_arg.clone().unwrap_or_else(|| PathBuf::from("."))
        });
        McpSession::new(default_repo, read_only, storage_mode, cartographer_home.clone(), cli.db.clone())
    };
    let open_project = || -> Result<RepoIdentity> {
        let identity = build_repo_identity(&find_repo()?, cli.db.as_deref(), storage_mode, &cartographer_home);
        if let Some(warning) = config_warning(&identity.repo_root) {
            eprintln!("[the-cartographer] warning: {warning}");
        }
        Ok(identity)
    };

    match cli.command {
        Commands::InProject(command) => run_in_project(command, &open_project()?, &cartographer_home, compact),
        Commands::Mcp { transport, server } if transport.eq_ignore_ascii_case("stdio") => {
            run_stdio_mcp_server(&mut mcp_session(server.read_only))
        }
        Commands::Mcp { server, .. } | Commands::Daemon { server } => {
            let McpServerOptions { host, port, allow_host, read_only } = server;
            run_http_mcp_server(mcp_session(read_only), &host, port, AccessRules { allowed_hosts: allow_host })
        }
        Commands::Serve { host, port, ui_dist, allow_host } => {
            let identity = open_project()?;
            // Stays open, so that `migrate` sees at any time that the database is in use
            let _open = open_repo(&identity, &cartographer_home)?;
            let config = ServerConfig {
                repo_root: identity.repo_root,
                db_path: identity.db_path,
                ui_dist_dir: ui_dist,
                watch_interval_ms: WATCH_INTERVAL_MS,
            };
            run_http_server(config, &host, port, AccessRules { allowed_hosts: allow_host })
        }
        Commands::Setup { harness, scope, binary, npx, dry_run } => {
            let harness = HarnessTarget::parse(&harness)?;
            let scope = InstallScope::parse(&scope)?;
            let path_var = std::env::var_os("PATH");
            let launch =
                LaunchCommand::resolve(binary.as_deref(), npx, scope, path_var.as_deref(), std::env::current_exe().ok());
            let folder = folder()?;
            let report = run_setup(harness, scope, &folder, None, launch, dry_run)?;
            print_json(&report, compact)?;
            suggest_migration(&folder);
            let unfinished = report.unfinished();
            for a in &unfinished {
                eprintln!("[the-cartographer] {} {}: {}", a.harness, a.path, a.note);
            }
            if !unfinished.is_empty() {
                std::process::exit(1);
            }
            Ok(())
        }
        // Our plugins no longer install this hook, but existing installs still call it
        Commands::Hook { event: HookEvent::SessionStart } => {
            for repo in hook_repos(std::io::stdin()) {
                if let Err(e) = refresh_repo(&repo, storage_mode, &cartographer_home) {
                    eprintln!("[the-cartographer] {}: {e:#}", repo.as_path().display());
                }
            }
            // An empty JSON object is a valid "nothing to add" answer in every harness
            println!("{{}}");
            Ok(())
        }
        Commands::Migrate { home } => {
            let report = match (home, env_var("HOME")) {
                (true, Some(custom)) => bail!("the home folder is {}, because a variable says so. Rename it yourself.", custom.display()),
                (true, None) => migrate_home(&user_home_dir())?,
                (false, _) => migrate_project(&find_repo()?, cli.db.as_deref(), storage_mode, &cartographer_home)?,
            };
            print_json(&report, compact)
        }
        Commands::Doctor => print_json(&run_doctor(&folder()?, None, &cartographer_home)?, compact),
        Commands::Repos { action: ReposAction::List } => {
            let repos = list_registered_repos(&cartographer_home);
            print_json(&json!({ "cartographer_home": cartographer_home.to_string_lossy(), "count": repos.len(), "repos": repos }), compact)
        }
        Commands::Repos { action: ReposAction::Prune } => {
            print_json(&json!({ "pruned": prune_missing_repos(&cartographer_home)? }), compact)
        }
        Commands::Repos { action: ReposAction::Trust } => {
            let repo = find_repo()?;
            let id = trust_repo(repo.as_path(), &cartographer_home)?;
            print_json(&json!({ "trusted": true, "repo_id": id, "repo_root": repo.as_path().to_string_lossy() }), compact)
        }
        Commands::Repos { action: ReposAction::Untrust } => {
            let repo = find_repo()?;
            let removed = untrust_repo(repo.as_path(), &cartographer_home)?;
            print_json(&json!({ "trusted": false, "removed": removed, "repo_root": repo.as_path().to_string_lossy() }), compact)
        }
    }
}

fn run_in_project(command: ProjectCommand, project: &RepoIdentity, cartographer_home: &Path, compact: bool) -> Result<()> {
    use ProjectCommand::*;
    let root = project.repo_root.as_path();
    // `index` and `enrich` report the indexing they do, and `stats` shows what is there
    let mut store = if matches!(command, Index { .. } | Enrich { .. } | Stats) {
        let mut store = GraphStore::open(&project.db_path)?;
        sync_annotations_or_warn(root, &mut store);
        store
    } else {
        open_repo(project, cartographer_home)?.0
    };
    if !matches!(command, Index { .. } | Enrich { .. } | Stats | SyncTickets { .. } | SyncDesign { .. }) {
        sync_and_enrich_if_dirty(root, &mut store)?;
    }

    match command {
        Index { no_git, scip, snapshot } => {
            suggest_migration(root);
            let _ = ensure_git_info_exclude(root);
            let index = index_repository(root, &mut store, !no_git)?;
            let enrichment = run_adaptive_enrichment(root, &mut store, scip.as_deref())?;
            project.save(&store)?;
            if let Some(name) = snapshot {
                store.save_snapshot(&name, &index.git_head)?;
            }
            register_repo(cartographer_home, project, &store.stats()?);
            let report = json!({
                "repo_id": project.repo_id,
                "repo_root": root.to_string_lossy(),
                "db_path": project.db_path.to_string_lossy(),
                "storage_mode": project.storage_mode.as_str(),
                "index": index,
                "enrichment": enrichment
            });
            print_json(&report, compact)
        }
        Enrich { scip } => print_json(&run_adaptive_enrichment(root, &mut store, scip.as_deref())?, compact),
        Stats => {
            let report = json!({
                "repo_id": project.repo_id,
                "repo_root": root.to_string_lossy(),
                "db_path": project.db_path.to_string_lossy(),
                "stats": store.stats()?
            });
            print_json(&report, compact)
        }
        Capabilities => print_json(&probe_capabilities(root, &store)?, compact),
        Arch { level, scope } => print_json(&arch_map(&store, &level, scope.as_deref())?, compact),
        Product { scope } => print_json(&product_map(&store, scope.as_deref())?, compact),
        Overview { max_nodes, scope } => print_json(&full_graph_overview(&store, max_nodes, scope.as_deref())?, compact),
        Locate { query, kind, limit } => {
            let found = locate(&store, &query, kind.as_deref(), limit)?;
            if let Some(reason) = found.unknown_kind {
                eprintln!("[the-cartographer] {}", reason.message);
            }
            let shown = found.hits.len();
            if found.total > shown {
                eprintln!("[the-cartographer] {} match, and {shown} of them are shown. A higher `--limit` shows more.", found.total);
            }
            print_json(&ByFile(&found.hits), compact)
        }
        Context { target, intent, budget } => print_json(&context_pack(&store, &target, intent, budget)?, compact),
        Impact { targets, depth, limit } => print_json(&impact_analysis(&store, &targets, depth, Some(limit))?, compact),
        Trace { entry_point, depth } => print_json(&trace_flow(&store, &entry_point, depth)?, compact),
        TraceUx { query, depth } => print_json(&trace_ux(&store, &query, depth)?, compact),
        Sequence { query, depth } => print_json(&sequence_trace(&store, &query, depth)?, compact),
        Ticket { query } => print_json(&ticket_context(&store, &query)?, compact),
        DesignDrift => print_json(&compute_design_drift(&store)?, compact),
        FeatureCoverage => print_json(&feature_coverage(&store)?, compact),
        Erd => print_json(&data_erd_map(&store)?, compact),
        Diff { base_snapshot } => print_json(&graph_diff_with_health(&store, &base_snapshot)?, compact),
        Snapshot { name } => {
            let head = store.get_meta("git_head")?.unwrap_or_default();
            let saved = store.save_snapshot(&name, &head)?;
            print_json(&json!({ "snapshot": name, "git_head": head, "edges_saved": saved }), compact)
        }
        Annotate { target_id, body, kind, author } => {
            print_json(&pin_annotation(root, &mut store, &target_id, &body, &kind, &author)?.saved, compact)
        }
        SyncTickets { from_file, provider, mapping, provider_cmd, allow_custom_cmd } => {
            let config = load_config(root)?;
            let fields = config.tickets.field_mappings.get(mapping.as_deref().unwrap_or(&provider));
            let report = if let Some(cmd) = provider_cmd {
                if !allow_custom_cmd && !is_repo_trusted(root, cartographer_home) {
                    let root = root.display();
                    bail!("refusing to execute --provider-cmd in untrusted repository `{root}`; pass --allow-custom-cmd or run `the-cartographer --repo {root} repos trust` first");
                }
                sync_tickets_from_custom_cmd(root, &mut store, &cmd, &provider, fields)?
            } else if from_file.is_none() && provider.eq_ignore_ascii_case("github") {
                sync_tickets_from_github_cli(root, &mut store)?
            } else {
                let path = from_file.unwrap_or_else(|| project_path(root, "tickets.json"));
                sync_tickets_from_file(root, &mut store, &path, &provider, fields)?
            };
            let _ = probe_capabilities(root, &store);
            print_json(&report, compact)
        }
        SyncDesign { from_file } => {
            let path = from_file.unwrap_or_else(|| project_path(root, SYNCED_DESIGNS));
            let report = sync_design_from_file(root, &mut store, &path)?;
            let _ = probe_capabilities(root, &store);
            print_json(&report, compact)
        }
        PrWalkthrough { base, format, out } => {
            let report = generate_pr_walkthrough(root, &store, &base)?;
            match (format.eq_ignore_ascii_case("json"), out) {
                (true, None) => print_json(&report, compact),
                (true, Some(path)) => write_report(&path, &serde_json::to_string_pretty(&report)?, "PR walkthrough JSON"),
                (false, None) => {
                    println!("{}", report.markdown);
                    Ok(())
                }
                (false, Some(path)) => write_report(&path, &report.markdown, "PR walkthrough"),
            }
        }
        Check { policy } => {
            let report = evaluate_policy(root, &store, policy.as_deref())?;
            print_json(&report, compact)?;
            if !report.passed {
                std::process::exit(1);
            }
            Ok(())
        }
        Report { out } => {
            let report = generate_bounded_markdown_report(&store, &project.repo_name)?;
            match out {
                Some(path) => write_report(&path, &report, "architecture report"),
                None => {
                    println!("{report}");
                    Ok(())
                }
            }
        }
        Export { html, title } => {
            let title = title.as_deref().unwrap_or(&project.repo_name);
            print_json(&export_offline_html_to_path(&store, title, &html)?, compact)
        }
    }
}

/// On stderr, because programs read the answers on stdout.
fn suggest_migration(root: &Path) {
    if dir_in(root) == OLD_DIR {
        eprintln!("[the-cartographer] This project still uses {OLD_DIR}. Run `the-cartographer migrate` to rename it to {DIR}.");
    }
}

fn write_report(path: &Path, text: &str, what: &str) -> Result<()> {
    std::fs::write(path, text)?;
    println!("Wrote {what} to {}", path.display());
    Ok(())
}

fn print_json<T: Serialize>(val: &T, compact: bool) -> Result<()> {
    if compact {
        println!("{}", serde_json::to_string(val)?);
    } else {
        println!("{}", serde_json::to_string_pretty(val)?);
    }
    // As for an unknown symbol, so that a script notices
    if serde_json::to_value(val)?["status"] == "not_found" {
        std::process::exit(1);
    }
    Ok(())
}

/// Every answer is about the files as they are now.
fn sync_and_enrich_if_dirty(repo_root: &Path, store: &mut GraphStore) -> Result<()> {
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
            root.join(".git").exists() || root.join(dir_in(root)).is_dir()
        })
        .collect();
    repos.sort_by(|a, b| a.as_path().cmp(b.as_path()));
    repos.dedup();
    repos
}

fn refresh_repo(repo: &RepoRoot, storage_mode: StorageMode, cartographer_home: &Path) -> Result<()> {
    let identity = build_repo_identity(repo, None, storage_mode, cartographer_home);
    let (mut store, is_new) = open_repo(&identity, cartographer_home)?;
    if !is_new {
        sync_and_enrich_if_dirty(&identity.repo_root, &mut store)?;
    }
    Ok(())
}

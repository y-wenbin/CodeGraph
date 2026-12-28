//! The command line: commands, options and their defaults.

use clap::{builder::RangedU64ValueParser, value_parser, Args, Parser, Subcommand};
use cartographer_cli::tool_schemas::{CONTEXT_TOKENS, FLOW_DEPTH, IMPACT_DEPTH, LISTS_BY_FILE, LOCATE_LIMIT, OVERVIEW_NODES, UX_DEPTH};
use cartographer_graph::{
    ContextIntent, DEFAULT_IMPACT_LIMIT, MAX_ANSWER_TOKENS, MAX_OVERVIEW_NODES, MIN_CONTEXT_TOKENS, MIN_OVERVIEW_NODES,
};
use std::path::PathBuf;

/// Refuses other numbers, where the tools of the MCP server would use the nearest and say so.
fn between(min: usize, max: usize) -> RangedU64ValueParser<usize> {
    RangedU64ValueParser::new().range(min as u64..=max as u64)
}

#[derive(Parser)]
#[command(
    name = "the-cartographer",
    version,
    about = "The free, agnostic and local knowledge graph for you and your agents",
    after_help = LISTS_BY_FILE
)]
pub struct Cli {
    /// Project to work on: a path, repo_id or unique project name (default: the project around the
    /// current folder)
    #[arg(long, global = true)]
    pub repo: Option<PathBuf>,

    /// Optional custom path to SQLite DB (defaults to <repo>/.cartographer/graph.db or central store)
    #[arg(long, global = true)]
    pub db: Option<PathBuf>,

    /// Store SQLite DB in ~/.cartographer/repos/<repo_id>/graph.db instead of inside <repo>/.cartographer/
    #[arg(long, global = true)]
    pub central_store: bool,

    /// Print compact single-line JSON (ideal for shell-based AI agent harnesses)
    #[arg(long, global = true)]
    pub compact: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum HookEvent {
    /// Bring the index of the opened projects up to date
    SessionStart,
}

#[derive(Subcommand)]
pub enum ReposAction {
    /// List all repositories on this device that The Cartographer has indexed
    List,
    /// Remove deleted or moved repository paths from the device registry
    Prune,
    /// Trust the target repository to allow custom shell ticket adapters (--provider-cmd)
    Trust,
    /// Revoke custom shell command trust for the target repository
    Untrust,
}

#[derive(Args)]
pub struct McpServerOptions {
    #[arg(long, default_value = "127.0.0.1")]
    pub host: String,
    #[arg(long, default_value_t = 7421)]
    pub port: u16,
    /// Also accept HTTP requests for this host name, and from web pages on it (repeatable)
    #[arg(long)]
    pub allow_host: Vec<String>,
    /// Disable write operations (e.g. annotate) for locked-down or review-only agents
    #[arg(long)]
    pub read_only: bool,
}

#[derive(Subcommand)]
pub enum Commands {
    #[command(flatten)]
    InProject(ProjectCommand),
    /// Run the multi-repo JSON-RPC 2.0 MCP server (stdio or Streamable HTTP)
    Mcp {
        /// Transport mode: stdio (default) or http (Streamable HTTP for remote/open-source harnesses)
        #[arg(long, default_value = "stdio", ignore_case = true, value_parser = ["stdio", "http"])]
        transport: String,
        #[command(flatten)]
        server: McpServerOptions,
    },
    /// Run a shared multi-repo Streamable HTTP MCP daemon serving all projects on this device
    Daemon {
        #[command(flatten)]
        server: McpServerOptions,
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
    /// Configure The Cartographer's MCP server & skills for Claude Code, Antigravity, Codex, OpenCode, Cursor, VS Code / Copilot, or OSS harnesses
    Setup {
        #[arg(long, default_value = "auto")]
        harness: String,
        #[arg(long, default_value = "global")]
        scope: String,
        /// Binary path or command name to write into harness configs (default: `the-cartographer` when it is
        /// on PATH, otherwise the path of this executable, or `npx` with `--scope project`)
        #[arg(long)]
        binary: Option<String>,
        /// Make harnesses start The Cartographer through `npx -y @y-wenbin/the-cartographer@latest` (needs Node.js, no install)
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
    /// Rename the project folder and files that still have the product's old name, CodeGraph
    Migrate {
        /// Rename the folder in the home folder instead of the one in this project
        #[arg(long)]
        home: bool,
    },
    /// Diagnose the installation, SQLite WAL/FTS5 health, embedded UI, and detected harnesses
    Doctor,
    /// Manage the registry of repositories and the trust policy on this device
    Repos {
        #[command(subcommand)]
        action: ReposAction,
    },
}

/// Commands that work on the graph of one project
#[derive(Subcommand)]
pub enum ProjectCommand {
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
        /// domains or modules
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
        #[arg(long, default_value_t = LOCATE_LIMIT)]
        limit: usize,
    },
    /// Build a deterministic, token-budgeted context pack around a symbol
    Context {
        target: String,
        /// edit, debug or refactor
        #[arg(long, default_value = "edit")]
        intent: ContextIntent,
        /// Tokens, from 500 to 6000
        #[arg(long, default_value_t = CONTEXT_TOKENS, value_parser = between(MIN_CONTEXT_TOKENS, MAX_ANSWER_TOKENS))]
        budget: usize,
    },
    /// Compute blast radius, impacted tests, UI buttons, prototypes, features, and git warnings
    Impact {
        targets: Vec<String>,
        #[arg(long, default_value_t = IMPACT_DEPTH, value_parser = value_parser!(i64).range(0..))]
        depth: i64,
        /// Most entries in each list; the answer counts what it leaves out
        #[arg(long, default_value_t = DEFAULT_IMPACT_LIMIT)]
        limit: usize,
    },
    /// Trace directed execution flow from a code entry point
    Trace {
        entry_point: String,
        #[arg(long, default_value_t = FLOW_DEPTH)]
        depth: usize,
    },
    /// Trace end-to-end Design/Prototype -> UI Button -> Route -> Backend -> DB Table flow
    TraceUx {
        query: String,
        #[arg(long, default_value_t = UX_DEPTH)]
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
    /// Sync design/prototype metadata snapshot (.cartographer/design.json)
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
    /// Generate a conclusion-first PR Architecture Walkthrough, compared from where HEAD left a git ref (e.g. main, HEAD~1)
    PrWalkthrough {
        #[arg(long, default_value = "HEAD~1")]
        base: String,
        /// Output format: json or md
        #[arg(long, default_value = "json", ignore_case = true, value_parser = ["json", "md", "markdown"])]
        format: String,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Enforce .cartographer/policy.yaml architecture gates in CI (exits non-zero on violation)
    Check {
        /// Policy YAML, which has to exist (default: <repo>/.cartographer/policy.yaml, if there is one)
        #[arg(long)]
        policy: Option<PathBuf>,
    },
    /// Return a token-bounded whole-repository topology overview
    Overview {
        /// From 10 to 500
        #[arg(long, default_value_t = OVERVIEW_NODES, value_parser = between(MIN_OVERVIEW_NODES, MAX_OVERVIEW_NODES))]
        max_nodes: usize,
        #[arg(long)]
        scope: Option<String>,
    },
    /// Trace ordered cross-layer swimlane interactions from an entry point
    Sequence {
        query: String,
        #[arg(long, default_value_t = UX_DEPTH)]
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
}

# CodeGraph — Multi-Harness Plugin Distribution, Packaging & Scalability Plan

This roadmap details how to evolve **CodeGraph** from a local developer repository into a **public, zero-friction GitHub repository and multi-harness plugin** installable across **Claude Code**, **OpenAI Codex CLI**, **Google Antigravity**, **OpenCode**, **DeepSeek / open-source agent harnesses**, Cursor, Gemini CLI, and shell-only agents.

---

## Architecture Overview: Write Once, Ship to Every Harness

```mermaid
flowchart TB
    subgraph Core ["Single Native Rust Binary (codegraph)"]
        Bin["CLI + Tree-sitter (10 langs) + SQLite WAL/FTS5"]
        UI["Embedded Explorer UI + Classic ELK Web Worker\n(rust-embed — zero Node/pnpm required)"]
        MCPStdio["MCP Server (stdio JSON-RPC 2.0 + roots/list)"]
        MCPHttp["MCP Server (Streamable HTTP / SSE — optional)"]
        Setup["codegraph setup / doctor\n(Auto-detects & configures user harnesses)"]
    end

    subgraph Canonical ["Canonical Agent Intelligence (Single Source of Truth)"]
        Skills["skills/\n• codegraph-workflow/SKILL.md\n• codegraph-impact/SKILL.md\n• codegraph-product/SKILL.md"]
        Rules["rules/AGENTS.md\n(When to use graph vs. grep)"]
        Hooks["hooks/\n(SessionStart index · PostEdit incremental sync)"]
    end

    subgraph Harnesses ["Generated / Native Harness Adapters"]
        CC["Claude Code\n.claude-plugin/plugin.json\n.claude-plugin/marketplace.json\n.mcp.json + hooks/hooks.json"]
        AGY["Google Antigravity\nplugins/antigravity/plugin.json\nmcp_config.json + rules/AGENTS.md"]
        CDX["OpenAI Codex CLI\nplugins/codex/plugin.json\ncodex mcp add / config.toml"]
        OC["OpenCode\nplugins/opencode/opencode.jsonc\n.opencode/skills + MCP skills"]
        OSS["DeepSeek & Open-Source Harnesses\n(OpenHands, SWE-agent, Cline, Goose, Aider)\nStdio/HTTP MCP + --format json CLI"]
    end

    Core --> Canonical
    Canonical --> CC
    Canonical --> AGY
    Canonical --> CDX
    Canonical --> OC
    Canonical --> OSS
```

---

## Core Design Principles for Open-Source Adoption

1. **Zero-Runtime-Dependency Install**: End users should never need Rust, Cargo, Node.js, pnpm, or Python installed. One prebuilt native binary (`codegraph`, published by `y-wenbin/CodeGraph`) bundles the CLI, MCP server, HTTP/SSE server, and compiled Explorer UI + ELK Web Worker via compile-time `build.rs` asset embedding.
2. **Multi-Repository Same-Device Isolation**: A single user working across many projects on one machine (even projects sharing the same folder basename such as `/work/api` and `/personal/api`) gets strict isolation via:
   - Deterministic 16-char canonical `repo_id = blake3(canonical_root)[..16]` stored in SQLite `meta` and returned in every MCP `repo_context` envelope.
   - Device-wide registry at `~/.codegraph/registry.json` (`codegraph repos list` / `prune` + MCP `list_repos`).
   - Dual storage modes: default per-repo `<repo>/.codegraph/graph.db` (auto-excluded via `.git/info/exclude`) OR `--central-store` (`~/.codegraph/repos/<repo_id>/graph.db` with zero files written inside the repository).
   - One global `codegraph mcp` server handling multiple projects simultaneously via MCP `roots/list`, `roots/set`, and per-call `repo` arguments (accepting path, `file://` URI, `repo_id`, or unique project name).
3. **Single Source of Truth for Harness Bundles**: Skills, rules, and hook definitions live once in canonical directories; a build/sync script generates harness-native manifests for Claude Code, Antigravity, Codex, OpenCode, and generic harnesses with zero drift.
4. **MCP-First + Shell-Agent Fallback**: Harnesses with native MCP get all 13 tools + MCP Prompts & Resources; open-source or bash-only harnesses (e.g., DeepSeek / SWE-agent / custom Python loops) get the exact same token-budgeted payloads via `codegraph --format json ...` + portable `AGENTS.md` instructions.
5. **Enterprise & Community Trust by Default**: 100% local, zero telemetry, optional `--read-only` MCP mode, and explicit opt-in before executing any repository-defined shell commands (`--provider-cmd`).

---

## Phased Implementation Plan (Phases D1 – D5)

### Phase D1 — Self-Contained Binary & Multi-Workspace MCP Core (`crates/codegraph-cli`)

1. **Embed Explorer UI Assets Inside the Binary**:
   - Add `rust-embed` (feature-gated `embed-ui`, enabled by default in release builds) to embed `packages/explorer-ui/dist/` (HTML, CSS, split JS chunks, and `elk-worker.min-*.js`) directly inside `codegraph`.
   - Keep `--ui-dist <dir>` as a live override for frontend development.
   - Result: `codegraph serve` works from any directory on any machine with zero external asset paths.
2. **Dynamic Workspace Root Resolution in MCP (`mcp.rs`)**:
   - Remove the assumption that one static `--repo <path>` is pinned at MCP server startup:
     1. Accept an optional `repo` string parameter on all 13 MCP tools (essential for multi-root workspaces and monorepos).
     2. Implement MCP `roots/list` negotiation + `notifications/roots/list_changed` handling so global plugin installations automatically track the user's active project.
     3. Fall back to `CODEGRAPH_REPO` env var → current working directory walking up to nearest `.git` / `.codegraph` directory.
   - Maintain a lightweight LRU cache of open `GraphStore` handles keyed by canonical repo root (with WAL mode).
   - **Auto-Bootstrap on First Query**: If `.codegraph/graph.db` does not exist yet, automatically run an initial incremental index before answering, and append `.codegraph/graph.db*` to `.git/info/exclude` (never touching the repo's committed `.gitignore`).
3. **MCP Prompts, Resources & Streamable HTTP Transport**:
   - Expose MCP `prompts/list` & `prompts/get` (`orient_repo`, `safe_edit_plan`, `trace_bug`, `ux_audit`) and `resources/list` (`codegraph://capabilities`, `codegraph://arch-map`, `codegraph://product-map`).
   - Add optional `--transport http --port 7421` (Streamable HTTP / SSE MCP) alongside default `--transport stdio` so containerized, remote, and Python-based open-source harnesses (DeepSeek / OpenHands / LangGraph) can connect seamlessly.
4. **Compact Agent CLI Output (`--format json|toon|md`)**:
   - Ensure every CLI subcommand supports deterministic `--format json` and `--compact` output for shell-based open-source coding harnesses that do not speak MCP.

---

### Phase D2 — Canonical Skills, Rules & Native Multi-Harness Plugin Manifests

Create a single canonical agent guidance layer and generate native plugin bundles for every target harness:

```text
.
├── skills/                          # Canonical Agent Skills (portable SKILL.md format)
│   ├── codegraph-orient/SKILL.md    # Orient in unfamiliar repos via capabilities + arch_map
│   ├── codegraph-safe-edit/SKILL.md # Mandatory context_pack + impact_analysis before editing
│   └── codegraph-product/SKILL.md   # trace_ux, ticket_context, design_drift workflows
├── rules/
│   └── codegraph-agent-rules.md     # Concise always-on steering rule (<400 tokens)
├── .claude-plugin/                  # Claude Code native plugin + marketplace catalog
│   ├── plugin.json
│   └── marketplace.json
├── .mcp.json                        # Claude Code / Cursor / generic MCP root config
├── hooks/
│   └── hooks.json                   # Claude Code lifecycle hooks (SessionStart / PostToolUse)
└── plugins/
    ├── antigravity/                 # Google Antigravity plugin bundle
    │   ├── plugin.json              # Strict schema: name, displayName, description, logo, suggestedPrompts (3)
    │   ├── mcp_config.json          # Namespaced `codegraph` MCP server entry
    │   ├── hooks.json               # Incremental sync hook
    │   ├── assets/logo.svg          # Square >=128x128 transparent high-contrast icon
    │   ├── rules/AGENTS.md          # Generated from rules/codegraph-agent-rules.md
    │   └── skills/                  # Synced from canonical skills/
    ├── codex/                       # OpenAI Codex CLI plugin + TOML template
    │   ├── plugin.json              # Portable manifest with extensions.com.openai
    │   ├── config.snippet.toml      # [mcp_servers.codegraph] template
    │   └── skills/
    ├── opencode/                    # OpenCode plugin + config template
    │   ├── opencode.snippet.jsonc   # mcp.servers.codegraph + skills paths
    │   └── skills/
    └── generic-oss/                 # DeepSeek, OpenHands, SWE-agent, Cline, Goose, Aider
        ├── AGENTS.md                # Drop-in system prompt snippet (MCP + CLI fallback)
        ├── mcp-stdio.json           # Generic stdio MCP snippet
        └── mcp-http.json            # Generic Streamable HTTP MCP snippet
```

#### Harness Compatibility Matrix

| Harness | Discovery / Install Mechanism | MCP Transport | Skills / Rules | Auto-Sync Hooks |
|---|---|---|---|---|
| **Claude Code** | `/plugin marketplace add <owner>/codegraph` → `/plugin install codegraph` | `.mcp.json` (stdio) | `skills/*/SKILL.md` | `hooks/hooks.json` (`SessionStart`, `PostToolUse`) |
| **Google Antigravity** | `~/.gemini/config/plugins/codegraph/` or `.agents/plugins/codegraph/` (or Marketplace) | `mcp_config.json` (stdio, namespaced `codegraph`) | `skills/*/SKILL.md` + `rules/AGENTS.md` | `hooks.json` |
| **OpenAI Codex CLI** | `codex mcp add codegraph -- codegraph mcp` or `plugins/codex/` | `~/.codex/config.toml` / `.codex/config.toml` | `skills/*/SKILL.md` + `AGENTS.md` | Optional git hook |
| **OpenCode** | `opencode mcp add codegraph -- codegraph mcp` or `opencode.jsonc` | `mcp.servers.codegraph` (local stdio) | `.opencode/skills/` + MCP skills | OpenCode plugin hook |
| **DeepSeek / Open-Source Harnesses** | `codegraph setup --harness generic-mcp` or `--harness shell-agent` | Stdio MCP, Streamable HTTP MCP, or CLI `--format json` | Portable `AGENTS.md` + `SKILL.md` | Optional git post-commit / file watcher |

- Add `scripts/sync_harness_manifests.py` (or `codegraph dev sync-plugins`) + CI drift check ensuring `plugins/*` and `.claude-plugin/*` stay 100% synchronized with `skills/` and `Cargo.toml` version.

---

### Phase D3 — Universal `codegraph setup` Installer & Multi-Channel Release Distribution

1. **Built-In `codegraph setup` & `codegraph doctor` Subcommands**:
   - `codegraph setup [--harness auto|claude-code|antigravity|codex|opencode|cursor|generic-mcp|shell-agent] [--scope global|project] [--dry-run]`:
     - Detects installed harnesses safely on macOS, Linux, and Windows.
     - **Idempotent, non-destructive config merging**:
       - Claude Code: writes/updates `.mcp.json` or prints `/plugin marketplace add` instructions.
       - Antigravity: copies the complete bundle to `~/.gemini/config/plugins/codegraph/` (global) or `.agents/plugins/codegraph/` (project) — **never** hand-edits `~/.gemini/config/config.json` (preserving live reload and user permissions).
       - Codex: runs `codex mcp add` or safely merges `[mcp_servers.codegraph]` in TOML using `toml_edit`.
       - OpenCode: safely merges `mcp.servers.codegraph` in `opencode.jsonc` or invokes `opencode mcp add`.
       - DeepSeek / Generic OSS: prints/writes `AGENTS.md` + `mcp-stdio.json` / `mcp-http.json`.
   - `codegraph doctor`: verifies binary version, SQLite WAL + FTS5 support, git availability, detected harnesses, and runs a <50 ms self-check.
2. **Cross-Platform Automated Releases (`.github/workflows/release.yml`)**:
   - Build & attach signed archives + SHA256 checksums on every tagged release (`v*`) for:
     - `aarch64-apple-darwin` (Apple Silicon macOS)
     - `x86_64-apple-darwin` (Intel macOS)
     - `x86_64-unknown-linux-gnu` & `aarch64-unknown-linux-gnu` (Linux)
     - `x86_64-pc-windows-msvc` (Windows)
3. **Distribution Channels**:
   - **Shell / PowerShell Installer**: `curl -fsSL https://raw.githubusercontent.com/<owner>/codegraph/main/install.sh | sh` and `irm .../install.ps1 | iex`.
   - **Homebrew Tap**: `brew install <owner>/tap/codegraph` (auto-updated by release workflow).
   - **npm / npx Thin Binary Wrapper (`packages/npm-cli` → `@codegraph/cli`)**: Enables zero-preinstall MCP configs (`"command": "npx", "args": ["-y", "@codegraph/cli", "mcp"]`) across Claude Code, Codex, OpenCode, and Cursor — downloads the verified native binary once into user cache.
   - **Crates.io**: `cargo install codegraph-cli` for Rust developers.

---

### Phase D4 — Large-Codebase Scalability, Extensibility & Security Hardening

1. **Monorepo & Large-Scale Performance (10k → 250k+ files)**:
   - **Incremental Partial Clustering**: On single-file edits during MCP/watcher sync, re-compute summaries and cluster cohesion *only* for the touched file's module/domain rather than re-clustering the entire graph.
   - **`.codegraphignore` & Smart Guardrails**: Auto-skip minified JS bundles, generated protobuf/codegen directories, lockfiles, and files >1 MB (configurable in `.codegraph/config.yaml`).
   - **Batched SQLite Transactions & Memory Caps**: Stream file extraction in bounded Rayon chunks (e.g., 256 files per commit batch) so peak RAM stays flat (<250 MB) even on 100k-file monorepos.
   - **Optional Shared Local Daemon (`codegraph daemon`)**: When multi-agent swarms (e.g., 4–8 parallel subagents) query the same repository concurrently, share a single background watcher + warm SQLite WAL connection pool over Unix domain socket / named pipe.
2. **Community-Extensible Language & Framework Plugins**:
   - Formalize `LanguageExtractor` and `UiExtractor` traits in `codegraph-parser` so contributors can add Vue, Svelte, Angular, SwiftUI, Kotlin/Compose, Ruby, PHP, or Scala cleanly.
   - Support declarative user rules in `.codegraph/rules/*.yaml` (custom RPC/route patterns, internal ORM table mappings, bespoke event buses) without recompiling Rust.
3. **Security & Untrusted-Repository Guardrails**:
   - **Read-Only MCP Mode (`--read-only`)**: Disables `annotate` and `.codegraph/product.yaml` writes for sandboxed or review-only agent runs.
   - **Untrusted Repo Protection**: Never auto-execute `.codegraph/config.yaml` `custom_cmd` hooks unless the repo path is explicitly trusted in `~/.config/codegraph/trusted_repos.json` (or passed via explicit CLI flag `--allow-custom-cmd`).
   - **Zero Telemetry & Offline-First**: Guarantee no outbound network calls except explicit user-invoked sync adapters (`sync-tickets --provider github`, etc.).

---

### Phase D5 — Open-Source GitHub Repository Polish & Cross-Harness Verification

1. **Repository & Community Standards**:
   - Dual `MIT OR Apache-2.0` license, `CONTRIBUTING.md`, `SECURITY.md`, `CHANGELOG.md`, GitHub issue/PR templates.
   - `.github/workflows/ci.yml`: Runs Rust unit/integration tests, TypeScript Vitest + Vite build (asserting zero chunk warnings & `<500 kB` entry), manifest drift check, and cross-OS smoke tests on `macos-latest`, `ubuntu-latest`, and `windows-latest`.
   - Dedicated harness quickstarts under `docs/harnesses/` (`claude-code.md`, `antigravity.md`, `codex.md`, `opencode.md`, `deepseek-and-oss.md`).

2. **Verification Plan (Backtesting + Forward Testing for Phases D1–D5)**:
   - **D1 Verification**:
     - Run the compiled `codegraph` binary copied to an isolated `/tmp` directory (with zero access to the source repo) and verify `codegraph serve` renders the Explorer UI + ELK Web Worker (`200 OK`, `application/javascript`) from embedded bytes.
     - Test MCP `roots/list` dynamic switching between two separate repos in one stdio session without restarting the server.
     - Test auto-bootstrap on an unindexed repo (`locate` auto-indexes and adds `.codegraph/graph.db*` to `.git/info/exclude`, keeping `git status --porcelain` empty).
   - **D2 Verification**:
     - Schema validation tests for `.claude-plugin/plugin.json`, `.claude-plugin/marketplace.json`, `.mcp.json`, `plugins/antigravity/plugin.json` (no unknown top-level fields, `<=3` `suggestedPrompts`, valid relative `logo`), `plugins/codex/config.snippet.toml`, and `plugins/opencode/opencode.snippet.jsonc`.
   - **D3 Verification**:
     - Forward test `codegraph setup --harness <each> --scope project` inside a `tempdir()` verifying idempotent merge (running twice produces identical valid JSON/TOML without clobbering existing user servers).
     - Test `codegraph doctor` exit code `0` and JSON diagnostics output.
   - **D4 Verification**:
     - Synthetic **10,000-file / 50,000-node scale test**: verify initial batched index memory boundedness, single-file incremental dirty sync `<200 ms`, and FTS5 `locate` / `context_pack` `<50 ms`.
     - Security test: verify `--read-only` rejects `annotate` over MCP, and untrusted `custom_cmd` is blocked by default.

---

## v1.0 Pre-Release Enhancements (Phases E1 – E4)

Before tagging `v1.0.0`, CodeGraph incorporates high-leverage capabilities inspired by both Graphify (agent-authored semantic knowledge + complete-graph topology) and Archify (offline single-file HTML compilation, multi-lens diagrams, PR walkthroughs, and CI policy gates), engineered for maximum speed and minimal bundle footprint:

1. **Phase E1 — `O(dirty)` Incremental Enrichment & Commit-Verified Agent Knowledge**:
   - Additive `SCHEMA_VERSION = 3` (`enriched_hash` per file) so secondary extractors (`framework`, `ui`, `design`, `inline_tickets`) skip untouched files and partial domain re-clustering keeps live edits `< 30 ms`.
   - New MCP tools `upsert_concept` & `link_nodes` (16 tools total) persisting `Provenance::AgentInferred` nodes/edges to git-committable `.codegraph/knowledge.yaml` with mandatory `source_file:line` + `verified_commit` anchor checks and automatic stale-link flagging.
2. **Phase E2 — Complete Graph Overview, Sequence/ERD Lenses, PR Walkthrough & CI Policy Gate**:
   - `full_graph_overview`, `sequence_trace` (swimlanes), and `data_erd_map` (tables + readers/writers + events) queries.
   - `codegraph pr-walkthrough --base main` (conclusion-first PR architecture delta + impacted UI/prototypes/tests) and `codegraph check` enforcing `.codegraph/policy.yaml` layer rules, cycle limits, and design-drift gates in CI.
3. **Phase E3 — Compact Portable Offline HTML Export (`codegraph export --html`)**:
   - Pre-computes deterministic coordinates in Rust to output a **~40–80 kB self-contained offline HTML artifact** (no 1.59 MB ELK worker bloat) with Dark/Light theme, fuzzy search, Complete Graph / Zoom 0–3 / Sequence / ERD / PR Diff tabs, upstream/downstream tracing, SVG/PNG export, and atomic temp-file delivery.
4. **Phase E4 — World-Class Explorer UI Redesign**:
   - **56px Left Navigation Rail**, **Multi-Repo Switcher Pill**, **`⌘K` Command Palette**, **Hybrid Canvas2D Complete Graph** (60 FPS at 5,000+ nodes with cluster halos, hover spotlight & minimap) + **ELK Classic Web Worker SVG** for focused views, **Provenance Layer Filter Chips**, **Tabbed Collapsible Right Inspector**, and one-click SVG/PNG/HTML export.

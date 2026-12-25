<p align="center">
  <img src="docs/assets/images/codegraph-banner.png" alt="CodeGraph snowy owl banner" width="440">
</p>

<p align="center"><strong>The free, local and system-agnostic knowledge graph for building and shipping products.</strong></p>

<p align="center">
  <a href="https://github.com/y-wenbin/CodeGraph/stargazers"><img alt="GitHub Stars" src="https://img.shields.io/github/stars/y-wenbin/CodeGraph?style=flat&color=2a49c9"></a>
  <a href="https://github.com/y-wenbin/CodeGraph/releases"><img alt="Version" src="https://img.shields.io/github/v/release/y-wenbin/CodeGraph?style=flat&color=2a49c9&label=version"></a>
  <a href="https://www.npmjs.com/package/@y-wenbin/codegraph"><img alt="npm installs" src="https://img.shields.io/npm/dt/%40y-wenbin%2Fcodegraph?style=flat&color=2a49c9&label=installs"></a>
  <img alt="19 MCP tools" src="https://img.shields.io/badge/MCP%20tools-19-2a49c9">
  <img alt="16 languages" src="https://img.shields.io/badge/languages-16-2a49c9">
  <a href="LICENSE-MIT"><img alt="License: MIT or Apache-2.0" src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-2a49c9"></a>
</p>

**Currently viewing in:**

| 🌐 | **English** | [简体中文](README_ZH.md) | [日本語](README_JA.md) |
| :---: | :---: | :---: | :---: |

<p align="center">
  <img src="docs/assets/images/codegraph-cover.png" alt="CodeGraph Explorer showing Ring, Web, and Impact views across dark and light themes" width="100%">
</p>

**Contents**

| Readme Contents | | | | |
| :---: | :---: | :---: | :---: | :---: |
| [Summary](#summary) | [Demo](#demo) | [Quick Start](#quick-start) | [Use Cases](#use-cases) | [License](#license) |
| **Important Links** | | | | |
| [Configuration](docs/configuration.md) | [Explorer](docs/explorer.md) | [CLI](docs/cli-reference.md) | [MCP Tools](docs/mcp-reference.md) | [Troubleshooting](docs/troubleshooting.md) |

---

# Summary

Building products goes beyond just understanding the codebase — there is a need to internalise context and knowledge from external systems as well (such as ticket management systems, designs, prototypes, and architectural decisions).

Incorporating that product context helps both developers and AI coding agents understand how a codebase connects to specific product features, what depends on what, and what might break before a single line is edited.

CodeGraph reads your repository once and keeps that knowledge fresh in a local SQLite graph.

## What Differentiates CodeGraph?

**Being agnostic.** CodeGraph endeavours to adapt to your product development ecosystem rather than forcing you into a new stack.

If you are building a product with design tools and a ticket tracker, CodeGraph links the full vertical slice of a feature:

```text
Ticket → Feature → Design → Button → Handler → Route → Service → Table or event → E2E test
```

If you are just working with code, CodeGraph leaves those layers out and builds a pure code graph *(pun intended)*.

**One shared graph for agents, humans, and CI.** AI agents query compact, token-budgeted JSON over MCP (19 tools across stdio or HTTP); you explore the full repository visually in the embedded Explorer; and CI runs `codegraph check` to catch architectural regressions before merge.

**Every link carries its provenance.** Each edge records whether it came from AST parsing, framework rules, git history, your product manifest, or commit-verified agent knowledge (which automatically flags itself stale if the anchored line changes).

**CodeGraph stays on your machine.** It ships as a single native binary with a local SQLite database — no cloud service, no required account, and zero telemetry. It plugs into your AI harness of choice (Claude Code, Google Antigravity, Codex CLI, Cursor, OpenCode, DeepSeek Harness, or any MCP/shell agent), and your work stays on your device.

| Creator’s Note | |
| :---: | :--- |
| <img src="docs/assets/images/creator-avatar.png" alt="y-wenbin" width="84"><br>[y-wenbin](https://github.com/y-wenbin) | *“CodeGraph was first created for personal use, and I eventually decided to open-source it. I hope that it will benefit you and improve your product development experience. CodeGraph was created with inspiration from GitHub projects like [Graphify](https://github.com/Graphify-Labs/graphify) and [Archify](https://github.com/tt-a1i/archify), but differs in execution. Do visit their respective GitHub repositories and evaluate which is best for your use case. Lastly, I am still new to building products and eager to learn, so I welcome constructive feedback on how to improve CodeGraph!”* |

---

# Demo

<p align="center">
  <a href="docs/assets/video/codegraph-walkthrough-en.mp4">
    <img src="docs/assets/gifs/impact.gif" alt="Finding a symbol in Explorer and opening Impact to see 25 affected symbols and 7 tests to run" width="100%">
  </a>
</p>

<p align="center"><a href="docs/assets/video/codegraph-walkthrough-en.mp4">Watch the full walkthrough video (68 seconds, English captions, no audio)</a></p>

## Explore It Yourself

The Explorer is compiled directly into the `codegraph` binary — nothing extra to install. Rather than hiding details behind a summary, it renders every symbol across three switchable map layouts: **Ring** (what depends on what), **Web** (what belongs together), and **Tree** (what rests on what).

<p align="center"><img src="docs/assets/gifs/map.gif" alt="Explorer map transitioning smoothly between Ring, Web, and Tree layouts" width="100%"></p>

| View | Question it answers |
| --- | --- |
| **Map** | How is this codebase put together? |
| **Data** | Who reads and writes each table or event? |
| **Product** | Does every feature have a design, implementation, and test? |
| **Health** | Where is this codebase fragile? |
| **Changes** | What did my work do to the structure? |
| **Links** | What connects directly to this symbol? |
| **Flow** | What runs, step by step? |
| **Impact** | If I change this, what can break? |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/images/explorer-ring-dark.png">
    <img src="docs/assets/images/explorer-ring-light.png" alt="CodeGraph Explorer Ring layout showing every symbol and cross-file dependencies" width="100%">
  </picture>
</p>

See the [Explorer guide](docs/explorer.md) for walkthrough screenshots of all eight views and keyboard shortcuts.

---

# Quick Start

### 1. Install

All installers verify SHA-256 checksums against the published release archive before extracting.

**macOS and Linux (x64 & ARM64)**

```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.sh | sh
```

**Windows (PowerShell, x64 & ARM64)**

```powershell
irm https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.ps1 | iex
```

**Zero-preinstall via `npx`**

```sh
npx -y @y-wenbin/codegraph doctor
```

**Build from source** (requires Rust 1.80+, Node 20+, and `pnpm`)

```sh
git clone https://github.com/y-wenbin/CodeGraph.git
cd CodeGraph
pnpm --dir packages/explorer-ui install
pnpm --dir packages/explorer-ui build
cargo install --path crates/codegraph-cli
```

Confirm everything is ready:

```sh
codegraph doctor
```

### 2. Index a Repository and Open the Explorer

```sh
cd /path/to/your/repo
codegraph index
codegraph serve
```

Open <http://127.0.0.1:7420> in your browser. CodeGraph writes `.codegraph/graph.db` and automatically excludes it in `.git/info/exclude` so your `git status` stays clean.

<p align="center"><img src="docs/assets/gifs/quickstart.gif" alt="Terminal running codegraph index across 131 files followed by codegraph serve" width="82%"></p>

### 3. Connect Your Coding Agent

Let CodeGraph detect and configure your installed harnesses automatically (preserving all existing settings):

```sh
codegraph setup --harness auto --scope global
```

Add `--dry-run` first if you want to preview every file it will touch. Or configure a specific tool directly:

- **Claude Code**: `claude mcp add --scope user codegraph -- codegraph mcp` (or `codegraph setup --harness claude-code --scope global`, which merges cleanly into `~/.claude.json`)
- **Google Antigravity / Codex / Cursor / OpenCode / DeepSeek Harness**: see the [Harness Setup Guide](docs/harnesses/README.md)

### 4. Ask Your First Question

Paste this into your coding agent:

```text
Use CodeGraph to explain how this repository is structured.
Then tell me the three highest-risk symbols to modify and why.
```

For a full 10-minute walkthrough with the sample app and your first CI policy rule, follow the [Quickstart Guide](docs/quickstart.md).

---

# Use Cases

### What Are You Trying to Find Out?

| Your question | Text search | Language server | CodeGraph |
| --- | :---: | :---: | :---: |
| Where does this name appear? | ✓ | ✓ | ✓ |
| Who calls this function? | Partly | ✓ | ✓ |
| Which tests should I run after this change? | | | ✓ |
| Which UI button triggers this code? | | | ✓ |
| Which tables or events does one click touch? | | | ✓ |
| Which code belongs to this ticket? | | | ✓ |
| Can CI block an unwanted dependency path? | | | ✓ |
| Can I safely rename this symbol across files? | | ✓ | |

CodeGraph complements your editor — it does not try to replace your language server.

### Follow a Click All the Way to the Database

```sh
codegraph trace-ux "Pay Now"
```

<p align="center"><img src="docs/assets/gifs/trace-ux.gif" alt="Flow view stepping from the Pay Now button through the API route to the orders table and order.created event" width="100%"></p>

In one call, CodeGraph traces the button through `handlePay` → `POST /api/orders` → `saveOrderRecord` → `inventory` / `orders` / `order.created`, alongside linked design prototypes and E2E tests.

### Give Your Agent the Right Context (Without Blowing the Token Budget)

Before editing shared code, your agent calls `context_pack` and `impact_analysis` to pull callers, contracts, tables, events, pinned ADRs, and linked product context within a strict token budget.

<p align="center"><img src="docs/assets/gifs/agent.gif" alt="context_pack returning callers, tables, events, UI, feature, and ticket for saveOrderRecord in 295 tokens" width="90%"></p>

### Catch Forbidden Dependencies Before Merge

Add architectural rules in `.codegraph/policy.yaml`:

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
```

Run `codegraph check` locally or in GitHub Actions. Any violation exits with code `1` and prints the exact offending path.

<p align="center"><img src="docs/assets/gifs/policy.gif" alt="codegraph check failing because saveDraft in web/ writes directly to the orders table" width="90%"></p>

Read all eight worked examples (including PR architecture walkthroughs, ADR notes, and offline single-file HTML exports) in [Use Cases](docs/use-cases.md).

---

## How It Works

```mermaid
flowchart LR
  A[Your files] -->|Tree-sitter| B[Symbols & calls]
  B -->|Framework rules| C[Routes, tables, events, UI]
  D[Git, tickets, designs] --> E
  C --> E[(SQLite WAL + FTS5)]
  E --> F[MCP server<br>for agents]
  E --> G[Explorer UI<br>for humans]
  E --> H[codegraph check<br>for CI]
```

1. **Parse.** Tree-sitter extracts symbols, imports, heritage, and calls without requiring a build.
2. **Enrich.** Deterministic rules wire HTTP routes, SQL/ORM tables, events, UI controls, feature flags, prototypes, git diff-hunk tickets, and commit-verified agent knowledge.
3. **Stay fresh.** CLI queries, the MCP server, and the Explorer run incremental `O(dirty)` updates automatically whenever files change.

Everything is deterministic — no LLM is needed to build or query the graph. On this repository (131 files, Apple Silicon), a cold index takes ~0.3 s, a single-file incremental update takes well under a second, and FTS5 symbol lookup takes ~20 ms.

## Supported Languages (16)

TypeScript (`.ts`/`.tsx`), JavaScript (`.js`/`.jsx`), Java, Python, Go, Rust, R, C++, C, C#, Swift, MATLAB, Ruby, Kotlin, PHP, and Rattle (`.rt`).

## Honest Limitations

- CodeGraph reads code statically; it does not execute your program, so dynamically constructed calls can be missed.
- Some links are heuristic and clearly marked with their provenance and confidence. If you need compiler-exact resolution, import a [SCIP index](docs/configuration.md#scip-indexes).
- Recommended tests only cover paths visible in the graph — keep running your full test suite in CI.

## Documentation

| Guide | What it covers |
| --- | --- |
| [Quickstart](docs/quickstart.md) | Go from zero to your first graph, connected agent, and CI rule in ~10 minutes |
| [Use Cases](docs/use-cases.md) | Eight real-world workflows with actual outputs |
| [Explorer](docs/explorer.md) | All eight views, screenshots, and keyboard shortcuts |
| [CLI Reference](docs/cli-reference.md) | Every command, flag, and environment variable |
| [MCP Reference](docs/mcp-reference.md) | All 19 tools, 4 prompts, 4 resources, and HTTP daemon setup |
| [Configuration](docs/configuration.md) | Features (`product.yaml`), policies (`policy.yaml`), tickets, designs, and SCIP |
| [Harness Guide](docs/harnesses/README.md) | Per-harness setup for Claude Code, Antigravity, Codex, Cursor, OpenCode, and DeepSeek |
| [Troubleshooting](docs/troubleshooting.md) | Common issues and quick fixes |
| [Security](SECURITY.md) | Local-first trust model, `--read-only`, and checksum verification |

---

## Contributing

Bug reports, ideas, and pull requests are always welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) first, and run the full test suite before opening a PR:

```sh
./scripts/run_all_tests.sh
python3 scripts/sync_harness_manifests.py --check
```

# License

CodeGraph is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

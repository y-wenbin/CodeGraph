<p align="center">
  <img src="docs/assets/images/codegraph-banner.png" alt="CodeGraph: The free, agnostic and local knowledge graph for you and your agents" width="100%">
</p>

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

| Readme Contents | | | | | |
| :---: | :---: | :---: | :---: | :---: | :---: |
| [Summary](#summary) | [Demo](#demo) | [Quick Start](#quick-start) | [Use Cases](#use-cases) | [How It Works](#how-it-works) | [License](#license) |
| **Important Links** | | | | | |
| [Configuration](docs/configuration.md) | [Explorer](docs/explorer.md) | [CLI](docs/cli-reference.md) | [MCP Tools](docs/mcp-reference.md) | [Troubleshooting](docs/troubleshooting.md) | [Quickstart](docs/quickstart.md) |

---

# Summary

**CodeGraph is the free, agnostic and local knowledge graph for you and your agents.**

Building products goes beyond just understanding the codebase — there is a need to internalise context and knowledge from external systems as well (such as ticket management systems, designs, prototypes, and architectural decisions).

Incorporating that product context helps both developers and AI coding agents understand how a codebase connects to specific product features, what depends on what, and what might break before a single line is edited.

CodeGraph reads your repository once and keeps that knowledge fresh in a local SQLite graph.

## What Differentiates CodeGraph?

**Free.** CodeGraph is open source under MIT or Apache-2.0, and needs no account.

**Agnostic.** CodeGraph endeavours to adapt to your product development ecosystem rather than forcing you into a new stack. It reads 16 languages and plugs into your AI harness of choice: Claude Code, Google Antigravity, Codex CLI, Cursor, OpenCode, DeepSeek Harness, or any MCP/shell agent.

If you are building a product with design tools and a ticket tracker, CodeGraph links the full vertical slice of a feature:

```text
Ticket → Feature → Design → Button → Handler → Route → Service → Table or event → E2E test
```

If you are just working with code, CodeGraph leaves those layers out and builds a pure code graph *(pun intended)*.

**Local.** CodeGraph ships as a single native binary with a local SQLite database — no cloud service and zero telemetry. Your work stays on your device.

**For you and your agents.** Everyone works from one shared graph. AI agents query compact, token-budgeted JSON over MCP (19 tools across stdio or HTTP); you explore the full repository visually in the embedded Explorer; and CI runs `codegraph check` to catch architectural regressions before merge.

**Every link carries its provenance.** Each edge records whether it came from AST parsing, framework rules, git history, your product manifest, or commit-verified agent knowledge (which automatically flags itself stale if the anchored line changes).

| Creator’s Note | |
| :---: | :--- |
| <img src="docs/assets/images/creator-avatar.png" alt="y-wenbin" width="84"><br>[y-wenbin](https://github.com/y-wenbin) | *“CodeGraph was first created for personal use, and I eventually decided to open-source it. I hope that it will benefit you and improve your product development experience. CodeGraph was created with inspiration from GitHub projects like [Graphify](https://github.com/Graphify-Labs/graphify) and [Archify](https://github.com/tt-a1i/archify), but differs in execution. Do visit their respective GitHub repositories and evaluate which is best for your use case. Lastly, I am still new to building products and eager to learn, so I welcome constructive feedback on how to improve CodeGraph!”* |

---

# Demo

<p align="center">
  <a href="docs/assets/video/codegraph-walkthrough-en.mp4">
    <img src="docs/assets/gifs/impact.gif" alt="Finding a symbol in Explorer and opening Impact to see 26 affected symbols and 8 tests to run" width="100%">
  </a>
</p>

<p align="center"><a href="docs/assets/video/codegraph-walkthrough-en.mp4">Watch the full walkthrough video (75 seconds, English captions, no audio)</a></p>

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

### Add It to Your Coding Agent

One click, nothing to install first (needs Node.js 18 or newer):

<a href="https://cursor.com/en/install-mcp?name=codegraph&amp;config=eyJjb21tYW5kIjoibnB4IiwiYXJncyI6WyIteSIsIkB5LXdlbmJpbi9jb2RlZ3JhcGgiLCJtY3AiXX0%3D"><img alt="Add CodeGraph to Cursor" src="https://cursor.com/deeplink/mcp-install-dark.svg" height="28"></a>
<a href="https://vscode.dev/redirect?url=vscode%3Amcp%2Finstall%3F%257B%2522name%2522%253A%2522codegraph%2522%252C%2522command%2522%253A%2522npx%2522%252C%2522args%2522%253A%255B%2522-y%2522%252C%2522%2540y-wenbin%252Fcodegraph%2522%252C%2522mcp%2522%255D%257D"><img alt="Install CodeGraph in VS Code" src="https://img.shields.io/badge/VS%20Code-Install%20CodeGraph-2a49c9?style=for-the-badge" height="28"></a>

Or paste this into any coding agent's chat:

```text
Install CodeGraph for me. Run: npx -y @y-wenbin/codegraph setup --harness auto --scope global
Tell me which files it changed. If it left one unchanged, show me the snippet it printed and ask me before you edit that file.
Then remind me to restart this agent so that it loads CodeGraph.
```

<p align="center"><img src="docs/assets/gifs/install.gif" alt="Asking Claude Code to install CodeGraph: it reads the install instructions, installs, connects and verifies on its own" width="90%"></p>

| Agent | Plugin install |
| --- | --- |
| Claude Code | `/plugin marketplace add y-wenbin/CodeGraph`, then `/plugin install codegraph@y-wenbin-codegraph` |
| OpenAI Codex | `codex plugin marketplace add y-wenbin/CodeGraph`, then install CodeGraph from the plugin list |
| Cursor, VS Code / Copilot, Antigravity, OpenCode | `npx -y @y-wenbin/codegraph setup --harness auto --scope global` |

### 1. Install the Command Line Tool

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

Ask your agent:

```text
Build the knowledge graph for this project with CodeGraph, then open the Explorer.
```

<p align="center"><img src="docs/assets/gifs/quickstart.gif" alt="Asking Claude Code to build the knowledge graph: it reads the design, indexes the code, links them, and the Explorer opens" width="90%"></p>

Or run it yourself:

```sh
cd /path/to/your/repo
codegraph index
codegraph serve
```

Open <http://127.0.0.1:7420> in your browser. CodeGraph writes `.codegraph/graph.db` and automatically excludes it in `.git/info/exclude` so your `git status` stays clean.

### 3. Connect Your Coding Agent

Skip this if you used one of the one-click installs above. Otherwise let CodeGraph detect and configure your installed harnesses automatically (preserving all existing settings):

```sh
codegraph setup --harness auto --scope global
```

Add `--dry-run` first if you want to preview every file it will touch. Or configure a specific tool directly:

- **Claude Code**: `claude mcp add --scope user codegraph -- codegraph mcp` (or `codegraph setup --harness claude-code --scope global`, which merges cleanly into `~/.claude.json`)
- **Google Antigravity / Codex / Cursor / VS Code / OpenCode / DeepSeek Harness**: see the [Harness Setup Guide](docs/harnesses/README.md)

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

<p align="center"><img src="docs/assets/gifs/agent.gif" alt="Asking what to know before changing saveOrderRecord: context_pack answers with its caller, tables, event, screen, feature, ticket and missing tests in 295 tokens" width="90%"></p>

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

<p align="center"><img src="docs/assets/gifs/policy.gif" alt="Asking whether a change follows the architecture rules: codegraph check finds that saveDraft in web/ writes directly to the orders table" width="90%"></p>

Read all eight worked examples (including PR architecture walkthroughs, ADR notes, and offline single-file HTML exports) in [Use Cases](docs/use-cases.md).

---

## How It Works

CodeGraph turns your project into a graph: **symbols** (functions, buttons, routes, tables, tickets) and the **links** between them. This section explains how it is stored, how code in different languages is connected, and how tickets and features join in.

The names, links and confidence values in the diagrams are real CodeGraph output, from two tiny sample projects.

- [Why SQLite, WAL and FTS5?](#why-sqlite-wal-and-fts5)
- [How does code in many languages become one graph?](#how-does-code-in-many-languages-become-one-graph)
- [How do tickets, features and designs join the graph?](#how-do-tickets-features-and-designs-join-the-graph)

### Why SQLite, WAL and FTS5?

The graph has to live on your machine, answer in milliseconds, and serve your agent, the Explorer and CI at the same time. That shaped three choices:

| The need | The choice | What it costs |
| --- | --- | --- |
| Nothing to install, run or sign in to | **SQLite** is built into the `codegraph` binary, and the graph is one file: `.codegraph/graph.db` | Following links takes a recursive query, where a graph database has its own query language |
| Read the graph while it is being updated | **WAL** (write-ahead log) keeps new changes in a separate file until they are finished | One writer at a time, and the file must be on a local disk, not a network drive |
| Find a symbol without knowing its exact name | **FTS5**, SQLite's own word index, updates in the same transaction as the graph | A larger database file, and no search by meaning |

**SQLite: a question follows the links.** One table holds the symbols and another holds the links. To find what depends on `orders`, SQLite looks up the links that point at it, then the links that point at those. An index takes it straight to the matching rows.

<p align="center"><img src="docs/assets/gifs/how-graph.gif" alt="A table of links next to a graph. Asking what depends on the orders table first finds save_order and SendReceipt, then create_order and test_save_order, by following matching rows in two hops" width="100%"></p>

Files are also saved as a unit: a file's symbols and its "done" mark are written in one transaction. If indexing is interrupted, no file is left half-saved.

**WAL: nobody waits for the indexer.** Without WAL, a program that is reading can block one that is writing, and the other way round. With WAL, new rows go into a log, and readers keep seeing the last finished version. Your agent can ask a question while a file you just saved is being indexed.

<p align="center"><img src="docs/assets/gifs/how-wal.gif" alt="The indexer adds rows to a log file, SQLite later copies the log into the main file, and the agent, the Explorer and codegraph check read both. A timeline shows a question waiting without WAL and being answered straight away with it" width="100%"></p>

**FTS5: look the word up.** FTS5 works like the index at the back of a book: each word lists the symbols that use it. CodeGraph tries an exact name first, then the word index, and then parts of names if there is still room for results.

<p align="center"><img src="docs/assets/gifs/how-search.gif" alt="Searching for orders: an exact name match scores 100, six word index matches score 50, and two partial name matches score 10" width="100%"></p>

In a test project with 23,922 symbols, a word lookup took under 0.4 ms. Reading every row took about 15 ms.

### How does code in many languages become one graph?

Each file goes through the same five steps, whatever its language. No build is needed, and no AI model is involved, so the same code always gives the same graph.

<p align="center"><img src="docs/assets/gifs/how-pipeline.gif" alt="Five steps from files to graph: find the files, pick the language, read the structure with Tree-sitter, connect names across files, and join the layers with rules. The result is saved in .codegraph/graph.db" width="100%"></p>

1. **Find the files.** CodeGraph skips what git ignores, build folders, and files that have not changed.
2. **Pick the language.** The file extension decides. `.h` and `.m` files are shared by several languages, so their first lines are checked too.
3. **Read the structure.** [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) turns each file into a syntax tree. CodeGraph keeps the symbols, and notes every import and call for the next step.
4. **Connect the names.** Each call is matched to the symbol it means.
5. **Join the layers.** Rules find routes, database tables, events and buttons.

**Different languages meet at the things they share.** TypeScript cannot call a Python function directly, but both mention `POST /api/orders`. CodeGraph makes that route a symbol of its own, and links both sides to it. Tables and events work the same way.

<p align="center"><img src="docs/assets/gifs/how-languages.gif" alt="TypeScript, Python and Go files next to a graph. The TypeScript function pay and the Python function create_order meet at the route POST /api/orders, and Python and Go meet at the event order.created and the table orders" width="100%"></p>

<details>
<summary><strong>How does CodeGraph know which function a call means?</strong></summary>

<br>

Many functions share a name, so CodeGraph looks in the nearest place first. Every link records how it was found and how certain it is. If the clues run out, there is no link: a missing link is easier to spot than a wrong one.

<p align="center"><img src="docs/assets/gifs/how-resolve.gif" alt="Five checks in order for the call save_order: same file, imported file, matching object, only one in the folder, only one in the project. The second check matches, giving a link with confidence 0.90" width="100%"></p>

For compiler-level precision, you can import a [SCIP index](docs/configuration.md#scip-indexes).

</details>

<details>
<summary><strong>What happens when I save a file?</strong></summary>

<br>

Only the files you changed are read again. The imports and calls of every other file are already in the database, so links between files are rebuilt from there and come out the same as in a fresh index.

| On an Apple Silicon Mac | Files read | Indexing time |
| --- | ---: | ---: |
| This repository, first time | 141 | about 0.14 s |
| This repository, after changing one file | 1 | about 0.08 s |
| A larger project, first time | 2,156 | about 3.3 s |

These times cover steps 1 to 4. Step 5 adds a little more: the whole command took about 0.17 s after changing one file.

</details>

### How do tickets, features and designs join the graph?

Tickets, features and designs are symbols too. CodeGraph finds them in four places, and links each one to the code it belongs to.

<p align="center"><img src="docs/assets/gifs/how-links.gif" alt="Comments, product.yaml, a ticket tracker and commit messages lead to a Figma design, a Checkout feature and the ticket SHOP-12, which link to the screen, button, route and function that belong to them" width="100%"></p>

| Where | What you do | What it links |
| --- | --- | --- |
| Commit messages | Write the ticket ID, as in `SHOP-12 Save each order once` | The ticket to the files and functions you changed |
| Comments in the code | Write `// @ticket SHOP-12`, or paste a Figma or Framer address | The ticket or design to that code |
| [`.codegraph/product.yaml`](docs/configuration.md#features) | Name a feature, and list its routes, folders or buttons | The feature to its code, designs, specs and tickets |
| [Your ticket tracker](docs/configuration.md#tickets) | Run `codegraph sync-tickets` with a JSON, YAML or CSV export, GitHub Issues, or your own script | Each ticket's title and status, and its features |

The first two need no setup. You can start there, and add features later.

Comments are picked up by themselves when you save a file. Commit messages are read when you run `codegraph index`.

`product.yaml` describes a feature by its routes, folders and buttons, not by a fixed list of functions. New code in those places joins the feature by itself.

<details>
<summary><strong>How does a commit lead to one exact function?</strong></summary>

<br>

Git records which lines each commit changed, and the graph knows which lines each function covers. Where they overlap, CodeGraph adds a link.

<p align="center"><img src="docs/assets/gifs/how-commit.gif" alt="Commit SHOP-12 changes line 2 of api/store.py. Lines 1 to 3 belong to save_order, so that function is linked to the ticket. The function total on lines 6 and 7 is not" width="100%"></p>

The changed lines are compared with your code as it is now, so a link from an old commit can be off if the code has moved since. By default, CodeGraph reads the last 200 commits. To change that number, [set `tickets.diff_hunk_commits`](docs/configuration.md#link-tickets-to-code).

</details>

Once everything is linked, you can ask in either direction: `codegraph ticket SHOP-12` lists the code behind a ticket, and `codegraph impact save_order` shows what a change could affect.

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

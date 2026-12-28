<p align="center">
  <img src="docs/assets/images/the-cartographer-banner.png" alt="The Cartographer: The free, agnostic and local knowledge graph for you and your agents" width="100%">
</p>

<p align="center">
  <a href="https://github.com/y-wenbin/the-cartographer/stargazers"><img alt="GitHub Stars" src="https://img.shields.io/github/stars/y-wenbin/the-cartographer?style=flat&color=2a49c9"></a>
  <a href="https://github.com/y-wenbin/the-cartographer/releases"><img alt="Version" src="https://img.shields.io/github/v/release/y-wenbin/the-cartographer?style=flat&color=2a49c9&label=version"></a>
  <a href="https://www.npmjs.com/package/@y-wenbin/the-cartographer"><img alt="npm installs" src="https://img.shields.io/npm/dt/%40y-wenbin%2Fthe-cartographer?style=flat&color=2a49c9&label=installs"></a>
  <img alt="19 MCP tools" src="https://img.shields.io/badge/MCP%20tools-19-2a49c9">
  <img alt="16 languages" src="https://img.shields.io/badge/languages-16-2a49c9">
  <a href="LICENSE-MIT"><img alt="License: MIT or Apache-2.0" src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-2a49c9"></a>
</p>

<table width="100%">
  <tr>
    <th width="10%" align="center">🌐</th>
    <th width="30%" align="center"><strong>English</strong></th>
    <th width="30%" align="center"><a href="README_ZH.md">简体中文</a></th>
    <th width="30%" align="center"><a href="README_JA.md">日本語</a></th>
  </tr>
</table>

<p align="center">
  <strong>Jump to:</strong>
  <a href="#demo">Demo</a> ·
  <a href="#summary">Summary</a> ·
  <a href="#quick-start">Quick Start</a> ·
  <a href="#use-cases">Use Cases</a> ·
  <a href="#how-it-works">How It Works</a> ·
  <a href="#license">License</a>
  <br>
  <strong>Docs:</strong>
  <a href="docs/quickstart.md">Quickstart</a> ·
  <a href="docs/explorer.md">Explorer</a> ·
  <a href="docs/cli-reference.md">CLI</a> ·
  <a href="docs/mcp-reference.md">MCP Tools</a> ·
  <a href="docs/configuration.md">Configuration</a> ·
  <a href="docs/troubleshooting.md">Troubleshooting</a>
</p>

<br>

---

# Demo

https://github.com/user-attachments/assets/cbfa3104-9f80-4864-bed2-92774646ff27

<br>

---

# Summary

**The Cartographer is a free, agnostic, local-first knowledge graph for you and your AI coding agents.**

Shipping software isn't just about reading code. Real context lives across tickets, designs, prototypes, and architectural decisions — and when that context is scattered, both developers and AI agents end up guessing what connects to what and what might break.

The Cartographer reads your repository once, builds a map of how everything fits together, and keeps it fresh in a local SQLite database.

<br>

## What Makes It Different

1. **Product-to-Code Context, Not Just Code Search**
   Most tools stop at symbols and imports. When you use designs and a ticket tracker, The Cartographer connects the full vertical slice of a feature:
   ```text
   Ticket → Feature → Design → Button → Handler → Route → Service → Table or event → E2E test
   ```
   Working on a pure codebase? It skips those layers automatically with zero extra setup.

2. **Radical Honesty About Certainty & Gaps**
   Every link records where it came from (syntax tree, framework rule, git history, manifest, or agent note). Calls are marked *certain* only when the source proves what a name means at that spot — weaker matches are explicitly labelled as guesses or logged as unresolved with a reason, and every reply tells you what was truncated or unreadable.

3. **100% Local, Free, and Built for Both Humans & Agents**
   One native binary, one local SQLite file, zero cloud services, zero telemetry, dual-licensed under MIT / Apache-2.0. Agents query over MCP (19 tools across stdio or HTTP, capped at 24,000 characters), you explore visually in the embedded Explorer, and CI runs `the-cartographer check` to block forbidden dependencies before merge.

<br>

---

## Creator's Note

<table width="100%">
  <tr>
    <td width="22%" align="center"><img src="docs/assets/images/creator-avatar.png" alt="y-wenbin" width="84"><br><a href="https://github.com/y-wenbin">y-wenbin</a></td>
    <td width="78%" align="left"><em>“I originally built The Cartographer for myself, and eventually decided to open-source it in the hope that it makes building products a bit smoother for you too. It took inspiration from <a href="https://github.com/Graphify-Labs/graphify">Graphify</a> and <a href="https://github.com/tt-a1i/archify">Archify</a>, though it takes a different approach — definitely check out their repos as well to see what fits your workflow best. I’m still learning a lot about building products, so constructive feedback is always genuinely welcome.”</em></td>
  </tr>
</table>

<br>

### Behind the Name & Mascot

- **The Snowy Owl (*ukpik*):** In Inuit tradition, the snowy owl is a quiet guide and keeper of wisdom. That's the role I want this tool to play — sitting beside you and your agents, seeing the whole landscape, and helping you navigate it.
- **The Cartographer:** A cartographer draws maps. The map doesn't make the journey for you — it shows where you are, what connects to what, and what you'll disturb if you move something.

<br>

---

## Supported Languages (16)

<table width="100%">
  <tr>
    <td width="20%" align="center"><img height="32" alt="TypeScript" src="https://github.com/user-attachments/assets/4389b910-0ff5-47ee-874d-2b52ef0ee5f2" /><br><strong>TypeScript</strong><br><sub><code>.ts</code> <code>.tsx</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="JavaScript" src="https://github.com/user-attachments/assets/1ddbbb22-6fac-4772-b005-73c6378511e6" /><br><strong>JavaScript</strong><br><sub><code>.js</code> <code>.jsx</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="Java" src="https://github.com/user-attachments/assets/1851a1e8-c6ff-400b-a20e-ac6d4797dbfc" /><br><strong>Java</strong><br><sub><code>.java</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="Python" src="https://github.com/user-attachments/assets/4688d7fc-a5b3-4c75-9d9c-2c7e5971b66b" /><br><strong>Python</strong><br><sub><code>.py</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="Go" src="https://github.com/user-attachments/assets/e780653e-3e7c-43fd-b9d0-59aaff1615f3" /><br><strong>Go</strong><br><sub><code>.go</code></sub></td>
  </tr>
  <tr>
    <td width="20%" align="center"><img height="32" alt="Rust" src="https://github.com/user-attachments/assets/76cb2552-052a-4ea5-ae32-0ab7f5ac1809" /><br><strong>Rust</strong><br><sub><code>.rs</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="R" src="https://github.com/user-attachments/assets/7a205700-f692-4666-8d93-c090c1be6ad0" /><br><strong>R</strong><br><sub><code>.r</code> <code>.R</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="C++" src="https://github.com/user-attachments/assets/6f8449f9-3202-41df-8a2d-cbdc8b87d723" /><br><strong>C++</strong><br><sub><code>.cpp</code> <code>.hpp</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="C" src="https://github.com/user-attachments/assets/547c0ba3-2005-4276-8127-b560d4b7cf17" /><br><strong>C</strong><br><sub><code>.c</code> <code>.h</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="C#" src="https://github.com/user-attachments/assets/c9c7274f-6340-4d9f-a72c-ffa419f93fdb" /><br><strong>C#</strong><br><sub><code>.cs</code></sub></td>
  </tr>
  <tr>
    <td width="20%" align="center"><img height="32" alt="Swift" src="https://github.com/user-attachments/assets/0be191cd-0e0b-45a7-9b51-c9cb27a35478" /><br><strong>Swift</strong><br><sub><code>.swift</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="MATLAB" src="https://github.com/user-attachments/assets/4aac14f7-0448-419d-8e79-1890382efee1" /><br><strong>MATLAB</strong><br><sub><code>.m</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="Ruby" src="https://github.com/user-attachments/assets/4514ab42-13a7-4d13-a52e-dfe5bc68517a" /><br><strong>Ruby</strong><br><sub><code>.rb</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="Kotlin" src="https://github.com/user-attachments/assets/07a13790-e7cb-47b8-9020-f035d80c2b77" /><br><strong>Kotlin</strong><br><sub><code>.kt</code> <code>.kts</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="PHP" src="https://github.com/user-attachments/assets/a38c80d0-e9b7-4d23-ab4f-f9ce63b85763" /><br><strong>PHP</strong><br><sub><code>.php</code></sub></td>
  </tr>
  <tr>
    <td width="20%" align="center"><img height="32" alt="Rattle" src="https://github.com/user-attachments/assets/f9d84b7a-d87b-446c-bf8a-972574bcb3ec" /><br><strong>Rattle</strong><br><sub><code>.rt</code></sub></td>
    <td width="20%"></td>
    <td width="20%"></td>
    <td width="20%"></td>
    <td width="20%"></td>
  </tr>
</table>

<br>

---

## Explore It Visually

The Explorer is compiled right into `the-cartographer` — nothing extra to install. It opens on a Start page with three questions (*What does this feature do?*, *What breaks if I change this?*, *What changed in this branch?*) and takes you straight to the right view.

**Flow**, **Impact**, and **Changes** lead with a plain-English one-sentence summary. For the *Pay Now* button in the sample app, Flow says: *"Pay Now reaches 3 functions across 2 packages, requests POST /api/orders, writes to orders, reads inventory and publishes order.created."*

The Map renders every symbol in three switchable layouts: **Ring** (dependencies), **Web** (clusters), and **Tree** (hierarchy).

<br>

<p align="center"><img src="docs/assets/gifs/map.gif" alt="Explorer map transitioning smoothly between Ring, Web, and Tree layouts" width="100%"></p>

<br>

<table width="100%">
  <tr>
    <th width="22%" align="left">View</th>
    <th width="78%" align="left">Question it answers</th>
  </tr>
  <tr><td><strong>Start</strong></td><td>What do you want to know?</td></tr>
  <tr><td><strong>Map</strong></td><td>How is this codebase put together?</td></tr>
  <tr><td><strong>Data</strong></td><td>Who reads and writes each table or event?</td></tr>
  <tr><td><strong>Product</strong></td><td>Does every feature have a design, implementation, and test?</td></tr>
  <tr><td><strong>Health</strong></td><td>Where is this codebase fragile?</td></tr>
  <tr><td><strong>Changes</strong></td><td>What did my branch do to the structure?</td></tr>
  <tr><td><strong>Links</strong></td><td>What connects directly to this symbol?</td></tr>
  <tr><td><strong>Flow</strong></td><td>What runs, step by step?</td></tr>
  <tr><td><strong>Impact</strong></td><td>If I change this, what could break?</td></tr>
</table>

<br>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/images/explorer-ring-dark.png">
    <img src="docs/assets/images/explorer-ring-light.png" alt="Explorer Ring layout showing every symbol and cross-file dependencies" width="100%">
  </picture>
</p>

See the [Explorer Guide](docs/explorer.md) for a tour of every view and keyboard shortcut.

<br>

---

# Quick Start

> **Coming from CodeGraph?** Same project, new name — your existing setup keeps working. See [Migrating from CodeGraph](docs/migrating-from-codegraph.md) for details.

<br>

### Add It to Your Coding Agent

One click, nothing to preinstall (requires Node.js 18+):

<a href="https://cursor.com/en/install-mcp?name=the-cartographer&amp;config=eyJjb21tYW5kIjoibnB4IiwiYXJncyI6WyIteSIsIkB5LXdlbmJpbi90aGUtY2FydG9ncmFwaGVyQGxhdGVzdCIsIm1jcCJdfQ=="><img alt="Add The Cartographer to Cursor" src="https://cursor.com/deeplink/mcp-install-dark.svg" height="28"></a>
<a href="https://vscode.dev/redirect?url=vscode%3Amcp%2Finstall%3F%257B%2522name%2522%253A%2522the-cartographer%2522%252C%2522command%2522%253A%2522npx%2522%252C%2522args%2522%253A%255B%2522-y%2522%252C%2522%2540y-wenbin%252Fthe-cartographer%2540latest%2522%252C%2522mcp%2522%255D%257D"><img alt="Install The Cartographer in VS Code" src="https://img.shields.io/badge/VS%20Code-Install%20The%20Cartographer-2a49c9?style=for-the-badge" height="28"></a>

Or paste this into your agent's chat:

```text
Install The Cartographer for me. Run: npx -y @y-wenbin/the-cartographer setup --harness auto --scope global
Tell me which files it changed. If it left one unchanged, show me the snippet it printed and ask me before you edit that file.
Then remind me to restart this agent so that it loads The Cartographer.
```

<br>

<p align="center"><img src="docs/assets/gifs/install.gif" alt="Asking a coding agent to install The Cartographer: it runs setup and doctor" width="90%"></p>

<br>

<table width="100%">
  <tr>
    <th width="30%" align="left">Agent</th>
    <th width="70%" align="left">Plugin / Setup Command</th>
  </tr>
  <tr>
    <td>Claude Code</td>
    <td><code>/plugin marketplace add y-wenbin/the-cartographer</code>, then <code>/plugin install the-cartographer@y-wenbin-the-cartographer</code></td>
  </tr>
  <tr>
    <td>OpenAI Codex</td>
    <td><code>codex plugin marketplace add y-wenbin/the-cartographer</code>, then install from the plugin list</td>
  </tr>
  <tr>
    <td>Cursor, VS Code / Copilot, Antigravity, OpenCode</td>
    <td><code>npx -y @y-wenbin/the-cartographer setup --harness auto --scope global</code></td>
  </tr>
</table>

Plugins pin the exact release version they ship with, so updating the plugin updates The Cartographer. See the [Harness Guide](docs/harnesses/README.md#getting-new-versions) for updating other install methods.

<br>

### 1. Install the CLI

All installers verify SHA-256 checksums before extracting.

**macOS & Linux (x64 / ARM64)**
```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.sh | sh
```

**Windows PowerShell (x64 / ARM64)**
```powershell
irm https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.ps1 | iex
```

**Zero-install via `npx`**
```sh
npx -y @y-wenbin/the-cartographer doctor
```

**Build from source** (Rust 1.80+, Node 20+, `pnpm`)
```sh
git clone https://github.com/y-wenbin/the-cartographer.git
cd the-cartographer
pnpm --dir packages/explorer-ui install && pnpm --dir packages/explorer-ui build
cargo install --path crates/cartographer-cli
```

Verify the install:
```sh
the-cartographer doctor
```

<br>

### 2. Index a Repo & Open the Explorer

Ask your agent:
```text
Build the knowledge graph for this project with The Cartographer, then open the Explorer.
```

<br>

<p align="center"><img src="docs/assets/gifs/quickstart.gif" alt="Building the knowledge graph and opening the Explorer" width="90%"></p>

<br>

Or run it directly:
```sh
cd /path/to/your/repo
the-cartographer index
the-cartographer serve
```

Open <http://127.0.0.1:7420>. The Cartographer writes `.cartographer/graph.db` and adds it to `.git/info/exclude` so your `git status` stays clean (the `graph.db.lock` file beside it prevents concurrent note edits). If you only use an agent, you can skip `index` — the first query builds it automatically.

<br>

### 3. Connect Your Agent & Ask Your First Question

If you didn't use a one-click install above, auto-configure your installed harnesses (add `--dry-run` to preview first):

```sh
the-cartographer setup --harness auto --scope global
```

*(For per-harness instructions, see the [Harness Guide](docs/harnesses/README.md).)* Then try:

```text
Use The Cartographer to explain how this repository is structured.
Then tell me the three highest-risk symbols to modify and why.
```

Want a 10-minute hands-on tour with the sample app and a CI rule? Follow the [Quickstart Guide](docs/quickstart.md).

<br>

---

# Use Cases

### Where The Cartographer Fits

<table width="100%">
  <tr>
    <th width="46%" align="left">Question</th>
    <th width="18%" align="center">Text search</th>
    <th width="18%" align="center">Language server</th>
    <th width="18%" align="center">The Cartographer</th>
  </tr>
  <tr><td>Where does this name appear?</td><td align="center">✓</td><td align="center">✓</td><td align="center">✓</td></tr>
  <tr><td>Who calls this function?</td><td align="center">Partly</td><td align="center">✓</td><td align="center">✓</td></tr>
  <tr><td>Which tests should I run after this change?</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>Which UI button triggers this code?</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>Which tables or events does one click touch?</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>Which code belongs to this ticket?</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>Can CI block an unwanted dependency path?</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>Can I safely rename a symbol across files?</td><td align="center"></td><td align="center">✓</td><td align="center"></td></tr>
</table>

The Cartographer complements your editor — it doesn't try to replace your language server.

<br>

### Trace a Click All the Way to the Database

```sh
the-cartographer trace-ux "Pay Now"
```

<p align="center"><img src="docs/assets/gifs/trace-ux.gif" alt="Tracing the Pay Now button through the API route to tables and events" width="100%"></p>

One call traces `Pay Now` → `handlePay` → `POST /api/orders` → `saveOrderRecord` → `inventory` / `orders` / `order.created`, alongside linked prototypes and E2E tests.

<br>

### Give Agents Tight Context & Blast Radius

Before editing shared code, agents call `context_pack` for callers, contracts, tables, events, pinned notes, and product context within a token budget.

<p align="center"><img src="docs/assets/gifs/agent.gif" alt="context_pack returning structured context for saveOrderRecord" width="90%"></p>

<br>

Then `impact_analysis` (or `the-cartographer impact`) lists dependents and reachable tests across calls, imports, HTTP routes, and events:

<p align="center"><img src="docs/assets/gifs/impact.gif" alt="Finding a symbol in Explorer and opening Impact to see affected symbols and tests to run" width="100%"></p>

Here is part of the answer for `saveOrderRecord` in the [sample app](fixtures/product-demo):

```json
"status": "partial",
"reasons": [{ "code": "depth_limit_reached", "message": "More dependents lie beyond depth 3." }],
"totals": { "affected_symbols": 4, "affected_files": 2, "tests_to_run": 1 },
"tests_to_run": [{
  "file": "tests/checkout.spec.ts",
  "symbols": [{
    "name": "testExpressCheckoutE2e",
    "line": 1,
    "depth": 5,
    "path": ["registerOrderRoutes", "POST /api/orders", "handlePay", "Pay Now"]
  }]
}]
```

Affected symbols default to depth 3 (and explicitly say when more exist), tests search to depth 10 to cross API boundaries, lists cap at 50 entries, and `totals` always gives the full count. In this repo, across six sampled symbols, reading the affected files in full was **6× to 70×** longer than the `impact_analysis` reply (e.g. **7.3×** for `detect_file_cycles`).

<br>

### Keep the "Why" Next to the Code

With `upsert_concept`, agents record *why* code is written a certain way (`why`, `rejected`, `if_broken`, `source`) in `.cartographer/knowledge.yaml` so you can review it in git. Each note is anchored to a symbol and a real commit — if that symbol changes or disappears, the note automatically flags itself stale until someone re-verifies it:

```json
"stale": true,
"stale_reason": "the code of `function::api/orders.ts::saveOrderRecord` changed after it was verified at f5c2cb6",
"summary": "[STALE: do not rely on this] saveOrderRecord writes the order before the event goes out."
```

<br>

### Block Forbidden Dependencies in CI

Define rules in `.cartographer/policy.yaml`:

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
```

Run `the-cartographer check` locally or in GitHub Actions. Violations exit `1` with the exact path — and rules that match `0` files fail loudly too (preventing typos like `webb/**` from silently passing CI; set `allow_empty: true` if intentional). By default, `forbid_paths` only follows links with confidence `≥ 0.90` (configurable via [`min_confidence`](docs/configuration.md#rules)) so guesses never break a build.

<br>

<p align="center"><img src="docs/assets/gifs/policy.gif" alt="the-cartographer check catching a forbidden UI-to-database path" width="90%"></p>

<br>

For pull requests, `the-cartographer pr-walkthrough --base main --format md` summarizes structural changes from the branch's merge-base and notes if `main` has moved on. See all eight worked examples in [Use Cases](docs/use-cases.md).

<br>

---

# How It Works

The Cartographer turns your project into **symbols** (functions, buttons, routes, tables, tickets) and the **links** between them. Every diagram below uses real output from sample projects.

- [Why SQLite, WAL, and FTS5?](#why-sqlite-wal-and-fts5)
- [How multi-language code becomes one graph](#how-multi-language-code-becomes-one-graph)
- [How tickets, features, and designs join in](#how-tickets-features-and-designs-join-in)

<br>

### Why SQLite, WAL, and FTS5?

<table width="100%">
  <tr>
    <th width="28%" align="left">Need</th>
    <th width="42%" align="left">Choice</th>
    <th width="30%" align="left">Trade-off</th>
  </tr>
  <tr>
    <td>Zero setup, no daemon or login</td>
    <td><strong>SQLite</strong> embedded in <code>the-cartographer</code> — one file: <code>.cartographer/graph.db</code></td>
    <td>Graph walks use recursive SQL instead of a graph query language</td>
  </tr>
  <tr>
    <td>Query while indexing</td>
    <td><strong>WAL</strong> (write-ahead log) isolates in-flight writes from readers</td>
    <td>Single writer at a time; needs a local disk (not a network mount)</td>
  </tr>
  <tr>
    <td>Fast fuzzy symbol lookup</td>
    <td><strong>FTS5</strong> full-text index updated in the same transaction</td>
    <td>Larger DB file; lexical search, not semantic embeddings</td>
  </tr>
</table>

<br>

**SQLite: every question follows the links.** One table holds symbols and another holds links. To find what depends on `orders`, SQLite follows incoming links hop by hop via indexes, and each file commits atomically so an interrupted index never leaves half-saved data.

<p align="center"><img src="docs/assets/gifs/how-graph.gif" alt="Following links in SQLite from the orders table to callers and tests" width="100%"></p>

<br>

**WAL: nobody waits for the indexer.** New rows write to a write-ahead log while readers keep querying the last committed snapshot, so your agent can ask questions while a saved file is being re-indexed.

<p align="center"><img src="docs/assets/gifs/how-wal.gif" alt="WAL allowing reads while the indexer writes" width="100%"></p>

<br>

**FTS5: look the word up.** The Cartographer checks exact names first, then the FTS5 word index, then partial matches. In a 23,922-symbol benchmark repo, a word lookup took **< 0.4 ms** versus ~15 ms for a full scan.

<p align="center"><img src="docs/assets/gifs/how-search.gif" alt="Exact match, FTS5 word index, and partial match lookup order" width="100%"></p>

<br>

### How Multi-Language Code Becomes One Graph

Every file runs through the same deterministic five-step pipeline — no build step, no LLM calls:

<p align="center"><img src="docs/assets/gifs/how-pipeline.gif" alt="Five-step indexing pipeline from files to SQLite graph" width="100%"></p>

1. **Discover files** — skips gitignored paths, build directories, and unchanged files.
2. **Detect language** — by extension, plus header inspection for ambiguous `.h` and `.m` files.
3. **Parse structure** — [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) extracts symbols, imports, and calls.
4. **Resolve names** — connects calls to targets across files with explicit confidence scores.
5. **Join layers** — framework rules link routes, tables, events, and UI elements.

<br>

**Different languages meet at shared contracts.** TypeScript cannot call a Python function directly, but both reference `POST /api/orders`, `orders`, or `order.created`. The Cartographer models those contracts as nodes and links both sides to them.

<p align="center"><img src="docs/assets/gifs/how-languages.gif" alt="TypeScript, Python, and Go connecting through shared routes, events, and tables" width="100%"></p>

<br>

<details>
<summary><strong>How calls are resolved &amp; confidence scores</strong></summary>

<br>

Many functions share a name, so The Cartographer checks the nearest scope first and records how certain each link is:

<p align="center"><img src="docs/assets/gifs/how-resolve.gif" alt="Resolution order and confidence scoring" width="100%"></p>

<table width="100%">
  <tr>
    <th width="56%" align="left">Evidence in source</th>
    <th width="20%" align="right">Confidence</th>
    <th width="24%" align="left">Label</th>
  </tr>
  <tr><td>Declared in local scope, or method on a same-file type</td><td align="right">0.95</td><td>Certain</td></tr>
  <tr><td>Clear import, or method on a known cross-file type</td><td align="right">0.90</td><td>Certain</td></tr>
  <tr><td>Name fits, but receiver type or import is uncertain</td><td align="right">0.60 – 0.72</td><td>Inferred</td></tr>
  <tr><td>Multiple candidates fit equally well</td><td align="right">0.40</td><td>Ambiguous</td></tr>
</table>

If nothing fits, The Cartographer records no link — a wrong link is worse than a missing one. Instead, it logs the call in `unresolved_calls` with a reason (`unexported_target`, `cross_language`, `external_module`, `builtin_method`, `common_name`, `other_symbol`, or `ambiguous`). Need compiler-exact links? Import a [SCIP index](docs/configuration.md#scip-indexes).

</details>

<details>
<summary><strong>Incremental updates &amp; speed on save</strong></summary>

<br>

Only changed files are re-parsed; cross-file links are rebuilt from stored references so incremental indexes match fresh ones byte-for-byte.

<table width="100%">
  <tr>
    <th width="50%" align="left">Apple Silicon Mac (steps 1–4)</th>
    <th width="25%" align="right">Files read</th>
    <th width="25%" align="right">Time</th>
  </tr>
  <tr><td>This repository, cold index</td><td align="right">257</td><td align="right">~0.34 s</td></tr>
  <tr><td>This repository, 1-file edit</td><td align="right">1</td><td align="right">~0.20 s</td></tr>
  <tr><td>Larger project, cold index</td><td align="right">2,156</td><td align="right">~3.3 s</td></tr>
</table>

Every MCP query refreshes dirty files automatically and names any file it couldn't read or only read partially (e.g. syntax errors or extreme nesting).

</details>

<br>

### How Tickets, Features, and Designs Join In

Tickets, features, and designs are first-class nodes in the graph, pulled from four places:

<p align="center"><img src="docs/assets/gifs/how-links.gif" alt="Linking commits, comments, product.yaml, and ticket trackers into the graph" width="100%"></p>

<br>

<table width="100%">
  <tr>
    <th width="24%" align="left">Source</th>
    <th width="42%" align="left">What you do</th>
    <th width="34%" align="left">What it links</th>
  </tr>
  <tr><td>Commit messages</td><td>Include the ticket ID (e.g. <code>SHOP-12 Save each order once</code>)</td><td>Ticket → touched files &amp; functions</td></tr>
  <tr><td>Code comments</td><td>Add <code>// @ticket SHOP-12</code> or a Figma / Framer URL</td><td>Ticket or design → that code</td></tr>
  <tr><td><a href="docs/configuration.md#features"><code>.cartographer/product.yaml</code></a></td><td>Define features by routes, folders, or buttons</td><td>Feature → code, designs, specs &amp; tickets</td></tr>
  <tr><td><a href="docs/configuration.md#tickets">Ticket tracker</a></td><td>Run <code>the-cartographer sync-tickets</code> (JSON/YAML/CSV, GitHub Issues, or custom script)</td><td>Ticket titles, statuses &amp; features</td></tr>
</table>

The first two require zero setup. Because `product.yaml` uses selectors instead of hardcoded function lists, new code in those paths joins its feature automatically.

<br>

<details>
<summary><strong>How a commit maps to one exact function</strong></summary>

<br>

Git diff hunks are intersected with each function's line range (default: last 200 commits, configurable via [`tickets.diff_hunk_commits`](docs/configuration.md#link-tickets-to-code)).

<p align="center"><img src="docs/assets/gifs/how-commit.gif" alt="Diff hunk overlapping save_order lines to link commit SHOP-12" width="100%"></p>

</details>

<br>

---

## Honest Limitations

- **Static analysis only** — The Cartographer never executes your code, so dynamically constructed calls can be missed.
- **Strict certainty bar** — Links are marked certain only from scope, imports, or stated/constructed types. Return values of plain functions, loop/closure variables, destructured/list items, union types, untyped parameters, aliased imports (`import { save as store }`), interface dispatch, and wrapped handlers (`asyncHandler(save)`) remain guesses, ambiguous, or unresolved. Import a [SCIP index](docs/configuration.md#scip-indexes) for compiler-grade precision.
- **Empty callers ≠ unused** — Unresolved calls are counted, not linked, so zero callers isn't proof a function is dead.
- **Call-based impact** — Impact follows calls, not type-only annotations.
- **Keep your full CI test suite** — Recommended tests only reflect paths visible in the graph.

<br>

---

## Documentation

<table width="100%">
  <tr>
    <th width="26%" align="left">Guide</th>
    <th width="74%" align="left">What it covers</th>
  </tr>
  <tr><td><a href="docs/quickstart.md">Quickstart</a></td><td>Zero to your first graph, connected agent, and CI rule in ~10 minutes</td></tr>
  <tr><td><a href="docs/use-cases.md">Use Cases</a></td><td>Eight real-world workflows with actual outputs</td></tr>
  <tr><td><a href="docs/explorer.md">Explorer</a></td><td>Every view, screenshots, and keyboard shortcuts</td></tr>
  <tr><td><a href="docs/cli-reference.md">CLI Reference</a></td><td>Every command, flag, and environment variable</td></tr>
  <tr><td><a href="docs/mcp-reference.md">MCP Reference</a></td><td>All 19 tools, 4 prompts, 4 resources, and HTTP daemon setup</td></tr>
  <tr><td><a href="docs/configuration.md">Configuration</a></td><td>Features (<code>product.yaml</code>), policies (<code>policy.yaml</code>), tickets, designs, and SCIP</td></tr>
  <tr><td><a href="docs/harnesses/README.md">Harness Guide</a></td><td>Setup for Claude Code, Antigravity, Codex, Cursor, OpenCode, and DeepSeek</td></tr>
  <tr><td><a href="docs/troubleshooting.md">Troubleshooting</a></td><td>Common issues and quick fixes</td></tr>
  <tr><td><a href="docs/migrating-from-codegraph.md">Migrating from CodeGraph</a></td><td>What changed with the rename, and what keeps working</td></tr>
  <tr><td><a href="SECURITY.md">Security</a></td><td>Local-first trust model, <code>--read-only</code>, and checksum verification</td></tr>
</table>

<br>

---

## Contributing

Bug reports, ideas, and pull requests are always welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) and run the test suite before opening a PR:

```sh
./scripts/run_all_tests.sh
python3 scripts/sync_harness_manifests.py --check
```

<br>

## Acknowledgements

Built with the help of AI coding assistants, including:

<p align="left">
  <img height="32" alt="Anthropic" src="https://github.com/user-attachments/assets/7978b6b8-a03b-4db6-b4ca-2f643b3c99d7" />&nbsp;&nbsp;&nbsp;
  <img height="32" alt="Gemini" src="https://github.com/user-attachments/assets/5b64a424-3410-49d0-9e75-34bd57168433" />
</p>

<br>

---

# License

The Cartographer is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

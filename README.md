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

**Currently viewing in:**

<table>
  <tr>
    <th width="150" align="center">🌐</th>
    <th width="350" align="center"><strong>English</strong></th>
    <th width="350" align="center"><a href="README_ZH.md">简体中文</a></th>
    <th width="350" align="center"><a href="README_JA.md">日本語</a></th>
  </tr>
</table>

<p align="center">
  <img src="docs/assets/images/the-cartographer-cover.png" alt="The Explorer showing Ring, Web, and Impact views across dark and light themes" width="100%">
</p>

**Contents**

<table>
  <tr>
    <th width="200" align="center">Readme Contents</th>
    <th width="200" align="center"></th>
    <th width="200" align="center"></th>
    <th width="200" align="center"></th>
    <th width="200" align="center"></th>
    <th width="200" align="center"></th>
  </tr>
  <tr>
    <td align="center"><a href="#summary">Summary</a></td>
    <td align="center"><a href="#demo">Demo</a></td>
    <td align="center"><a href="#quick-start">Quick Start</a></td>
    <td align="center"><a href="#use-cases">Use Cases</a></td>
    <td align="center"><a href="#how-it-works">How It Works</a></td>
    <td align="center"><a href="#license">License</a></td>
  </tr>
  <tr>
    <td align="center"><strong>Important Links</strong></td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center"></td>
  </tr>
  <tr>
    <td align="center"><a href="docs/configuration.md">Configuration</a></td>
    <td align="center"><a href="docs/explorer.md">Explorer</a></td>
    <td align="center"><a href="docs/cli-reference.md">CLI</a></td>
    <td align="center"><a href="docs/mcp-reference.md">MCP Tools</a></td>
    <td align="center"><a href="docs/troubleshooting.md">Troubleshooting</a></td>
    <td align="center"><a href="docs/quickstart.md">Quickstart</a></td>
  </tr>
</table>

---

# Summary

**The Cartographer is the free, agnostic and local knowledge graph for you and your agents.**

Building products goes beyond just understanding the codebase — there is a need to internalise context and knowledge from external systems as well (such as ticket management systems, designs, prototypes, and architectural decisions).

Incorporating that product context helps both developers and AI coding agents understand how a codebase connects to specific product features, what depends on what, and what might break before a single line is edited.

The Cartographer reads your repository once, draws a map of it, and keeps that map fresh in a local SQLite graph.

## What Differentiates The Cartographer?

**Free.** The Cartographer is open source under MIT or Apache-2.0, and needs no account.

**Agnostic.** It endeavours to adapt to your product development ecosystem rather than forcing you into a new stack. It reads 16 languages and plugs into your AI harness of choice: Claude Code, Google Antigravity, Codex CLI, Cursor, OpenCode, DeepSeek Harness, or any MCP/shell agent.

If you are building a product with design tools and a ticket tracker, The Cartographer links the full vertical slice of a feature:

```text
Ticket → Feature → Design → Button → Handler → Route → Service → Table or event → E2E test
```

If you are just working with code, The Cartographer leaves those layers out and builds a pure code graph.

**Local.** It ships as a single native binary with a local SQLite database — no cloud service and zero telemetry. Your work stays on your device.

**For you and your agents.** Everyone works from one shared graph. AI agents ask over MCP (19 tools, stdio or HTTP) and get compact JSON, never more than 24,000 characters per answer; you explore the full repository visually in the embedded Explorer; and CI runs `the-cartographer check` to catch architectural regressions before merge.

**Every link says how sure it is.** Each link records where it came from: the syntax tree, framework rules, git history, your product manifest, or a note from an agent. A call link counts as certain only when the source shows what the name means at that spot. Anything weaker is marked as a guess, or gets no link and is counted as unresolved, with a reason.

**Answers say what they leave out.** An answer tells you how it matched the name you asked for, whether it was cut short and why, and which files it could not read properly. It gives you facts and totals. Whether a change is safe is still your call.

<table>
  <tr>
    <th width="260" align="center">Creator’s Note</th>
    <th width="940" align="left"></th>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/images/creator-avatar.png" alt="y-wenbin" width="84"><br><a href="https://github.com/y-wenbin">y-wenbin</a></td>
    <td><em>“The Cartographer was first created for personal use, and I eventually decided to open-source it. I hope that it will benefit you and improve your product development experience. The Cartographer was created with inspiration from GitHub projects like <a href="https://github.com/Graphify-Labs/graphify">Graphify</a> and <a href="https://github.com/tt-a1i/archify">Archify</a>, but differs in execution. Do visit their respective GitHub repositories and evaluate which is best for your use case. Lastly, I am still new to building products and eager to learn, so I welcome constructive feedback on how to improve The Cartographer!”</em></td>
  </tr>
</table>

<table>
  <tr>
    <th width="260" align="center">The Snowy Owl</th>
    <td width="940" align="left">In Inuit tradition, the snowy owl, <em>ukpik</em>, is often spoken of as a guide and a keeper of wisdom. That is the role I hope this tool plays: it sits quietly beside you and your agents, sees the whole landscape, and helps you find the way.</td>
  </tr>
  <tr>
    <th width="260" align="center">The Name</th>
    <td width="940" align="left">A cartographer draws maps. That is what this project has been doing from the start: turning a codebase, and the product, designs and tickets around it, into a map that people and agents can both read. The map does not make the journey for you. It shows where you are, what is connected, and what you would disturb by moving something.</td>
  </tr>
</table>

---

# Demo

<p align="center">
  <a href="docs/assets/video/the-cartographer-walkthrough-en.mp4">
    <img src="docs/assets/gifs/impact.gif" alt="Finding a symbol in Explorer and opening Impact to see the symbols it affects and the tests to run" width="100%">
  </a>
</p>

<p align="center"><a href="docs/assets/video/the-cartographer-walkthrough-en.mp4">Watch the full walkthrough video (78 seconds, English captions, no audio)</a></p>

## Explore It Yourself

The Explorer is compiled into `the-cartographer`, so there is nothing extra to install. It opens on a Start page with three questions: what does this feature do, what breaks if I change this, and what changed in this branch. Pick one and it takes you to the view that answers it.

Flow, Impact and Changes begin with a one-sentence answer. For the Pay Now button in the sample app, Flow says: *"Pay Now reaches 3 functions across 2 packages, requests POST /api/orders, writes to orders, reads inventory and publishes order.created."*

The map draws every symbol, in three layouts you can switch between: **Ring** (what depends on what), **Web** (what belongs together), and **Tree** (what rests on what).

<p align="center"><img src="docs/assets/gifs/map.gif" alt="Explorer map transitioning smoothly between Ring, Web, and Tree layouts" width="100%"></p>

<table>
  <tr>
    <th width="260" align="left">View</th>
    <th width="940" align="left">Question it answers</th>
  </tr>
  <tr>
    <td><strong>Start</strong></td>
    <td>What do you want to know?</td>
  </tr>
  <tr>
    <td><strong>Map</strong></td>
    <td>How is this codebase put together?</td>
  </tr>
  <tr>
    <td><strong>Data</strong></td>
    <td>Who reads and writes each table or event?</td>
  </tr>
  <tr>
    <td><strong>Product</strong></td>
    <td>Does every feature have a design, implementation, and test?</td>
  </tr>
  <tr>
    <td><strong>Health</strong></td>
    <td>Where is this codebase fragile?</td>
  </tr>
  <tr>
    <td><strong>Changes</strong></td>
    <td>What did my work do to the structure?</td>
  </tr>
  <tr>
    <td><strong>Links</strong></td>
    <td>What connects directly to this symbol?</td>
  </tr>
  <tr>
    <td><strong>Flow</strong></td>
    <td>What runs, step by step?</td>
  </tr>
  <tr>
    <td><strong>Impact</strong></td>
    <td>If I change this, what can break?</td>
  </tr>
</table>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/images/explorer-ring-dark.png">
    <img src="docs/assets/images/explorer-ring-light.png" alt="Explorer Ring layout showing every symbol and cross-file dependencies" width="100%">
  </picture>
</p>

See the [Explorer guide](docs/explorer.md) for a tour of every view and the keyboard shortcuts.

---

# Quick Start

**Coming from CodeGraph?** This is the same project under a new name, and your existing setup keeps working. [Migrating from CodeGraph](docs/migrating-from-codegraph.md) says what changed.

### Add It to Your Coding Agent

One click, nothing to install first (needs Node.js 18 or newer):

<a href="https://cursor.com/en/install-mcp?name=the-cartographer&amp;config=eyJjb21tYW5kIjoibnB4IiwiYXJncyI6WyIteSIsIkB5LXdlbmJpbi90aGUtY2FydG9ncmFwaGVyQGxhdGVzdCIsIm1jcCJdfQ=="><img alt="Add The Cartographer to Cursor" src="https://cursor.com/deeplink/mcp-install-dark.svg" height="28"></a>
<a href="https://vscode.dev/redirect?url=vscode%3Amcp%2Finstall%3F%257B%2522name%2522%253A%2522the-cartographer%2522%252C%2522command%2522%253A%2522npx%2522%252C%2522args%2522%253A%255B%2522-y%2522%252C%2522%2540y-wenbin%252Fthe-cartographer%2540latest%2522%252C%2522mcp%2522%255D%257D"><img alt="Install The Cartographer in VS Code" src="https://img.shields.io/badge/VS%20Code-Install%20The%20Cartographer-2a49c9?style=for-the-badge" height="28"></a>

Or paste this into any coding agent's chat:

```text
Install The Cartographer for me. Run: npx -y @y-wenbin/the-cartographer setup --harness auto --scope global
Tell me which files it changed. If it left one unchanged, show me the snippet it printed and ask me before you edit that file.
Then remind me to restart this agent so that it loads The Cartographer.
```

<p align="center"><img src="docs/assets/gifs/install.gif" alt="Asking a coding agent to install The Cartographer: it runs the-cartographer setup, then the-cartographer doctor reports version 0.3.0 and status ok" width="90%"></p>

<table>
  <tr>
    <th width="330" align="left">Agent</th>
    <th width="870" align="left">Plugin install</th>
  </tr>
  <tr>
    <td>Claude Code</td>
    <td><code>/plugin marketplace add y-wenbin/the-cartographer</code>, then <code>/plugin install the-cartographer@y-wenbin-the-cartographer</code></td>
  </tr>
  <tr>
    <td>OpenAI Codex</td>
    <td><code>codex plugin marketplace add y-wenbin/the-cartographer</code>, then install The Cartographer from the plugin list</td>
  </tr>
  <tr>
    <td>Cursor, VS Code / Copilot, Antigravity, OpenCode</td>
    <td><code>npx -y @y-wenbin/the-cartographer setup --harness auto --scope global</code></td>
  </tr>
</table>

A plugin runs the exact version of The Cartographer it was released with, so you get a new version by updating the plugin. The [Harness Guide](docs/harnesses/README.md#getting-new-versions) covers updates for the other installs.

### 1. Install the Command Line Tool

All installers verify SHA-256 checksums against the published release archive before extracting.

**macOS and Linux (x64 & ARM64)**

```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.sh | sh
```

**Windows (PowerShell, x64 & ARM64)**

```powershell
irm https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.ps1 | iex
```

**Zero-preinstall via `npx`**

```sh
npx -y @y-wenbin/the-cartographer doctor
```

**Build from source** (requires Rust 1.80+, Node 20+, and `pnpm`)

```sh
git clone https://github.com/y-wenbin/the-cartographer.git
cd the-cartographer
pnpm --dir packages/explorer-ui install
pnpm --dir packages/explorer-ui build
cargo install --path crates/cartographer-cli
```

Confirm everything is ready:

```sh
the-cartographer doctor
```

### 2. Index a Repository and Open the Explorer

Ask your agent:

```text
Build the knowledge graph for this project with The Cartographer, then open the Explorer.
```

<p align="center"><img src="docs/assets/gifs/quickstart.gif" alt="Asking a coding agent to build the knowledge graph: it runs the-cartographer index, then starts the Explorer, which opens on the Start page and then the Ring map" width="90%"></p>

Or run it yourself:

```sh
cd /path/to/your/repo
the-cartographer index
the-cartographer serve
```

Open <http://127.0.0.1:7420> in your browser. The Cartographer writes `.cartographer/graph.db` and automatically excludes it in `.git/info/exclude` so your `git status` stays clean. The `graph.db.lock` file beside it is normal: it keeps two programs from changing your notes at once.

You can skip `the-cartographer index` if you only use an agent. The first question builds the index, which can take a minute or more in a very large repository.

### 3. Connect Your Coding Agent

Skip this if you used one of the one-click installs above. Otherwise let The Cartographer detect and configure your installed harnesses automatically (preserving all existing settings):

```sh
the-cartographer setup --harness auto --scope global
```

Add `--dry-run` first if you want to preview every file it will touch. Or configure a specific tool directly:

- **Claude Code**: `claude mcp add --scope user the-cartographer -- the-cartographer mcp` (or `the-cartographer setup --harness claude-code --scope global`, which merges cleanly into `~/.claude.json`)
- **Google Antigravity / Codex / Cursor / VS Code / OpenCode / DeepSeek Harness**: see the [Harness Setup Guide](docs/harnesses/README.md)

### 4. Ask Your First Question

Paste this into your coding agent:

```text
Use The Cartographer to explain how this repository is structured.
Then tell me the three highest-risk symbols to modify and why.
```

For a full 10-minute walkthrough with the sample app and your first CI policy rule, follow the [Quickstart Guide](docs/quickstart.md).

---

# Use Cases

### What Are You Trying to Find Out?

<table>
  <tr>
    <th width="510" align="left">Your question</th>
    <th width="210" align="center">Text search</th>
    <th width="240" align="center">Language server</th>
    <th width="240" align="center">The Cartographer</th>
  </tr>
  <tr>
    <td>Where does this name appear?</td>
    <td align="center">✓</td>
    <td align="center">✓</td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>Who calls this function?</td>
    <td align="center">Partly</td>
    <td align="center">✓</td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>Which tests should I run after this change?</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>Which UI button triggers this code?</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>Which tables or events does one click touch?</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>Which code belongs to this ticket?</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>Can CI block an unwanted dependency path?</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>Can I safely rename this symbol across files?</td>
    <td align="center"></td>
    <td align="center">✓</td>
    <td align="center"></td>
  </tr>
</table>

The Cartographer complements your editor — it does not try to replace your language server.

### Follow a Click All the Way to the Database

```sh
the-cartographer trace-ux "Pay Now"
```

<p align="center"><img src="docs/assets/gifs/trace-ux.gif" alt="Flow view stepping from the Pay Now button through the API route to the orders table and order.created event" width="100%"></p>

In one call, The Cartographer traces the button through `handlePay` → `POST /api/orders` → `saveOrderRecord` → `inventory` / `orders` / `order.created`, alongside linked design prototypes and E2E tests.

### Give Your Agent the Right Context (Without Blowing the Token Budget)

Before editing shared code, your agent calls `context_pack` to get callers, contracts, tables, events, pinned notes and linked product context within the token budget it sets.

<p align="center"><img src="docs/assets/gifs/agent.gif" alt="Asking what to know before changing saveOrderRecord: context_pack answers with its caller, tables, event, screen, feature and ticket, and says that no test calls it directly" width="90%"></p>

Then `impact_analysis` (or `the-cartographer impact`) lists what depends on the code, and the tests that reach it. It follows calls, imports, HTTP routes and events. Here is part of the answer for `saveOrderRecord` in the [sample app](fixtures/product-demo):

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

The affected symbols stop at depth 3 unless you ask for more, and the answer says so. Tests are searched to depth 10, which is how it finds the browser test on the other side of the API and shows the way there. Each list holds 50 entries unless you change `limit`, and `totals` always has the full count.

An answer like this is much shorter than the code behind it, but how much depends on what you ask. In this repository, the 8 files that a change to `detect_file_cycles` affects are, read in full, 7.3 times as long as the answer that lists them. Across six symbols chosen before measuring, it was between 6 and 70 times. For the larger ones, the answer lists only the first 50 files, which is part of the reason. To check it yourself, count the characters of an `impact_analysis` answer and of the files it affects.

### Keep the Reasons Next to the Code

Agents can record why code is the way it is, with the `upsert_concept` tool. A note goes into `.cartographer/knowledge.yaml`, so you can review it like any other file. It can say `why`, what was `rejected`, what happens `if_broken`, and the `source` of all this.

Each note is tied to the function it describes and to a commit that has to exist. When that function changes or disappears, the note is marked stale until someone reads the code again and saves it:

```json
"stale": true,
"stale_reason": "the code of `function::api/orders.ts::saveOrderRecord` changed after it was verified at f5c2cb6",
"summary": "[STALE: do not rely on this] saveOrderRecord writes the order before the event goes out."
```

The Cartographer notices that the code changed. It cannot tell whether the note was right in the first place.

### Catch Forbidden Dependencies Before Merge

Add architectural rules in `.cartographer/policy.yaml`:

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
```

Run `the-cartographer check` locally or in GitHub Actions. Any violation exits with code `1` and prints the exact path.

A rule that could not be checked also fails. If you type `webb/**` instead of `web/**`, you see this instead of a green build:

```text
this rule checked 0 files: `from: webb/**` matched 0 nodes. Correct the selector, or set `allow_empty: true` if this layer does not exist yet
```

Unknown keys are errors too, and so is a `--policy` file that does not exist. `forbid_paths` only follows links with a confidence of at least 0.90, so a guess cannot fail your build. You can change that with [`min_confidence`](docs/configuration.md#rules).

<p align="center"><img src="docs/assets/gifs/policy.gif" alt="Asking whether a change follows the architecture rules: the-cartographer check finds that saveDraft in web/ writes directly to the orders table" width="90%"></p>

For a pull request, `the-cartographer pr-walkthrough --base main --format md` writes a summary of what changed in the structure. It compares from the commit where your branch left `main`, and tells you when `main` has moved on since.

Read all eight worked examples, including notes and offline HTML exports, in [Use Cases](docs/use-cases.md).

---

## How It Works

The Cartographer turns your project into a graph: **symbols** (functions, buttons, routes, tables, tickets) and the **links** between them. This section explains how it is stored, how code in different languages is connected, and how tickets and features join in.

The names, links and confidence values in the diagrams are real output from The Cartographer, run on two tiny sample projects.

- [Why SQLite, WAL and FTS5?](#why-sqlite-wal-and-fts5)
- [How does code in many languages become one graph?](#how-does-code-in-many-languages-become-one-graph)
- [How do tickets, features and designs join the graph?](#how-do-tickets-features-and-designs-join-the-graph)

### Why SQLite, WAL and FTS5?

The graph has to live on your machine, answer in milliseconds, and serve your agent, the Explorer and CI at the same time. That shaped three choices:

<table>
  <tr>
    <th width="320" align="left">The need</th>
    <th width="480" align="left">The choice</th>
    <th width="400" align="left">What it costs</th>
  </tr>
  <tr>
    <td>Nothing to install, run or sign in to</td>
    <td><strong>SQLite</strong> is built into <code>the-cartographer</code>, and the graph is one file: <code>.cartographer/graph.db</code></td>
    <td>Following links takes a recursive query, where a graph database has its own query language</td>
  </tr>
  <tr>
    <td>Read the graph while it is being updated</td>
    <td><strong>WAL</strong> (write-ahead log) keeps new changes in a separate file until they are finished</td>
    <td>One writer at a time, and the file must be on a local disk, not a network drive</td>
  </tr>
  <tr>
    <td>Find a symbol without knowing its exact name</td>
    <td><strong>FTS5</strong>, SQLite's own word index, updates in the same transaction as the graph</td>
    <td>A larger database file, and no search by meaning</td>
  </tr>
</table>

**SQLite: a question follows the links.** One table holds the symbols and another holds the links. To find what depends on `orders`, SQLite looks up the links that point at it, then the links that point at those. An index takes it straight to the matching rows.

<p align="center"><img src="docs/assets/gifs/how-graph.gif" alt="A table of links next to a graph. Asking what depends on the orders table first finds save_order and SendReceipt, then create_order and test_save_order, by following matching rows in two hops" width="100%"></p>

Files are also saved as a unit: a file's symbols and its "done" mark are written in one transaction. If indexing is interrupted, no file is left half-saved.

**WAL: nobody waits for the indexer.** Without WAL, a program that is reading can block one that is writing, and the other way round. With WAL, new rows go into a log, and readers keep seeing the last finished version. Your agent can ask a question while a file you just saved is being indexed.

<p align="center"><img src="docs/assets/gifs/how-wal.gif" alt="The indexer adds rows to a log file, SQLite later copies the log into the main file, and the agent, the Explorer and the-cartographer check read both. A timeline shows a question waiting without WAL and being answered straight away with it" width="100%"></p>

**FTS5: look the word up.** FTS5 works like the index at the back of a book: each word lists the symbols that use it. The Cartographer tries an exact name first, then the word index, and then parts of names if there is still room for results.

<p align="center"><img src="docs/assets/gifs/how-search.gif" alt="Searching for orders: the exact name match comes first, then the word index matches, then the partial name matches" width="100%"></p>

In a test project with 23,922 symbols, a word lookup took under 0.4 ms. Reading every row took about 15 ms.

### How does code in many languages become one graph?

Each file goes through the same five steps, whatever its language. No build is needed, and no AI model is involved, so the same code always gives the same graph.

<p align="center"><img src="docs/assets/gifs/how-pipeline.gif" alt="Five steps from files to graph: find the files, pick the language, read the structure with Tree-sitter, connect names across files, and join the layers with rules. The result is saved in .cartographer/graph.db" width="100%"></p>

1. **Find the files.** The Cartographer skips what git ignores, build folders, and files that have not changed.
2. **Pick the language.** The file extension decides. `.h` and `.m` files are shared by several languages, so their first lines are checked too.
3. **Read the structure.** [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) turns each file into a syntax tree. The Cartographer keeps the symbols, and notes every import and call for the next step.
4. **Connect the names.** Each call is matched to the symbol it means.
5. **Join the layers.** Rules find routes, database tables, events and buttons.

**Different languages meet at the things they share.** TypeScript cannot call a Python function directly, but both mention `POST /api/orders`. The Cartographer makes that route a symbol of its own, and links both sides to it. Tables and events work the same way.

<p align="center"><img src="docs/assets/gifs/how-languages.gif" alt="TypeScript, Python and Go files next to a graph. The TypeScript function pay and the Python function create_order meet at the route POST /api/orders, and Python and Go meet at the event order.created and the table orders" width="100%"></p>

<details>
<summary><strong>How does The Cartographer know which function a call means?</strong></summary>

<br>

Many functions share a name, so The Cartographer looks in the nearest place first, and every link records how certain it is:

<p align="center"><img src="docs/assets/gifs/how-resolve.gif" alt="Five checks in order for the call save_order: same file, imported file, matching object, only one in the folder, only one in the project. The second check matches, giving a link with confidence 0.90" width="100%"></p>

<table>
  <tr>
    <th width="660" align="left">What the source shows</th>
    <th width="200" align="right">Confidence</th>
    <th width="340" align="left">Marked as</th>
  </tr>
  <tr>
    <td>It is declared around the call, or belongs to a type in the same file</td>
    <td align="right">0.95</td>
    <td>Certain</td>
  </tr>
  <tr>
    <td>A clear import brings it in, or it belongs to a type from another file</td>
    <td align="right">0.90</td>
    <td>Certain</td>
  </tr>
  <tr>
    <td>The name fits, but the object's type or the import is unclear</td>
    <td align="right">0.60 to 0.72</td>
    <td>Inferred</td>
  </tr>
  <tr>
    <td>Several fit equally well</td>
    <td align="right">0.40</td>
    <td>Ambiguous</td>
  </tr>
</table>

If none of these fits, there is no link. A wrong link is worse than a missing one, because you would not notice it. The Cartographer keeps the call and the reason instead: `unexported_target`, `cross_language`, `external_module`, `builtin_method`, `common_name`, `other_symbol` or `ambiguous`. An impact answer mentions such calls when they could be missing callers, and `the-cartographer capabilities` counts them for the whole project.

For compiler-level precision, you can import a [SCIP index](docs/configuration.md#scip-indexes).

</details>

<details>
<summary><strong>What happens when I save a file?</strong></summary>

<br>

Only the files you changed are read again. The imports and calls of every other file are already in the database, so links between files are rebuilt from there and come out the same as in a fresh index.

<table>
  <tr>
    <th width="600" align="left">On an Apple Silicon Mac</th>
    <th width="300" align="right">Files read</th>
    <th width="300" align="right">Indexing time</th>
  </tr>
  <tr>
    <td>This repository, first time</td>
    <td align="right">257</td>
    <td align="right">about 0.34 s</td>
  </tr>
  <tr>
    <td>This repository, after changing one file</td>
    <td align="right">1</td>
    <td align="right">about 0.20 s</td>
  </tr>
  <tr>
    <td>A larger project, first time</td>
    <td align="right">2,156</td>
    <td align="right">about 3.3 s</td>
  </tr>
</table>

These times cover steps 1 to 4. Step 5 adds a little more: the whole command took about 0.17 s after changing one file.

Your agent does not have to ask for this. Every MCP answer first re-reads the files that changed, and names any it could not refresh, or could only read in part, because of syntax errors or too deep nesting. After an upgrade that changes the database format, the first index reads everything once.

</details>

### How do tickets, features and designs join the graph?

Tickets, features and designs are symbols too. The Cartographer finds them in four places, and links each one to the code it belongs to.

<p align="center"><img src="docs/assets/gifs/how-links.gif" alt="Comments, product.yaml, a ticket tracker and commit messages lead to a Figma design, a Checkout feature and the ticket SHOP-12, which link to the screen, button, route and function that belong to them" width="100%"></p>

<table>
  <tr>
    <th width="260" align="left">Where</th>
    <th width="540" align="left">What you do</th>
    <th width="400" align="left">What it links</th>
  </tr>
  <tr>
    <td>Commit messages</td>
    <td>Write the ticket ID, as in <code>SHOP-12 Save each order once</code></td>
    <td>The ticket to the files and functions you changed</td>
  </tr>
  <tr>
    <td>Comments in the code</td>
    <td>Write <code>// @ticket SHOP-12</code>, or paste a Figma or Framer address</td>
    <td>The ticket or design to that code</td>
  </tr>
  <tr>
    <td><a href="docs/configuration.md#features"><code>.cartographer/product.yaml</code></a></td>
    <td>Name a feature, and list its routes, folders or buttons</td>
    <td>The feature to its code, designs, specs and tickets</td>
  </tr>
  <tr>
    <td><a href="docs/configuration.md#tickets">Your ticket tracker</a></td>
    <td>Run <code>the-cartographer sync-tickets</code> with a JSON, YAML or CSV export, GitHub Issues, or your own script</td>
    <td>Each ticket's title and status, and its features</td>
  </tr>
</table>

The first two need no setup. You can start there, and add features later.

Comments are picked up by themselves when you save a file. Commit messages are read when you run `the-cartographer index`.

`product.yaml` describes a feature by its routes, folders and buttons, not by a fixed list of functions. New code in those places joins the feature by itself.

<details>
<summary><strong>How does a commit lead to one exact function?</strong></summary>

<br>

Git records which lines each commit changed, and the graph knows which lines each function covers. Where they overlap, The Cartographer adds a link.

<p align="center"><img src="docs/assets/gifs/how-commit.gif" alt="Commit SHOP-12 changes line 2 of api/store.py. Lines 1 to 3 belong to save_order, so that function is linked to the ticket. The function total on lines 6 and 7 is not" width="100%"></p>

The changed lines are compared with your code as it is now, so a link from an old commit can be off if the code has moved since. By default, the last 200 commits are read. To change that number, [set `tickets.diff_hunk_commits`](docs/configuration.md#link-tickets-to-code).

</details>

Once everything is linked, you can ask in either direction: `the-cartographer ticket SHOP-12` lists the code behind a ticket, and `the-cartographer impact save_order` shows what a change could affect.

## Supported Languages (16)

TypeScript (`.ts`/`.tsx`), JavaScript (`.js`/`.jsx`), Java, Python, Go, Rust, R, C++, C, C#, Swift, MATLAB, Ruby, Kotlin, PHP, and Rattle (`.rt`).

## Honest Limitations

- The Cartographer reads code statically; it does not execute your program, so dynamically constructed calls can be missed.
- A link is certain only through a declaration in scope, an import followed to its declaration, or a type that the code states or constructs. Everything else is a marked guess with a confidence below 0.90, or has no link.
- These stay guesses, ambiguous or unresolved: values that plain functions return, loop and closure variables, list items and destructured fields, union types and untyped parameters, types used without an import from another file of the same package, which implementation an interface call runs, functions in object literals or under a new name (`import { save as store }`), and wrapped handlers such as `asyncHandler(save)`. If you need compiler-exact resolution, import a [SCIP index](docs/configuration.md#scip-indexes).
- Calls it cannot place are counted, not linked, so an empty list of callers is not proof that nothing calls a function.
- Impact follows calls, not type annotations. A function that only names a class in its signature is not listed.
- Recommended tests only cover paths visible in the graph — keep running your full test suite in CI.

## Documentation

<table>
  <tr>
    <th width="260" align="left">Guide</th>
    <th width="940" align="left">What it covers</th>
  </tr>
  <tr>
    <td><a href="docs/quickstart.md">Quickstart</a></td>
    <td>Go from zero to your first graph, connected agent, and CI rule in ~10 minutes</td>
  </tr>
  <tr>
    <td><a href="docs/use-cases.md">Use Cases</a></td>
    <td>Eight real-world workflows with actual outputs</td>
  </tr>
  <tr>
    <td><a href="docs/explorer.md">Explorer</a></td>
    <td>Every view, screenshots, and keyboard shortcuts</td>
  </tr>
  <tr>
    <td><a href="docs/cli-reference.md">CLI Reference</a></td>
    <td>Every command, flag, and environment variable</td>
  </tr>
  <tr>
    <td><a href="docs/mcp-reference.md">MCP Reference</a></td>
    <td>All 19 tools, 4 prompts, 4 resources, and HTTP daemon setup</td>
  </tr>
  <tr>
    <td><a href="docs/configuration.md">Configuration</a></td>
    <td>Features (<code>product.yaml</code>), policies (<code>policy.yaml</code>), tickets, designs, and SCIP</td>
  </tr>
  <tr>
    <td><a href="docs/harnesses/README.md">Harness Guide</a></td>
    <td>Per-harness setup for Claude Code, Antigravity, Codex, Cursor, OpenCode, and DeepSeek</td>
  </tr>
  <tr>
    <td><a href="docs/troubleshooting.md">Troubleshooting</a></td>
    <td>Common issues and quick fixes</td>
  </tr>
  <tr>
    <td><a href="docs/migrating-from-codegraph.md">Migrating from CodeGraph</a></td>
    <td>What the new name changes, and what keeps working</td>
  </tr>
  <tr>
    <td><a href="SECURITY.md">Security</a></td>
    <td>Local-first trust model, <code>--read-only</code>, and checksum verification</td>
  </tr>
</table>

---

## Contributing

Bug reports, ideas, and pull requests are always welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) first, and run the full test suite before opening a PR:

```sh
./scripts/run_all_tests.sh
python3 scripts/sync_harness_manifests.py --check
```

# License

The Cartographer is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

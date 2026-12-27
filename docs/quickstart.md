# Quickstart

**English** · [简体中文](quickstart_ZH.md) · [日本語](quickstart_JA.md)

CodeGraph is the free, agnostic and local knowledge graph for you and your agents. This guide takes about ten minutes. At the end, you will have an indexed repository, a connected coding agent and one CI rule.

## Before you start

You need:

- macOS, Linux or Windows, on x64 or ARM64
- git
- a terminal

To build from source, you also need Rust 1.80 or later, Node 20 or later, and pnpm.

## 1. Install CodeGraph

**By asking your coding agent**

```text
Install CodeGraph from https://github.com/y-wenbin/CodeGraph
```

![Asking Claude Code to install CodeGraph](assets/gifs/install.gif)

To install it yourself, use one of the commands below.

**macOS and Linux**

```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.sh | sh
```

The script puts `codegraph` in `~/.local/bin`. If that folder is not on your `PATH`, the script prints the line to add.

**Windows (PowerShell)**

```powershell
irm https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.ps1 | iex
```

**From source**

```sh
git clone https://github.com/y-wenbin/CodeGraph.git
cd CodeGraph
pnpm --dir packages/explorer-ui install
pnpm --dir packages/explorer-ui build
cargo install --path crates/codegraph-cli
```

Build the Explorer before you run `cargo install`. The binary contains it.

Check that all is well:

```sh
codegraph doctor
```

Look for `"status": "ok"` and `"embedded_ui_available": true`.

## 2. Get the sample app

The sample is a small checkout page with an API, a design, a ticket and a test. You can also use your own repository and go to step 3.

Run these commands from the CodeGraph folder:

```sh
cp -R fixtures/product-demo ~/codegraph-demo
cd ~/codegraph-demo
git init
git add -A
git commit -m "Start the demo"
```

## 3. Index it

```sh
codegraph index
```

If your coding agent is already connected, you can ask for it in your own words:

![Asking Claude Code to build the knowledge graph, until the Explorer opens](assets/gifs/quickstart.gif)

CodeGraph writes one database, `.codegraph/graph.db`. It also tells git to ignore that file, so you will not commit it by accident.

Run `codegraph index` again after you change files. It reads only the files that changed.

## 4. Look around

```sh
codegraph serve
```

Open <http://127.0.0.1:7420>. Then try this:

1. Press <kbd>⌘K</kbd> (or <kbd>Ctrl K</kbd>) and type `pay`.
2. Select **Pay Now**.
3. Press <kbd>7</kbd> to open **Flow**.
4. Press the play button.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-flow-dark.png">
  <img src="assets/images/explorer-flow-light.png" alt="The Flow view follows Pay Now to the database">
</picture>

You see each step from the button to the `orders` table. To stop the server, press <kbd>Ctrl C</kbd> in the terminal.

## 5. Ask questions in the terminal

```sh
codegraph locate "Pay Now"
codegraph trace-ux "Pay Now"
codegraph impact saveOrderRecord
codegraph context saveOrderRecord
```

| Command | It tells you |
| --- | --- |
| `locate` | Where something is |
| `trace-ux` | What happens after a click |
| `impact` | What a change can affect |
| `context` | What to read before you edit |

Each command prints JSON. Add `--compact` to get it on one line.

## 6. Connect your coding agent

Choose your tool:

| Tool | Command |
| --- | --- |
| Claude Code | `claude mcp add --scope user codegraph -- codegraph mcp` |
| Codex | `codex mcp add codegraph -- codegraph mcp` |
| Cursor | `codegraph setup --harness cursor --scope project` |
| VS Code / Copilot | `codegraph setup --harness vscode --scope global` |
| OpenCode | `codegraph setup --harness opencode --scope global` |
| Antigravity | `codegraph setup --harness antigravity --scope global` |
| DeepSeek Harness | `codegraph setup --harness deepseek-harness --scope project` |
| Other MCP tools | `codegraph setup --harness generic-mcp --scope project` |

`setup` keeps your existing settings. Add `--dry-run` to see which files it will change.

Start the agent again. Then paste this prompt:

```text
Use CodeGraph. I want to change saveOrderRecord.
Get its context and its impact first.
Then tell me what can break and which screens I should check.
```

## 7. Add your first rule

Create `.codegraph/policy.yaml`:

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
```

Run the check:

```sh
codegraph check
```

You get `"passed": true` and exit code 0. If someone writes SQL in the `web` folder, the check fails and shows the path. To run it on each pull request, read [Block a dependency that you do not allow](use-cases.md#5-block-a-dependency-that-you-do-not-allow).

## Where to go next

- [Use cases](use-cases.md): eight worked examples
- [Explorer](explorer.md): the eight views and the shortcuts
- [Configuration](configuration.md): your own features, tickets and designs
- [Troubleshooting](troubleshooting.md): when something is not right

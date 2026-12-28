# Quickstart

**English** · [简体中文](quickstart_ZH.md) · [日本語](quickstart_JA.md)

The Cartographer is the free, agnostic and local knowledge graph for you and your agents. This guide takes about ten minutes. At the end, you will have an indexed repository, a connected coding agent and one CI rule.

## Before you start

You need:

- macOS, Linux or Windows, on x64 or ARM64
- git
- a terminal

To build from source, you also need Rust 1.80 or later, Node 20 or later, and pnpm.

## Coming from CodeGraph?

The Cartographer is the new name of CodeGraph. Follow step 1 to install it. Your `.codegraph` folder, your database and your `CODEGRAPH_…` variables keep working. When you want the new folder name too, close your coding tools, stop `serve`, and run this in your project:

```sh
the-cartographer migrate
```

[Migrating from CodeGraph](migrating-from-codegraph.md) lists the new names, and the few things that you have to change yourself.

## 1. Install The Cartographer

**By asking your coding agent**

```text
Install The Cartographer from https://github.com/y-wenbin/the-cartographer
```

![Asking a coding agent to install The Cartographer: it runs the-cartographer setup, then the-cartographer doctor reports version 0.3.0 and status ok](assets/gifs/install.gif)

To install it yourself, use one of the commands below.

**macOS and Linux**

```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.sh | sh
```

The script puts `the-cartographer` in `~/.local/bin`. If that folder is not on your `PATH`, the script prints the line to add.

**Windows (PowerShell)**

```powershell
irm https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.ps1 | iex
```

**From source**

```sh
git clone https://github.com/y-wenbin/the-cartographer.git
cd the-cartographer
pnpm --dir packages/explorer-ui install
pnpm --dir packages/explorer-ui build
cargo install --path crates/cartographer-cli
```

Build the Explorer before you run `cargo install`. The binary contains it.

Check that all is well:

```sh
the-cartographer doctor
```

Look for `"status": "ok"` and `"embedded_ui_available": true`.

## 2. Get the sample app

The sample is a small checkout page with an API, a design, a ticket and a test. You can also use your own repository and go to step 3.

Run these commands in the folder that you cloned:

```sh
cp -R fixtures/product-demo ~/cartographer-demo
cd ~/cartographer-demo
git init
git add -A
git commit -m "Start the demo"
```

## 3. Index it

```sh
the-cartographer index
```

If your coding agent is already connected, you can ask for it in your own words:

![Asking a coding agent to build the knowledge graph: it runs the-cartographer index, then starts the Explorer, which opens on the Start page and then the Ring map](assets/gifs/quickstart.gif)

The Cartographer writes one database, `.cartographer/graph.db`. It also tells git to ignore that file, so you will not commit it by accident.

You do not have to index again after each edit. Every question first reads the files that changed.

## 4. Look around

```sh
the-cartographer serve
```

Open <http://127.0.0.1:7420>. The page asks what you want to know. Try this:

1. Under **What does this feature do?**, select **Choose where it starts**.
2. Type `pay` and select **Pay Now**. **Flow** opens.
3. Press the play button.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-flow-dark.png">
  <img src="assets/images/explorer-flow-light.png" alt="The Flow view follows Pay Now to the database">
</picture>

You see each step from the button to the `orders` table. To stop the server, press <kbd>Ctrl C</kbd> in the terminal.

## 5. Ask questions in the terminal

```sh
the-cartographer locate "Pay Now"
the-cartographer trace-ux "Pay Now"
the-cartographer impact saveOrderRecord
the-cartographer context saveOrderRecord
```

<table>
<tr>
<th width="400" align="left">Command</th>
<th width="800" align="left">It tells you</th>
</tr>
<tr>
<td><code>locate</code></td>
<td>Where something is</td>
</tr>
<tr>
<td><code>trace-ux</code></td>
<td>What happens after a click</td>
</tr>
<tr>
<td><code>impact</code></td>
<td>What a change can affect</td>
</tr>
<tr>
<td><code>context</code></td>
<td>What to read before you edit</td>
</tr>
</table>

Each command prints JSON. Add `--compact` to get it on one line.

Look at `status` in the `impact` result. It is `partial` here, because more code lies beyond the default depth of 3. Try it again with `--depth 6` to see all of it.

## 6. Connect your coding agent

Choose your tool:

<table>
<tr>
<th width="400" align="left">Tool</th>
<th width="800" align="left">Command</th>
</tr>
<tr>
<td>Claude Code</td>
<td><code>claude mcp add --scope user the-cartographer -- the-cartographer mcp</code></td>
</tr>
<tr>
<td>Codex</td>
<td><code>codex mcp add the-cartographer -- the-cartographer mcp</code></td>
</tr>
<tr>
<td>Cursor</td>
<td><code>the-cartographer setup --harness cursor --scope project</code></td>
</tr>
<tr>
<td>VS Code / Copilot</td>
<td><code>the-cartographer setup --harness vscode --scope global</code></td>
</tr>
<tr>
<td>OpenCode</td>
<td><code>the-cartographer setup --harness opencode --scope global</code></td>
</tr>
<tr>
<td>Antigravity</td>
<td><code>the-cartographer setup --harness antigravity --scope global</code></td>
</tr>
<tr>
<td>DeepSeek Harness</td>
<td><code>the-cartographer setup --harness deepseek-harness --scope project</code></td>
</tr>
<tr>
<td>Other MCP tools</td>
<td><code>the-cartographer setup --harness generic-mcp --scope project</code></td>
</tr>
</table>

`setup` keeps your existing settings. Add `--dry-run` to see which files it will change.

Start the agent again. Then paste this prompt:

```text
Use The Cartographer. I want to change saveOrderRecord.
Get its context and its impact first.
Then tell me what can break and which screens I should check.
```

## 7. Add your first rule

Create `.cartographer/policy.yaml`:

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
the-cartographer check
```

You get `"passed": true` and exit code 0. If someone writes SQL in the `web` folder, the check fails and shows the path. To run it on each pull request, read [Block a dependency that you do not allow](use-cases.md#5-block-a-dependency-that-you-do-not-allow).

## Where to go next

- [Use cases](use-cases.md): eight worked examples
- [Explorer](explorer.md): the views and the shortcuts
- [Configuration](configuration.md): your own features, tickets and designs
- [Troubleshooting](troubleshooting.md): when something is not right

# Installing The Cartographer Across AI Coding Harnesses

The Cartographer is the free, agnostic and local knowledge graph for you and your agents.

One command finds your harnesses and configures them. It needs Node.js 18 or newer, and nothing else installed:

```sh
npx -y @y-wenbin/the-cartographer setup --harness auto --scope global
```

If `the-cartographer` is already installed (via `install.sh`, `install.ps1` or `cargo install`):

```sh
the-cartographer setup --harness auto --scope global
the-cartographer doctor
```

`setup` writes `the-cartographer` when it is on your `PATH`, and otherwise the full path of the binary that `npx` downloaded. Add `--npx` to write `npx -y @y-wenbin/the-cartographer@latest` instead. You cannot combine it with `--binary`. [Getting new versions](#getting-new-versions) explains the difference.

The first question in a new repository waits while The Cartographer builds the index. That can take a minute or more in a very large repository, so you may want to run `the-cartographer index` there first. Later questions only re-read the files that changed.

On Windows, some harnesses cannot start `npx` directly. If the server does not start from a plugin, run `setup`, which writes a command that works there.

Or configure a specific harness below.

## Getting new versions

How you installed The Cartographer decides when it updates:

<table>
<tr>
<th width="400" align="left">What starts The Cartographer</th>
<th width="800" align="left">When you get a new version</th>
</tr>
<tr>
<td>A marketplace plugin</td>
<td>When you update the plugin. Each plugin release names one exact version of The Cartographer, so the two always match.</td>
</tr>
<tr>
<td><code>npx -y @y-wenbin/the-cartographer@latest</code> (from <code>setup --npx</code>)</td>
<td>The next time your harness starts the server.</td>
</tr>
<tr>
<td><code>the-cartographer</code> itself (from plain <code>setup</code>, the install scripts or <code>cargo install</code>)</td>
<td>When you install it again. If you used <code>npx</code>, run <code>npx -y @y-wenbin/the-cartographer@latest setup</code> with the same options as before.</td>
</tr>
</table>

If you write the `npx` command yourself, keep the `@latest`. Without it, npm versions before 9.6.5 keep running the first copy they downloaded, and a copy of the package installed in your project or globally is used instead of the newest one.

`npx` asks the npm registry for the version when it starts, so `@latest` works best with a network connection. The downloaded program itself is kept in `~/.cartographer/bin` and reused.

If you installed it as CodeGraph, [Migrating from CodeGraph](../migrating-from-codegraph.md) shows how to switch.

---

## 1. Claude Code

- **Native Plugin Marketplace (recommended)**:
  ```text
  /plugin marketplace add y-wenbin/the-cartographer
  /plugin install the-cartographer@y-wenbin-the-cartographer
  ```
  Installs the MCP server and skills from `plugins/claude/`. Claude Code does not update plugins from third-party marketplaces on its own unless you turn on auto-update for the marketplace in `/plugin`.
- **Or via CLI setup**:
  ```sh
  the-cartographer setup --harness claude-code --scope project
  ```
  Writes `.mcp.json` and installs `.claude/skills/cartographer-*/SKILL.md`.

---

## 2. Google Antigravity

```sh
the-cartographer setup --harness antigravity --scope global
```

Installs the self-contained plugin bundle (`plugin.json`, `mcp_config.json`, `assets/logo.svg`, `rules/AGENTS.md`, and `skills/*/SKILL.md`) into `~/.gemini/config/plugins/the-cartographer/` (or `.agents/plugins/the-cartographer/` with `--scope project`) without modifying `~/.gemini/config/config.json`. Running it again also removes the `hooks.json` that versions up to 0.2.0 installed, which is no longer needed.

---

## 3. OpenAI Codex

- **Plugin** (MCP server and skills, from `plugins/codex/`):
  ```sh
  codex plugin marketplace add y-wenbin/the-cartographer
  ```
  Then install The Cartographer from the plugin list.
- **Built-in Codex CLI**:
  ```sh
  codex mcp add the-cartographer -- the-cartographer mcp
  ```
- **Or via `the-cartographer setup`** (safely merges `[mcp_servers.the-cartographer]` into `~/.codex/config.toml`):
  ```sh
  the-cartographer setup --harness codex --scope global
  ```

---

## 4. OpenCode

- **Built-in OpenCode CLI**:
  ```sh
  opencode mcp add the-cartographer -- the-cartographer mcp
  ```
- **Or via `the-cartographer setup`** (merges `mcp.servers.the-cartographer` into `~/.config/opencode/opencode.json` and installs skills):
  ```sh
  the-cartographer setup --harness opencode --scope global
  ```

---

## 5. Cursor

```sh
the-cartographer setup --harness cursor --scope project
```

Merges `.cursor/mcp.json`, installs the always-apply Cursor rule (`.cursor/rules/cartographer.mdc`), and installs canonical skills under `.cursor/skills/cartographer-*/SKILL.md` (mirrored in `plugins/cursor/`).

---

## 6. VS Code / GitHub Copilot

```sh
the-cartographer setup --harness vscode --scope global
```

Merges `~/.copilot/mcp-config.json` and installs the skills under `~/.copilot/skills/`. With `--scope project` it uses `.mcp.json` and `.github/skills/`.

---

## 7. DeepSeek Harness

```sh
the-cartographer setup --harness deepseek-harness --scope project
```

Merges `.deepseek/mcp.json`, installs `.deepseek/rules/AGENTS.md`, and installs canonical skills under `.deepseek/skills/cartographer-*/SKILL.md` (mirrored in `plugins/deepseek-harness/`).

---

## 8. Mistral Vibe

```sh
vibe mcp add the-cartographer --transport stdio --command the-cartographer --arg mcp
```

This needs `the-cartographer` on your `PATH`. There is no Vibe plugin, because Vibe starts a plugin's server in the plugin's own folder, where The Cartographer cannot see which project you have open.

---

## 9. OpenHands, SWE-agent, Cline, Goose & Custom Open-Source Harnesses

- **Stdio MCP**:
  ```sh
  the-cartographer setup --harness generic-mcp --scope project
  ```
- **Streamable HTTP MCP** (for Python / Docker / multi-agent swarms):
  ```sh
  the-cartographer daemon --host 127.0.0.1 --port 7421
  # Connects at POST http://127.0.0.1:7421/mcp (health: GET /mcp/health)
  ```
- **Shell-Only Harnesses (no MCP support)**:
  ```sh
  the-cartographer setup --harness shell-agent --scope project
  # Agents run compact JSON CLI commands:
  the-cartographer --compact locate CheckoutService
  the-cartographer --compact context CheckoutService --budget 1500
  ```

---

## Working With Multiple Repositories on the Same Device

Each repository has its own database and its own `repo_id`, which comes from its full path. The list of indexed projects is in `~/.cartographer/registry.json`.

- Two repositories with the same folder name (`/work/api` and `/personal/api`) stay separate.
- One global `the-cartographer mcp` server is enough. It asks your harness which folders are open (MCP `roots/list`). Every tool except `list_repos` also accepts `repo`: a path, a `file://` address, a `repo_id` or a unique project name.
- `the-cartographer repos list` shows the indexed projects, and `the-cartographer repos prune` removes those that no longer exist.
- `--central-store` keeps the databases in `~/.cartographer/repos/<repo_id>/graph.db` instead of in your repositories.

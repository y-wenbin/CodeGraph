# Installing CodeGraph Across AI Coding Harnesses

CodeGraph is the free, agnostic and local knowledge graph for you and your agents.

One command finds your harnesses and configures them. It needs Node.js 18 or newer, and nothing else installed:

```sh
npx -y @y-wenbin/codegraph setup --harness auto --scope global
```

If you already have the `codegraph` binary (via `install.sh`, `install.ps1` or `cargo install`):

```sh
codegraph setup --harness auto --scope global
codegraph doctor
```

`setup` writes `codegraph` when it is on your `PATH`, and otherwise the full path of the binary that `npx` downloaded. Add `--npx` to write `npx -y @y-wenbin/codegraph` instead; you then get new versions without running `setup` again, but `npx` needs a network connection each time it starts.

On Windows, some harnesses cannot start `npx` directly. If the server does not start from a plugin, run `setup`, which writes a command that works there.

Or configure a specific harness below:

---

## 1. Claude Code

- **Native Plugin Marketplace (recommended)**:
  ```text
  /plugin marketplace add y-wenbin/CodeGraph
  /plugin install codegraph@y-wenbin-codegraph
  ```
- **Or via CLI setup**:
  ```sh
  codegraph setup --harness claude-code --scope project
  ```
  Writes `.mcp.json` and installs `.claude/skills/codegraph-*/SKILL.md`.

---

## 2. Google Antigravity

```sh
codegraph setup --harness antigravity --scope global
```

Installs the self-contained plugin bundle (`plugin.json`, `mcp_config.json`, `hooks.json`, `assets/logo.svg`, `rules/AGENTS.md`, and `skills/*/SKILL.md`) into `~/.gemini/config/plugins/codegraph/` (or `.agents/plugins/codegraph/` with `--scope project`) without modifying `~/.gemini/config/config.json`.

---

## 3. OpenAI Codex

- **Plugin** (MCP server and skills, from `plugins/codex/`):
  ```sh
  codex plugin marketplace add y-wenbin/CodeGraph
  ```
  Then install CodeGraph from the plugin list.
- **Built-in Codex CLI**:
  ```sh
  codex mcp add codegraph -- codegraph mcp
  ```
- **Or via CodeGraph setup** (safely merges `[mcp_servers.codegraph]` into `~/.codex/config.toml`):
  ```sh
  codegraph setup --harness codex --scope global
  ```

---

## 4. OpenCode

- **Built-in OpenCode CLI**:
  ```sh
  opencode mcp add codegraph -- codegraph mcp
  ```
- **Or via CodeGraph setup** (merges `mcp.servers.codegraph` into `~/.config/opencode/opencode.json` and installs skills):
  ```sh
  codegraph setup --harness opencode --scope global
  ```

---

## 5. Cursor

```sh
codegraph setup --harness cursor --scope project
```

Merges `.cursor/mcp.json`, installs the always-apply Cursor rule (`.cursor/rules/codegraph.mdc`), and installs canonical skills under `.cursor/skills/codegraph-*/SKILL.md` (mirrored in `plugins/cursor/`).

---

## 6. VS Code / GitHub Copilot

```sh
codegraph setup --harness vscode --scope global
```

Merges `~/.copilot/mcp-config.json` and installs the skills under `~/.copilot/skills/`. With `--scope project` it uses `.mcp.json` and `.github/skills/`.

---

## 7. DeepSeek Harness

```sh
codegraph setup --harness deepseek-harness --scope project
```

Merges `.deepseek/mcp.json`, installs `.deepseek/rules/AGENTS.md`, and installs canonical skills under `.deepseek/skills/codegraph-*/SKILL.md` (mirrored in `plugins/deepseek-harness/`).

---

## 8. OpenHands, SWE-agent, Cline, Goose & Custom Open-Source Harnesses

- **Stdio MCP**:
  ```sh
  codegraph setup --harness generic-mcp --scope project
  ```
- **Streamable HTTP MCP** (for Python / Docker / multi-agent swarms):
  ```sh
  codegraph daemon --host 127.0.0.1 --port 7421
  # Connects at POST http://127.0.0.1:7421/mcp (health: GET /mcp/health)
  ```
- **Shell-Only Harnesses (no MCP support)**:
  ```sh
  codegraph setup --harness shell-agent --scope project
  # Agents run compact JSON CLI commands:
  codegraph --compact locate CheckoutService
  codegraph --compact context CheckoutService --budget 1500
  ```

---

## Working With Multiple Repositories on the Same Device

CodeGraph assigns every repository a deterministic `repo_id` (`blake3` of its canonical absolute path) and tracks indexed projects in `~/.codegraph/registry.json`:

- Two repos with the same folder name (`/work/api` and `/personal/api`) get distinct `repo_id`s and separate SQLite WAL databases — zero cross-contamination.
- One global `codegraph mcp` server tracks active workspaces via MCP `roots/list`, and every tool accepts an optional `"repo"` parameter (path, `file://` URI, `repo_id`, or unique project name).
- Use `codegraph repos list` / `codegraph repos prune` to inspect or clean up indexed projects on your device, or pass `--central-store` to store SQLite DBs in `~/.codegraph/repos/<repo_id>/graph.db` with zero files created inside your repositories.

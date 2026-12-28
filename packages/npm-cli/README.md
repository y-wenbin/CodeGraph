# @y-wenbin/the-cartographer

**The free, agnostic and local knowledge graph for you and your agents.**

This package runs [The Cartographer](https://github.com/y-wenbin/the-cartographer) without installing it first.

Set up every coding agent found on this machine (Claude Code, Codex, Cursor, VS Code / Copilot, Antigravity, OpenCode):

```sh
npx -y @y-wenbin/the-cartographer setup --harness auto --scope global
```

Or start the MCP server yourself:

```json
{
  "mcpServers": {
    "the-cartographer": { "command": "npx", "args": ["-y", "@y-wenbin/the-cartographer@latest", "mcp"] }
  }
}
```

The first run downloads the release binary for your platform from GitHub, checks its SHA-256, and keeps it in `~/.cartographer/bin`. Needs Node.js 18 or newer on macOS, Linux (glibc), or Windows.

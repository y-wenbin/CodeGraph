# The Cartographer for Claude Code

**The free, agnostic and local knowledge graph for you and your agents.**

Gives Claude Code a local graph of your codebase, so it can find code, see what a change would break, and trace a button to the tables it writes, without reading file after file.

- **MCP server** (`.mcp.json`): search, impact analysis, tracing and architecture tools
- **Skills** (`skills/`): orient in a codebase, edit safely, trace product features

## What runs on your machine

Claude Code starts the server with `npx`, at the same version as this plugin, so you need Node.js 18 or newer. The npm package is a small launcher. On its first start it downloads The Cartographer for your platform from this project's GitHub releases, checks its SHA-256, and keeps it in `~/.cartographer/bin`.

The server then runs locally with your user's permissions. It reads the repository you have open and stores its index in `.cartographer/` inside it. Your code is not uploaded. The first question in a new repository waits for the index to be built, which can take a minute or more in a very large one.

To keep the index out of your repositories, set `CARTOGRAPHER_STORAGE=central` in your environment.

Documentation: <https://github.com/y-wenbin/the-cartographer>

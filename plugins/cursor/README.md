# The Cartographer for Cursor

**The free, agnostic and local knowledge graph for you and your agents.**

Gives Cursor a local graph of your codebase, so it can find code, see what a change would break, and trace a button to the tables it writes, without reading file after file.

- **MCP server** (`mcp.json`): 19 tools, started with `npx`, at the same version as this plugin
- **Rule** (`rules/cartographer.mdc`): when to use the graph instead of raw file reads
- **Skills** (`skills/`): orient in a codebase, edit safely, trace product features

## Requirements

Node.js 18 or newer. The first start downloads The Cartographer for your platform (checked against its SHA-256) to `~/.cartographer/bin`.

## Configuration

None needed. The index is stored in `.cartographer/` inside each repository and stays on your machine. To keep repositories untouched, set `CARTOGRAPHER_STORAGE=central` in the server's `env`.

Documentation: <https://github.com/y-wenbin/the-cartographer>

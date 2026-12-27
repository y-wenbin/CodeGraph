# CodeGraph for Cursor

**The free, agnostic and local knowledge graph for you and your agents.**

Gives Cursor a local graph of your codebase, so it can find code, see what a change would break, and trace a button to the tables it writes, without reading file after file.

- **MCP server** (`mcp.json`): 19 tools, started with `npx -y @y-wenbin/codegraph mcp`
- **Rule** (`rules/codegraph.mdc`): when to use the graph instead of raw file reads
- **Skills** (`skills/`): orient in a codebase, edit safely, trace product features

## Requirements

Node.js 18 or newer. The first start downloads the CodeGraph binary for your platform (checked against its SHA-256) to `~/.codegraph/bin`.

## Configuration

None needed. The index is stored in `.codegraph/` inside each repository and stays on your machine. To keep repositories untouched, set `CODEGRAPH_STORAGE=central` in the server's `env`.

Documentation: <https://github.com/y-wenbin/CodeGraph>

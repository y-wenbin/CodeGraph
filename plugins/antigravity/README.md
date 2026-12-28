# The Cartographer for Google Antigravity

**The free, agnostic and local knowledge graph for you and your agents.**

Gives Antigravity a local graph of your codebase, so it can find code, see what a change would break, and trace a button to the tables it writes, without reading file after file.

- **MCP server** (`mcp_config.json`): search, impact analysis, tracing and architecture tools
- **Rule** (`rules/AGENTS.md`): when to use the graph instead of raw file reads
- **Skills** (`skills/`): orient in a codebase, edit safely, trace product features

## Install

You need Node.js 18 or newer. This finds Antigravity and installs the plugin in `~/.gemini/config/plugins/the-cartographer/`:

```sh
npx -y @y-wenbin/the-cartographer@latest setup --harness antigravity --scope global
```

Or install this folder from a clone of the repository:

```sh
agy plugin install ./plugins/antigravity
```

## What runs on your machine

The plugin starts a local command, `npx -y @y-wenbin/the-cartographer`, at the same version as the plugin. That npm package is a small launcher. On its first start it downloads The Cartographer for your platform from this project's GitHub releases, checks its SHA-256, and keeps it in `~/.cartographer/bin`. If you used `setup`, the plugin starts the program that `setup` found or downloaded instead.

The server runs with your user's permissions. It reads the repository you have open and stores its index in `.cartographer/` inside it. Your code is not uploaded. The first question in a new repository waits for the index to be built, which can take a minute or more in a very large one.

Documentation: <https://github.com/y-wenbin/the-cartographer>

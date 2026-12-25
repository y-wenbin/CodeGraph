# Troubleshooting

Start with this command. It checks the database, the Explorer, git and your coding tools.

```sh
codegraph doctor
```

## The shell cannot find `codegraph`

The installer puts the binary in `~/.local/bin`. Add that folder to your `PATH`:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Put the line in `~/.zshrc` or `~/.bashrc` to keep it. Then open a new terminal.

## The download fails

The installer needs a published release for your platform. If there is none, build from source. The steps are in the [quickstart](quickstart.md#1-install-codegraph).

## My agent does not use CodeGraph

1. Run `codegraph doctor` and look at `detected_harnesses`.
2. Start the agent again. Most agents read MCP settings only at the start.
3. In Claude Code, run `/mcp` and look for `codegraph`.
4. Ask for it by name: "Use CodeGraph to…".

Some desktop apps do not read your shell `PATH`. In that case, use the full path to the binary. Find it with `which codegraph`.

**Claude Code for all projects.** Both `codegraph setup --harness claude-code --scope global` and `claude mcp add --scope user codegraph -- codegraph mcp` write to `~/.claude.json`, where Claude Code reads user-level MCP servers.

## A trace or link looks incomplete after an edit

CLI query commands, the MCP server, and the Explorer automatically re-parse edited files and run incremental enrichment (`O(dirty)`), keeping UI surfaces, routes, tables, and cross-file Figma links up to date.

If you changed git history, added a new SCIP index, or want a clean full pass, run:

```sh
codegraph index
```

## A Figma Code Connect link is missing

Verify that your `*.figma.*` file imports or references the exact component symbol name defined in your codebase, then run `codegraph index`. If the database itself was corrupted or interrupted, rebuild it cleanly:

```sh
rm .codegraph/graph.db*
codegraph index
```

This clears saved snapshots and synced tickets from the database while leaving your notes, features, knowledge, and rules intact in their YAML files. Afterwards, re-run `sync-tickets` and save any snapshots you need.

## My note does not show in `context`

`codegraph annotate` accepts either a short symbol name or a full node ID from `codegraph locate <name> --limit 1`. If multiple files define symbols with the same short name, pass the full node ID from `locate` so the note attaches to the exact symbol you intend.

## A file is not in the graph

CodeGraph skips a file when one of these is true:

- git ignores it, or `.codegraphignore` lists it
- it is in `node_modules`, `target`, `dist`, `build`, `vendor`, `.venv` or `__pycache__`
- it is larger than 1 MB, or it looks minified or generated
- its language is not in the [language list](../README.md#supported-languages-16)

You can change the size limit in the [configuration](configuration.md#index-settings).

## The port is in use

Choose another port:

```sh
codegraph serve --port 7500
```

## `check` passes, but I expected a failure

- Look at `rules_evaluated` in the result. If it is 0, CodeGraph did not find `.codegraph/policy.yaml`.
- Run `codegraph index` before `codegraph check`.
- Increase `max_depth` if the path has more steps.

## `sync-tickets` refuses to run my command

This is a safety rule. CodeGraph does not run a shell command from a repository until you trust it. Read the command first. If you agree with it, run:

```sh
codegraph repos trust
```

## Remove CodeGraph from a repository

```sh
rm .codegraph/graph.db*
codegraph repos prune
```

`repos prune` removes repositories that no longer exist from the list on your computer. Delete the full `.codegraph` folder only if you do not need your notes, features and rules.

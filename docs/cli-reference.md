# CLI reference

Every command follows the same pattern:

```text
codegraph [global options] <command> [options]
```

Run `codegraph --help` or `codegraph <command> --help` to see the options in your terminal.

## Global options

| Option | What it does | Default |
| --- | --- | --- |
| `--repo <repository>` | Selects the repository by path, by `repo_id`, or by name if only one has that name | The [repository around the current folder](#which-folder-counts-as-the-repository) |
| `--db <path>` | Uses a different database file | `.codegraph/graph.db` |
| `--central-store` | Keeps the database in `~/.codegraph/repos/`, so your repository stays clean | Off |
| `--compact` | Prints JSON on one line | Off |

## Which folder counts as the repository?

CodeGraph uses the same rule for the current folder, `--repo`, `CODEGRAPH_REPO`, the `repo` argument of an MCP tool, and the folders that your coding tool has open:

1. The path must exist. CodeGraph does not create it.
2. From there, CodeGraph goes up to the nearest folder with `.git`, or with a `.codegraph` folder that you put files in, such as `config.yaml`. A subfolder of a repository therefore uses the graph of the whole repository. Without either, CodeGraph uses the folder itself.
3. It refuses your home folder, the folders above it, and the root of the disk, because they hold much more than one project.

## Which command do I need?

| I want to… | Command |
| --- | --- |
| Read or update a repository | [`index`](#index) |
| See the overall structure | [`arch`](#arch), [`overview`](#overview) |
| Find something | [`locate`](#locate) |
| Prepare an edit | [`context`](#context), [`impact`](#impact) |
| Follow code as it runs | [`trace`](#trace), [`trace-ux`](#trace-ux), [`sequence`](#sequence) |
| See tables and events | [`erd`](#erd) |
| Work with features, tickets and designs | [`product`](#product), [`ticket`](#ticket), [`sync-tickets`](#sync-tickets), [`sync-design`](#sync-design), [`design-drift`](#design-drift), [`feature-coverage`](#feature-coverage) |
| Compare two versions | [`snapshot`](#snapshot), [`diff`](#diff), [`pr-walkthrough`](#pr-walkthrough) |
| Enforce rules | [`check`](#check) |
| Share or record knowledge | [`annotate`](#annotate), [`report`](#report), [`export`](#export) |
| Run a server | [`serve`](#serve), [`mcp`](#mcp), [`daemon`](#daemon) |
| Manage the installation | [`setup`](#setup), [`doctor`](#doctor), [`repos`](#repos), [`stats`](#stats) |

---

## Index

### `index`

Reads the repository. After the first time, it reads only the files that changed.

```sh
codegraph index
codegraph index --snapshot baseline
```

| Option | What it does |
| --- | --- |
| `--no-git` | Skips git history. The index is faster, but it has no ticket links or co-change warnings from commits. |
| `--scip <file>` | Uses a SCIP index in JSON to make links more exact |
| `--snapshot <name>` | Saves a snapshot after the index |

### `enrich`

Runs only the second half of `index`: routes, tables, screens, designs, features and domains. You rarely need it, because `index` includes it. It accepts `--scip <file>`.

### `capabilities`

Shows what CodeGraph found in this repository: languages, screens, tickets, designs and indexers.

---

## Explore

### `arch`

Shows the domains or modules, the links between them, shared utilities and import cycles.

```sh
codegraph arch
codegraph arch --level modules --scope crates/codegraph-graph
```

| Option | Default |
| --- | --- |
| `--level domains` or `--level modules` | `domains` |
| `--scope <name>` | The whole repository |

### `overview`

Shows a short picture of the whole repository, with its most connected symbols.

```sh
codegraph overview --max-nodes 80
```

| Option | Default |
| --- | --- |
| `--max-nodes <n>` | 150 |
| `--scope <name>` | The whole repository |

### `locate`

Finds symbols, buttons, screens, routes, tables, designs, features and tickets.

```sh
codegraph locate "Pay Now"
codegraph locate orders --kind table --limit 5
```

| Option | Default |
| --- | --- |
| `--kind <kind>` | All kinds |
| `--limit <n>` | 10 |

The kinds are `file`, `module`, `class`, `interface`, `struct`, `trait`, `enum`, `function`, `method`, `test`, `route`, `table`, `event`, `concept`, `feature`, `prototype`, `design_component`, `ui_surface`, `ui_element`, `ticket`, `feature_flag` and `requirement`.

### `context`

Collects what you must know about one symbol, within a token budget.

```sh
codegraph context saveOrderRecord --intent debug --budget 1500
```

| Option | Default |
| --- | --- |
| `--intent edit`, `debug` or `refactor` | `edit` |
| `--budget <tokens>` | 2000 |

### `impact`

Shows what a change can affect: symbols, files, tests, screens, designs, features and tickets. You can give more than one target.

```sh
codegraph impact saveOrderRecord registerOrderRoutes --depth 2
```

| Option | Default |
| --- | --- |
| `--depth <n>` | 3 |

### `trace`

Follows the calls from a function, a handler or a route.

```sh
codegraph trace registerOrderRoutes --depth 4
```

The default depth is 6.

### `trace-ux`

Follows a button or a screen to its routes, tables and events. It also lists designs, features and E2E tests.

```sh
codegraph trace-ux "Pay Now"
```

The default depth is 8.

### `sequence`

Gives the same path as an ordered list of messages between layers. Use it to draw a sequence diagram.

```sh
codegraph sequence "Pay Now"
```

The default depth is 8.

### `erd`

Lists each table with its readers and writers, and each event with its publishers and subscribers.

---

## Product, tickets and designs

### `product`

Shows features with their designs, screens and tickets. Use `--scope <name>` to limit the result.

### `ticket`

Shows one ticket and the code that belongs to it. You can use an ID or some words. Run [`sync-tickets`](#sync-tickets) first.

```sh
codegraph ticket LARK-88
codegraph ticket "idempotency"
```

### `sync-tickets`

Loads tickets into the graph.

```sh
codegraph sync-tickets
codegraph sync-tickets --provider github
codegraph sync-tickets --from-file export.csv --provider jira
```

| Option | What it does | Default |
| --- | --- | --- |
| `--from-file <file>` | Reads JSON, YAML or CSV | `.codegraph/tickets.json` |
| `--provider <name>` | Names the source. `github` uses the `gh` CLI. | `custom` |
| `--mapping <name>` | Selects a field mapping from `config.yaml` | The provider name |
| `--provider-cmd <command>` | Runs a command that prints JSON | None |
| `--allow-custom-cmd` | Permits `--provider-cmd` one time in a repository that you do not trust yet | Off |

### `sync-design`

Loads a list of designs from `.codegraph/design.json`. Use `--from-file <file>` for a different file.

### `design-drift`

Lists designs that are newer than their code, designs without code, and screens without a design.

### `feature-coverage`

Counts the code, screens, designs, tests and tickets for each feature. It also lists controls that belong to no feature.

---

## Compare and enforce

### `snapshot`

Saves the links of the current graph under a name.

```sh
codegraph snapshot main
```

### `diff`

Compares the current graph with a snapshot. It shows added links, removed links and import cycles.

```sh
codegraph diff main
```

### `pr-walkthrough`

Summarises a change against a git ref.

```sh
codegraph pr-walkthrough --base main --format md --out walkthrough.md
```

| Option | Default |
| --- | --- |
| `--base <ref>` | `HEAD~1` |
| `--format json` or `--format md` | `json` |
| `--out <file>` | The terminal |

The link count here comes from the parser. To see changes in tables, routes and events too, use `diff`.

### `check`

Tests the graph against your [rules](configuration.md#rules). It exits with code 0 when all rules pass, and with code 1 when a rule fails.

```sh
codegraph check
codegraph check --policy rules/strict.yaml
```

---

## Share and record

### `annotate`

Adds a note to a symbol or domain. Accepts either a short symbol name or a full node/community ID from `locate` (resolved automatically to the canonical ID).

```sh
codegraph annotate saveOrderRecord --kind adr --body "Keep this idempotent."
```

| Option | Default |
| --- | --- |
| `--body <text>` | Required |
| `--kind <text>` | `note` |
| `--author <name>` | `human` |

### `report`

Writes an architecture report in Markdown, with a Mermaid diagram. Use `--out <file>` to choose the file.

### `export`

Writes one HTML file that works offline.

```sh
codegraph export --html codegraph.html --title "Our architecture"
```

`--html` is required. The default title is the name of the repository.

---

## Servers

### `serve`

Starts the [Explorer](explorer.md).

| Option | Default |
| --- | --- |
| `--host <address>` | `127.0.0.1` |
| `--port <n>` | 7420 |
| `--allow-host <name>` | None. Also accepts requests for this host name. You can repeat it. |
| `--ui-dist <folder>` | The Explorer inside the binary. Use this option only to develop the Explorer. |

### `mcp`

Starts the MCP server for one agent. Your coding tool normally runs this command for you.

| Option | Default |
| --- | --- |
| `--transport stdio` or `--transport http` | `stdio` |
| `--host <address>` | `127.0.0.1` (HTTP only) |
| `--port <n>` | 7421 (HTTP only) |
| `--allow-host <name>` | None. Also accepts requests for this host name (HTTP only). You can repeat it. |
| `--read-only` | Off. When it is on, agents cannot write notes or facts. |

### `daemon`

Starts one MCP server over HTTP for all your repositories. It accepts `--host`, `--port`, `--allow-host` and `--read-only`.

> [!WARNING]
> The servers have no login. Keep the default address, `127.0.0.1`. To use them from another computer, see [Remote access](mcp-reference.md#remote-access).

---

## Installation

### `setup`

Connects CodeGraph to your coding tools. It keeps your existing settings.

```sh
codegraph setup --harness auto --scope global --dry-run
```

| Option | Default |
| --- | --- |
| `--harness <name>` | `auto`, which finds the tools that you have |
| `--scope global` or `--scope project` | `global` |
| `--binary <path>` | `codegraph` when it is on your `PATH`. If it is not, the full path of the program you are running, or `npx` with `--scope project`. |
| `--npx` | Off. When it is on, your tools start CodeGraph with `npx -y @y-wenbin/codegraph`, so you do not have to install it. |
| `--dry-run` | Off. When it is on, CodeGraph lists the changes and writes nothing. |

The names are `claude-code`, `codex`, `cursor`, `vscode`, `opencode`, `antigravity`, `deepseek-harness`, `generic-mcp` and `shell-agent`.

If a settings file is not plain JSON, for example because it has comments, `setup` does not change it. It prints the lines to add, sets up your other tools, and ends with exit code 1.

### `doctor`

Checks the database, the Explorer, git and the coding tools that it finds.

### `repos`

| Command | What it does |
| --- | --- |
| `repos list` | Lists the repositories that you have indexed |
| `repos prune` | Removes repositories that no longer exist from the list |
| `repos trust` | Permits custom ticket commands in this repository |
| `repos untrust` | Removes that permission |

### `stats`

Counts files, symbols and links by kind and by source.

---

## Environment variables

| Variable | What it does |
| --- | --- |
| `CODEGRAPH_REPO` | Selects the repository when you do not use `--repo` |
| `CODEGRAPH_HOME` | Changes the folder for shared data. The default is `~/.codegraph`. |
| `CODEGRAPH_STORAGE=central` | Does the same as `--central-store` |
| `CODEGRAPH_INSTALL_DIR` | Tells the installer where to put the binary |
| `CODEGRAPH_VERSION` | Tells the installer which release to get, such as `v0.1.0` |

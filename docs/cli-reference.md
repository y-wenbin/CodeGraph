# CLI reference

Every command follows the same pattern:

```text
the-cartographer [global options] <command> [options]
```

Run `the-cartographer --help` or `the-cartographer <command> --help` to see the options in your terminal.

The commands that ask questions print the same JSON as the MCP tools, without a size limit. The [MCP reference](mcp-reference.md#what-an-answer-looks-like) explains `match`, `status`, `reasons` and [how symbols are listed](mcp-reference.md#lists-of-symbols). They also read changed files again before they answer.

## Global options

<table>
<tr>
<th width="300" align="left">Option</th>
<th width="600" align="left">What it does</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><code>--repo &lt;repository&gt;</code></td>
<td>Selects the repository by path, by <code>repo_id</code>, or by name if only one has that name</td>
<td>The <a href="#which-folder-counts-as-the-repository">repository around the current folder</a></td>
</tr>
<tr>
<td><code>--db &lt;path&gt;</code></td>
<td>Uses a different database file</td>
<td><code>.cartographer/graph.db</code></td>
</tr>
<tr>
<td><code>--central-store</code></td>
<td>Keeps the database in <code>~/.cartographer/repos/</code>, so your repository stays clean</td>
<td>Off</td>
</tr>
<tr>
<td><code>--compact</code></td>
<td>Prints JSON on one line</td>
<td>Off</td>
</tr>
</table>

## Which folder counts as the repository?

The Cartographer uses the same rule for the current folder, `--repo`, `CARTOGRAPHER_REPO`, the `repo` argument of an MCP tool, and the folders that your coding tool has open:

1. The path must exist. It is never created for you.
2. From there, The Cartographer goes up to the nearest folder with `.git`, or with a `.cartographer` folder that you put files in, such as `config.yaml`. A `.codegraph` folder from before the [new name](migrating-from-codegraph.md) counts in the same way. A subfolder of a repository therefore uses the graph of the whole repository. Without either, it uses the folder itself.
3. It refuses your home folder, the folders above it, and the root of the disk, because they hold much more than one project.

## Which command do I need?

<table>
<tr>
<th width="400" align="left">I want to…</th>
<th width="800" align="left">Command</th>
</tr>
<tr>
<td>Read or update a repository</td>
<td><a href="#index"><code>index</code></a></td>
</tr>
<tr>
<td>See the overall structure</td>
<td><a href="#arch"><code>arch</code></a>, <a href="#overview"><code>overview</code></a></td>
</tr>
<tr>
<td>Find something</td>
<td><a href="#locate"><code>locate</code></a></td>
</tr>
<tr>
<td>Prepare an edit</td>
<td><a href="#context"><code>context</code></a>, <a href="#impact"><code>impact</code></a></td>
</tr>
<tr>
<td>Follow code as it runs</td>
<td><a href="#trace"><code>trace</code></a>, <a href="#trace-ux"><code>trace-ux</code></a>, <a href="#sequence"><code>sequence</code></a></td>
</tr>
<tr>
<td>See tables and events</td>
<td><a href="#erd"><code>erd</code></a></td>
</tr>
<tr>
<td>Work with features, tickets and designs</td>
<td><a href="#product"><code>product</code></a>, <a href="#ticket"><code>ticket</code></a>, <a href="#sync-tickets"><code>sync-tickets</code></a>, <a href="#sync-design"><code>sync-design</code></a>, <a href="#design-drift"><code>design-drift</code></a>, <a href="#feature-coverage"><code>feature-coverage</code></a></td>
</tr>
<tr>
<td>Compare two versions</td>
<td><a href="#snapshot"><code>snapshot</code></a>, <a href="#diff"><code>diff</code></a>, <a href="#pr-walkthrough"><code>pr-walkthrough</code></a></td>
</tr>
<tr>
<td>Enforce rules</td>
<td><a href="#check"><code>check</code></a></td>
</tr>
<tr>
<td>Share or record knowledge</td>
<td><a href="#annotate"><code>annotate</code></a>, <a href="#report"><code>report</code></a>, <a href="#export"><code>export</code></a></td>
</tr>
<tr>
<td>Run a server</td>
<td><a href="#serve"><code>serve</code></a>, <a href="#mcp"><code>mcp</code></a>, <a href="#daemon"><code>daemon</code></a></td>
</tr>
<tr>
<td>Manage the installation</td>
<td><a href="#setup"><code>setup</code></a>, <a href="#doctor"><code>doctor</code></a>, <a href="#repos"><code>repos</code></a>, <a href="#migrate"><code>migrate</code></a>, <a href="#stats"><code>stats</code></a></td>
</tr>
</table>

---

## Index

### `index`

Reads the repository. After the first time, it reads only the files that changed.

```sh
the-cartographer index
the-cartographer index --snapshot baseline
```

<table>
<tr>
<th width="400" align="left">Option</th>
<th width="800" align="left">What it does</th>
</tr>
<tr>
<td><code>--no-git</code></td>
<td>Skips git history. The index is faster, but it has no ticket links or co-change warnings from commits.</td>
</tr>
<tr>
<td><code>--scip &lt;file&gt;</code></td>
<td>Uses a <a href="configuration.md#scip-indexes">SCIP index</a> in JSON to confirm links. The default is <code>.cartographer/scip.json</code>, if there is one.</td>
</tr>
<tr>
<td><code>--snapshot &lt;name&gt;</code></td>
<td>Saves a snapshot after the index</td>
</tr>
</table>

### `enrich`

Runs only the second half of `index`: routes, tables, screens, designs, features and domains. You rarely need it, because `index` includes it. It accepts `--scip <file>`.

### `capabilities`

Shows what The Cartographer found in this repository: languages, screens, tickets, designs and indexers. `call_links` counts the calls that it could link (`linked`), those in your code that it could not (`unresolved_in_project`), and those to libraries and the language (`library_calls`). The [MCP reference](mcp-reference.md#capabilities) explains each number.

---

## Explore

### `arch`

Shows the domains or modules, the links between them, shared utilities and import cycles.

```sh
the-cartographer arch
the-cartographer arch --level modules --scope crates/cartographer-graph
```

<table>
<tr>
<th width="400" align="left">Option</th>
<th width="800" align="left">Default</th>
</tr>
<tr>
<td><code>--level domains</code> or <code>--level modules</code></td>
<td><code>domains</code></td>
</tr>
<tr>
<td><code>--scope &lt;name&gt;</code></td>
<td>The whole repository</td>
</tr>
</table>

### `overview`

Shows a short picture of the whole repository, with its most connected symbols.

```sh
the-cartographer overview --max-nodes 80
```

<table>
<tr>
<th width="400" align="left">Option</th>
<th width="800" align="left">Default</th>
</tr>
<tr>
<td><code>--max-nodes &lt;n&gt;</code>, from 10 to 500</td>
<td>150</td>
</tr>
<tr>
<td><code>--scope &lt;name&gt;</code></td>
<td>The whole repository</td>
</tr>
</table>

### `locate`

Finds symbols, buttons, screens, routes, tables, designs, features and tickets. It searches names, signatures and descriptions, not the code inside a function.

```sh
the-cartographer locate "Pay Now"
the-cartographer locate orders --kind table --limit 5
```

<table>
<tr>
<th width="400" align="left">Option</th>
<th width="800" align="left">Default</th>
</tr>
<tr>
<td><code>--kind &lt;kind&gt;</code></td>
<td>All kinds</td>
</tr>
<tr>
<td><code>--limit &lt;n&gt;</code></td>
<td>10</td>
</tr>
</table>

The kinds are `file`, `module`, `class`, `interface`, `struct`, `trait`, `enum`, `function`, `method`, `test`, `route`, `table`, `event`, `concept`, `feature`, `prototype`, `design_component`, `ui_surface`, `ui_element`, `ticket`, `feature_flag` and `requirement`.

The output is a list [by file](mcp-reference.md#lists-of-symbols). When more symbols match than `--limit` lets through, a line on stderr says how many.

### `context`

Collects what you must know about one symbol, within a token budget.

```sh
the-cartographer context saveOrderRecord --intent debug --budget 1500
```

<table>
<tr>
<th width="400" align="left">Option</th>
<th width="800" align="left">Default</th>
</tr>
<tr>
<td><code>--intent edit</code>, <code>debug</code> or <code>refactor</code></td>
<td><code>edit</code></td>
</tr>
<tr>
<td><code>--budget &lt;tokens&gt;</code>, from 500 to 6000</td>
<td>2000</td>
</tr>
</table>

You can use a name or an ID here, and in `impact`, `trace`, `trace-ux` and `sequence`. If The Cartographer finds nothing, or several symbols fit, it lists the candidates with their IDs and exits with code 1:

```text
Error: `order` matches 5 nodes. Repeat the call with the id of the candidate you mean.
  function handlePay (web/CheckoutPage.tsx:4) id: function::web/CheckoutPage.tsx::handlePay
  function registerOrderRoutes (api/orders.ts:9) id: function::api/orders.ts::registerOrderRoutes
  …
```

### `impact`

Shows what a change can affect: symbols, files, tests, screens, designs, features and tickets. You can give more than one target.

```sh
the-cartographer impact saveOrderRecord registerOrderRoutes --depth 2
```

`--depth` is for the affected symbols. Tests are searched to depth 10 even when it is lower.

<table>
<tr>
<th width="400" align="left">Option</th>
<th width="800" align="left">Default</th>
</tr>
<tr>
<td><code>--depth &lt;n&gt;</code></td>
<td>3</td>
</tr>
<tr>
<td><code>--limit &lt;n&gt;</code>, entries in each list</td>
<td>50</td>
</tr>
</table>

When `status` is `partial`, `reasons` says what is missing. The [MCP reference](mcp-reference.md#impact_analysis) lists all fields.

### `trace`

Follows the calls from a function, a handler or a route.

```sh
the-cartographer trace registerOrderRoutes --depth 4
```

The default depth is 6.

### `trace-ux`

Follows a button or a screen to its routes, tables and events. It also lists designs, features and E2E tests.

```sh
the-cartographer trace-ux "Pay Now"
```

The default depth is 8.

### `sequence`

Gives the same path as an ordered list of messages between layers. Use it to draw a sequence diagram.

```sh
the-cartographer sequence "Pay Now"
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
the-cartographer ticket LARK-88
the-cartographer ticket "idempotency"
```

### `sync-tickets`

Loads tickets into the graph.

```sh
the-cartographer sync-tickets
the-cartographer sync-tickets --provider github
the-cartographer sync-tickets --from-file export.csv --provider jira
```

<table>
<tr>
<th width="300" align="left">Option</th>
<th width="600" align="left">What it does</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><code>--from-file &lt;file&gt;</code></td>
<td>Reads JSON, YAML or CSV</td>
<td><code>.cartographer/tickets.json</code></td>
</tr>
<tr>
<td><code>--provider &lt;name&gt;</code></td>
<td>Names the source. <code>github</code> uses the <code>gh</code> CLI.</td>
<td><code>custom</code></td>
</tr>
<tr>
<td><code>--mapping &lt;name&gt;</code></td>
<td>Selects a field mapping from <code>config.yaml</code></td>
<td>The provider name</td>
</tr>
<tr>
<td><code>--provider-cmd &lt;command&gt;</code></td>
<td>Runs a command that prints JSON</td>
<td>None</td>
</tr>
<tr>
<td><code>--allow-custom-cmd</code></td>
<td>Permits <code>--provider-cmd</code> one time in a repository that you do not trust yet</td>
<td>Off</td>
</tr>
</table>

### `sync-design`

Loads a list of designs from `.cartographer/design.json`. Use `--from-file <file>` for a different file.

### `design-drift`

Lists designs that are newer than their code, designs without code, and screens without a design.

### `feature-coverage`

Counts the code, screens, designs, tests and tickets for each feature. It also lists controls that belong to no feature.

---

## Compare and enforce

### `snapshot`

Saves the links of the current graph under a name. Changed files are read first, as for every other command.

```sh
the-cartographer snapshot main
```

You choose the name. Saving again under the same name replaces the snapshot.

### `diff`

Compares the current graph with a snapshot. It shows added links, removed links and import cycles. If there is no snapshot with that name, it exits with code 1 and lists the names that you saved.

```sh
the-cartographer diff main
```

### `pr-walkthrough`

Summarises a change against a git ref: changed links, new and resolved cycles, tests to run, and the screens, designs and tickets that it touches.

```sh
the-cartographer pr-walkthrough --base main --format md --out walkthrough.md
```

<table>
<tr>
<th width="400" align="left">Option</th>
<th width="800" align="left">Default</th>
</tr>
<tr>
<td><code>--base &lt;ref&gt;</code></td>
<td><code>HEAD~1</code></td>
</tr>
<tr>
<td><code>--format json</code> or <code>--format md</code></td>
<td><code>json</code></td>
</tr>
<tr>
<td><code>--out &lt;file&gt;</code></td>
<td>The terminal</td>
</tr>
</table>

It compares from the commit where your branch left the base, so newer commits on `main` do not show up as your changes. Uncommitted changes are included, but new files only after `git add`.

If something could not be compared, `status` is `partial` and `reasons` says what. In a shallow clone it stops and asks you to fetch the history. In CI, use `fetch-depth: 0`.

The link count here covers calls, imports, inheritance and tests. To see changes in tables, routes and events too, use `diff`.

### `check`

Tests the graph against your [rules](configuration.md#rules). It exits with code 0 when all rules pass, and with code 1 when a rule fails.

```sh
the-cartographer check
the-cartographer check --policy rules/strict.yaml
```

Without `--policy` and without a `.cartographer/policy.yaml`, the check passes and `rules_evaluated` is 0. A file that you name with `--policy` has to exist. A rule that finds nothing to check fails, so a renamed folder cannot switch it off without anyone noticing.

---

## Share and record

### `annotate`

Adds a note to a symbol or domain. You can use a name or a [full ID](mcp-reference.md#lists-of-symbols). The Cartographer does not check notes against the code. For a fact that is marked when its code changes, see [`upsert_concept`](mcp-reference.md#upsert_concept).

```sh
the-cartographer annotate saveOrderRecord --kind adr --body "Keep this idempotent."
```

<table>
<tr>
<th width="400" align="left">Option</th>
<th width="800" align="left">Default</th>
</tr>
<tr>
<td><code>--body &lt;text&gt;</code></td>
<td>Required</td>
</tr>
<tr>
<td><code>--kind &lt;text&gt;</code></td>
<td><code>note</code></td>
</tr>
<tr>
<td><code>--author &lt;name&gt;</code></td>
<td><code>human</code></td>
</tr>
</table>

### `report`

Writes an architecture report in Markdown, with a Mermaid diagram. Use `--out <file>` to choose the file.

### `export`

Writes one HTML file that works offline.

```sh
the-cartographer export --html cartographer.html --title "Our architecture"
```

`--html` is required. The default title is the name of the repository.

The page has at most 1,500 symbols, the most connected ones, and 4,000 links between them. It has no files and no links of files. The numbers on the page count what it shows. Both the page and the output of the command say how many entries of each kind were left out (`left_out`).

---

## Servers

### `serve`

Starts the [Explorer](explorer.md).

<table>
<tr>
<th width="400" align="left">Option</th>
<th width="800" align="left">Default</th>
</tr>
<tr>
<td><code>--host &lt;address&gt;</code></td>
<td><code>127.0.0.1</code></td>
</tr>
<tr>
<td><code>--port &lt;n&gt;</code></td>
<td>7420</td>
</tr>
<tr>
<td><code>--allow-host &lt;name&gt;</code></td>
<td>None. Also accepts requests for this host name. You can repeat it.</td>
</tr>
<tr>
<td><code>--ui-dist &lt;folder&gt;</code></td>
<td>The Explorer inside the binary. Use this option only to develop the Explorer.</td>
</tr>
</table>

### `mcp`

Starts the MCP server for one agent. Your coding tool normally runs this command for you.

<table>
<tr>
<th width="400" align="left">Option</th>
<th width="800" align="left">Default</th>
</tr>
<tr>
<td><code>--transport stdio</code> or <code>--transport http</code></td>
<td><code>stdio</code></td>
</tr>
<tr>
<td><code>--host &lt;address&gt;</code></td>
<td><code>127.0.0.1</code> (HTTP only)</td>
</tr>
<tr>
<td><code>--port &lt;n&gt;</code></td>
<td>7421 (HTTP only)</td>
</tr>
<tr>
<td><code>--allow-host &lt;name&gt;</code></td>
<td>None. Also accepts requests for this host name (HTTP only). You can repeat it.</td>
</tr>
<tr>
<td><code>--read-only</code></td>
<td>Off. When it is on, agents cannot write notes or facts.</td>
</tr>
</table>

### `daemon`

Starts one MCP server over HTTP for all your repositories. It accepts `--host`, `--port`, `--allow-host` and `--read-only`.

> [!WARNING]
> The servers have no login. Keep the default address, `127.0.0.1`. To use them from another computer, see [Remote access](mcp-reference.md#remote-access).

---

## Installation

### `setup`

Connects The Cartographer to your coding tools. It keeps your existing settings.

```sh
the-cartographer setup --harness auto --scope global --dry-run
```

<table>
<tr>
<th width="400" align="left">Option</th>
<th width="800" align="left">Default</th>
</tr>
<tr>
<td><code>--harness &lt;name&gt;</code></td>
<td><code>auto</code>, which finds the tools that you have</td>
</tr>
<tr>
<td><code>--scope global</code> or <code>--scope project</code></td>
<td><code>global</code></td>
</tr>
<tr>
<td><code>--binary &lt;path&gt;</code>, not with <code>--npx</code></td>
<td><code>the-cartographer</code> when it is on your <code>PATH</code>. If it is not, the full path of the program you are running, or <code>npx</code> with <code>--scope project</code>.</td>
</tr>
<tr>
<td><code>--npx</code></td>
<td>Off. When it is on, your tools start The Cartographer with <code>npx -y @y-wenbin/the-cartographer@latest</code>, so you do not have to install it.</td>
</tr>
<tr>
<td><code>--dry-run</code></td>
<td>Off. When it is on, The Cartographer lists the changes and writes nothing.</td>
</tr>
</table>

The names are `claude-code`, `codex`, `cursor`, `vscode`, `opencode`, `antigravity`, `deepseek-harness`, `generic-mcp` and `shell-agent`.

If a settings file is not plain JSON, for example because it has comments, `setup` does not change it. It prints the lines to add, sets up your other tools, and ends with exit code 1.

`setup` also cleans up after CodeGraph. It replaces the server entry that it wrote under the old name, and deletes the skills and rules it wrote (`removed_old_file`). A `codegraph` server that it did not write stays, and is listed as `left_unrecognized_server`.

Each run replaces the skill and rule files that `setup` installs, so your own changes in them are lost. Keep your own text in a skill or a file with a different name.

### `doctor`

Checks the database, the Explorer, git and the coding tools that it finds. `cartographer_home` is the shared folder in use, which is `~/.codegraph` if you have only that one.

### `repos`

<table>
<tr>
<th width="400" align="left">Command</th>
<th width="800" align="left">What it does</th>
</tr>
<tr>
<td><code>repos list</code></td>
<td>Lists the repositories that you have indexed</td>
</tr>
<tr>
<td><code>repos prune</code></td>
<td>Removes repositories that no longer exist from the list</td>
</tr>
<tr>
<td><code>repos trust</code></td>
<td>Permits custom ticket commands in this repository</td>
</tr>
<tr>
<td><code>repos untrust</code></td>
<td>Removes that permission</td>
</tr>
</table>

### `migrate`

Gives the files of a project that was indexed with CodeGraph their new names. You do not have to run it, because the old names keep working.

```sh
the-cartographer migrate
```

It renames `.codegraph/` to `.cartographer/` and `.codegraphignore` to `.cartographerignore`, and brings `.gitignore`, `.git/info/exclude`, the paths in the database and the list of projects up to date. The answer lists each change:

```json
{
  "migrated": true,
  "changed": [
    "Renamed .codegraph to .cartographer in /path/to/shop.",
    "Renamed .codegraphignore to .cartographerignore in /path/to/shop.",
    "Updated .gitignore.",
    "Updated .git/info/exclude.",
    "Rewrote 3 stored paths in the graph.",
    "Updated the list of projects."
  ],
  "next": "Commit the new names if git tracks these files. The graph brings the rest up to date with the next question, or with `the-cartographer index`."
}
```

When there is nothing left to do, you get this:

```json
{
  "migrated": false,
  "changed": []
}
```

You can also run it again to finish a run that was interrupted.

It changes nothing in two cases. It then prints an error on stderr, nothing on stdout, and exits with code 1. When old and new both exist, which it also checks for the ignore file:

```text
Error: /path/to/shop has both .codegraph and .cartographer. Nothing was changed. Move what you still need from .codegraph to .cartographer, delete .codegraph, and run this again.
```

And when a program has the database open. It waits about two seconds before it says so:

```text
Error: /path/to/shop/.codegraph/graph.db is in use, by a coding tool or by `the-cartographer serve`. Nothing was changed. Close it, and run this again.
```

**`--home`** renames the folder in your home folder that all projects share, `~/.codegraph`, and follows the same rules:

```sh
the-cartographer migrate --home
```

```json
{
  "migrated": true,
  "changed": [
    "Renamed .codegraph to .cartographer in /home/you."
  ],
  "next": "Run `the-cartographer setup --scope global`, because coding tools may still start the program from the old folder."
}
```

`next` is only there when `npx` has kept programs in that folder. If databases are kept there too, `changed` also has `Updated the list of projects.` With `CARTOGRAPHER_HOME` or `CODEGRAPH_HOME` set, it refuses, because you chose that folder yourself.

See [Migrating from CodeGraph](migrating-from-codegraph.md) for the whole move.

### `stats`

Counts files, symbols and links by kind and by source.

---

## Environment variables

<table>
<tr>
<th width="400" align="left">Variable</th>
<th width="800" align="left">What it does</th>
</tr>
<tr>
<td><code>CARTOGRAPHER_REPO</code></td>
<td>Selects the repository when you do not use <code>--repo</code></td>
</tr>
<tr>
<td><code>CARTOGRAPHER_HOME</code></td>
<td>Changes the folder for shared data. The default is <code>~/.cartographer</code>.</td>
</tr>
<tr>
<td><code>CARTOGRAPHER_STORAGE=central</code></td>
<td>Does the same as <code>--central-store</code></td>
</tr>
<tr>
<td><code>CARTOGRAPHER_INSTALL_DIR</code></td>
<td>Tells the installer where to put the binary</td>
</tr>
<tr>
<td><code>CARTOGRAPHER_VERSION</code></td>
<td>Tells the installer which release to get, such as <code>v0.3.0</code></td>
</tr>
</table>

The old names, such as `CODEGRAPH_HOME`, still work. They are read when the new one is not set, or is empty.

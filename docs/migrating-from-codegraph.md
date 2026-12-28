# Migrating from CodeGraph

CodeGraph is now called The Cartographer, starting with version 0.3.0. It is the same project, made by the same person. Only the name is new, because the tool draws a map of your code, and the new name says so.

## What keeps working

Install the new version as in the [quickstart](quickstart.md#1-install-the-cartographer). After that, you do not have to do anything for these:

- **Your project folder.** If a project has a `.codegraph` folder and no `.cartographer` folder, the old one is used where it is. Your features, rules, notes and facts stay in it. Nothing is moved behind your back.
- **Your database.** It opens as before. The first index after an upgrade from 0.2.0 reads every file once, but that has nothing to do with the name.
- **Your ignore file.** `.codegraphignore` still counts. If you have both files, both are followed.
- **Your home folder.** An existing `~/.codegraph` is used until there is a `~/.cartographer`.
- **Your environment variables.** `CODEGRAPH_HOME` and the others are read when the new variable is not set.
- **The `codegraph` command, if our install script put it there.** Run the new script, and it turns the old command into a link to the new one. On Windows, it is a copy. Your existing agent settings then keep working. The script looks inside the file to see that it is ours, and never runs it. Any other `codegraph` stays, and you see `Left …/codegraph alone, because it is not a program that this script installed`. A first-time install only gets `the-cartographer`.
- **The old npm package.** Its last version passes everything on to the new package, and prints a line with the new command. If you installed it globally, its `codegraph` is a small script, so the install script leaves that alone too. Update it with npm, or uninstall it.

If you built CodeGraph with `cargo install`, the old program stays on your computer, in its old version. Remove it with `cargo uninstall codegraph-cli`.

The new install script only installs version 0.3.0 and later. If you ask it for an older one, for example with `CODEGRAPH_VERSION=v0.2.0`, it stops and gives you the address of the script for that version.

## Tidy up the names

You do not have to do this. `index` and `setup` remind you with one line while a project still uses the old folder.

**If you share the project, talk to your team first.** Version 0.2.0 and older do not know the `.cartographer` folder, so they would not find your features and rules there. Wait until everyone, and your CI, has the new version.

Close your coding tools and stop `serve` first. This matters most for servers of version 0.2.0: they open the database only for a moment at a time, so `migrate` may not notice them. Then run this in your project:

```sh
the-cartographer migrate
```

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

`changed` only lists what there was to change. The paths that your database has for features, tickets and designs are brought up to date in the same step. Your notes and links stay where they belong.

Do the same once for the folder in your home folder, which all your projects share:

```sh
the-cartographer migrate --home
```

Good to know:

- **It stops when the old and the new folder both exist**, and changes nothing. The message says what to do.
- **It also stops when a program has the database open**, such as `serve`. If a server of the old version is still running after the move, it makes a new `.codegraph` folder. Stop that server and delete the new folder, once you have checked that it holds nothing but `graph.db` files.
- **If it was interrupted, run it again.** It finishes what is left.
- **If you rename the folder yourself**, the next `the-cartographer index` corrects the stored paths. `.codegraphignore` keeps its name, and still counts.
- **Your own YAML files are not rewritten.** Old paths in notes and facts are understood. But if you wrote `.codegraph/…` in a selector in `product.yaml` or in a rule in `policy.yaml`, change it yourself, or it no longer matches.
- **With `CARTOGRAPHER_HOME` or `CODEGRAPH_HOME` set, `migrate --home` does nothing**, because you chose that folder yourself.

To bring the settings of your coding agents up to date, run:

```sh
the-cartographer setup --harness auto --scope global
```

It replaces the `codegraph` entry that an earlier `setup` wrote, and deletes the skills and rules that it wrote under the old names. `setup` replaces its own skill and rule files on every run, as it always has. Keep your own text in a skill or a file with a different name, which `setup` does not touch. An entry that `setup` did not write is left alone, and listed as `left_unrecognized_server`. If you used `--scope project`, run it again in that project with the same option. Skills that you copied to another place yourself stay there, and you can delete them.

## What you have to change yourself

- **Your GitHub workflow.** GitHub does not redirect actions when a repository gets a new name. Use `y-wenbin/the-cartographer/.github/actions/cartographer-check@main`. If you set the input `codegraph_bin`, it is now `cartographer_bin`. The [workflow example](use-cases.md#run-it-on-every-pull-request) shows it in full.
- **Your plugin.** It has a new name, so updating the old one does not bring you the new one. Install the new plugin as in the [harness guide](harnesses/README.md), and then remove the old one. In Claude Code, that is `/plugin uninstall codegraph@y-wenbin-codegraph`.
- **Permissions for single tools.** The tools have the same names, but some agents put the name of the server in front. In Claude Code, `mcp__codegraph__locate` becomes `mcp__the-cartographer__locate`.
- **Your own scripts and prompts** that use the old command, the old resource addresses or "Use CodeGraph". In the output of `doctor` and `repos list`, the field `codegraph_home` is now `cartographer_home`.

## Old and new names

<table>
<tr>
<th width="300" align="left">What</th>
<th width="450" align="left">Old</th>
<th width="450" align="left">New</th>
</tr>
<tr>
<td>Product</td>
<td>CodeGraph</td>
<td>The Cartographer</td>
</tr>
<tr>
<td>Command</td>
<td><code>codegraph</code></td>
<td><code>the-cartographer</code></td>
</tr>
<tr>
<td>npm package</td>
<td><code>@y-wenbin/codegraph</code></td>
<td><code>@y-wenbin/the-cartographer</code></td>
</tr>
<tr>
<td>GitHub repository</td>
<td><code>y-wenbin/CodeGraph</code></td>
<td><code>y-wenbin/the-cartographer</code></td>
</tr>
<tr>
<td>Project folder</td>
<td><code>.codegraph/</code></td>
<td><code>.cartographer/</code></td>
</tr>
<tr>
<td>Ignore file</td>
<td><code>.codegraphignore</code></td>
<td><code>.cartographerignore</code></td>
</tr>
<tr>
<td>Folder in your home folder</td>
<td><code>~/.codegraph/</code></td>
<td><code>~/.cartographer/</code></td>
</tr>
<tr>
<td>Environment variables</td>
<td><code>CODEGRAPH_…</code></td>
<td><code>CARTOGRAPHER_…</code>, with the same endings</td>
</tr>
<tr>
<td>MCP server and plugin</td>
<td><code>codegraph</code></td>
<td><code>the-cartographer</code></td>
</tr>
<tr>
<td>MCP resources</td>
<td><code>codegraph://…</code></td>
<td><code>cartographer://…</code></td>
</tr>
<tr>
<td>Skills</td>
<td><code>codegraph-orient</code>, <code>codegraph-product</code>, <code>codegraph-safe-edit</code></td>
<td><code>cartographer-orient</code>, <code>cartographer-product</code>, <code>cartographer-safe-edit</code></td>
</tr>
<tr>
<td>GitHub Action</td>
<td><code>codegraph-check</code></td>
<td><code>cartographer-check</code></td>
</tr>
</table>

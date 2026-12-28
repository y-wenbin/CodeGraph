# Troubleshooting

Start with this command. It checks the database, the Explorer, git and your coding tools.

```sh
the-cartographer doctor
```

## The shell cannot find `the-cartographer`

The installer puts the binary in `~/.local/bin`. Add that folder to your `PATH`:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Put the line in `~/.zshrc` or `~/.bashrc` to keep it. Then open a new terminal.

## The download fails

The installer needs a published release for your platform. If there is none, build from source. The steps are in the [quickstart](quickstart.md#1-install-the-cartographer).

## After an update

- **CodeGraph is now called The Cartographer.** Your old folder, settings and database keep working. See [Migrating from CodeGraph](migrating-from-codegraph.md).
- **The first index reads every file again.** The Cartographer upgrades the database of the last release in place, with the first command or question. That takes longer, and happens only once.
- **There is a new file, `.cartographer/graph.db.lock`.** It keeps two running copies from writing at the same time. It is empty, git ignores it, and you can leave it alone.
- **`the-cartographer check` fails with a policy that used to pass.** Unknown keys and rules that check nothing are now errors. See [`check` fails, but I expected it to pass](#check-fails-but-i-expected-it-to-pass).
- **Your own program reads `structuredContent` from the MCP server.** Read the JSON in `content[0].text` instead. `data` now also holds fields such as `match` and `status`, explained in [What an answer looks like](mcp-reference.md#what-an-answer-looks-like).
- **The session start hook is gone.** The Cartographer no longer needs one. An old hook does no harm. Run `the-cartographer setup` again to update the files that it wrote.

## The first question takes a long time

In a repository without an index, the first question waits until The Cartographer has read everything. That can take a minute or more when there are thousands of files. If your coding tool gives up before that, index first:

```sh
the-cartographer index
```

## My agent does not use The Cartographer

1. Run `the-cartographer doctor` and look at `detected_harnesses`.
2. Start the agent again. Most agents read MCP settings only at the start.
3. In Claude Code, run `/mcp` and look for `the-cartographer`.
4. Ask for it by name: "Use The Cartographer to…".

Some desktop apps do not read your shell `PATH`. In that case, use the full path to the binary. Find it with `which the-cartographer`.

**Claude Code for all projects.** Both `the-cartographer setup --harness claude-code --scope global` and `claude mcp add --scope user the-cartographer -- the-cartographer mcp` write to `~/.claude.json`, where Claude Code reads user-level MCP servers.

## A link is missing

Commands, the MCP server and the Explorer read changed files again by themselves. If a link is still missing, look at the reason:

- `the-cartographer capabilities` counts the calls without a link in `call_links`. `unresolved_in_project` are those that may lead to your code. `library_calls` lead outside it, and never have a link. The [list of reasons](mcp-reference.md#how-certain-is-a-link) explains each one.
- When `impact` returns `"status": "partial"`, `reasons` says what it left out. Raise `--depth` or `--limit` if that is the cause.
- `impact` on a type includes its methods, also when they are in another file, as in Go and Rust. If several types have the name and the code does not say which one is meant, the methods stay on their own. Ask about them directly.
- A link is certain only through a declaration in scope, an import followed to its declaration, or a type that the code states or constructs. Values from plain functions, loop variables, union types, interface calls, new names (`import { save as store }`) and wrapped handlers such as `asyncHandler(save)` stay guesses, ambiguous or unresolved. The MCP reference has the [full list](mcp-reference.md#how-certain-is-a-link). With a [SCIP index](configuration.md#scip-indexes), a compiler can confirm more links.

After you change git history or add a SCIP index, run `the-cartographer index`.

## A link is wrong

Look at its `provenance`. `INFERRED` and `AMBIGUOUS` are guesses. A type in the code (`order: Order`), or a SCIP index, gives The Cartographer what it needs to be certain. If a link marked `AST_EXTRACTED` is wrong, that is a bug, and we would like to hear about it.

## A Figma Code Connect link is missing

Verify that your `*.figma.*` file imports or references the exact component symbol name defined in your codebase, then run `the-cartographer index`. An index that was interrupted is completed by the next command. If the database itself is damaged, rebuild it:

```sh
rm .cartographer/graph.db*
the-cartographer index
```

This clears saved snapshots and synced tickets from the database while leaving your notes, features, knowledge, and rules intact in their YAML files. Afterwards, re-run `sync-tickets` and save any snapshots you need.

## My note does not show in `context`

If several symbols have the same name, the note may be on another one. `annotate` prints the `target_id` that it used. To choose the symbol yourself, pass its [full ID](mcp-reference.md#lists-of-symbols).

## A file is not in the graph

The Cartographer skips a file when one of these is true:

- git ignores it, or `.cartographerignore` lists it
- it is in `node_modules`, `target`, `dist`, `build`, `vendor`, `.venv` or `__pycache__`
- it is larger than 1 MB, or it looks minified or generated
- its language is not in the [language list](../README.md#supported-languages-16)

You can change the size limit in the [configuration](configuration.md#index-settings).

## A route or a table is missing

The Cartographer reads your code and does not run it. It can't find what is only known at run time:

- **SQL that is built step by step**, with `+=`, `.append(...)` or `.join(...)`. Strings that are joined in one expression are found.
- **NestJS prefixes** from `setGlobalPrefix`, versioning or `RouterModule`. The route is shown without them, so a call to `/api/orders` does not lead to `@Controller('orders')`. A path that is a constant, such as `@Get(PATHS.list)`, is skipped.
- **Express prefixes** from `app.use('/api', router)`. The route is shown without them.

## A file that I can no longer open is still in the graph

If you take away the read permission of a file without changing it, its last known content stays in the graph. The Cartographer does not open unchanged files, which keeps every question fast. Change the file or delete it to update the graph.

## The port is in use

Choose another port:

```sh
the-cartographer serve --port 7500
```

## The server answers `403`

The request came from a website, or it named a host that the server does not know. If you trust that name, start the server with `--allow-host <name>`. See [Which requests are accepted](mcp-reference.md#which-requests-are-accepted).

## `check` passes, but I expected a failure

- Look at `rules_evaluated` in the result. If it is 0, The Cartographer did not find `.cartographer/policy.yaml`.
- Increase `max_depth` if the path has more steps.
- Look at `low_confidence_edges_ignored`. If it is not 0, the path may go through a guess. Lower `min_confidence` to include guesses.

## `check` fails, but I expected it to pass

- **`unknown field`** means that a key in the policy has a typo or does not exist.
- **`unevaluated_rule`** means that a rule had nothing to check, or, when the rule is called `no_rules`, that the file has no rule. Look at `from_matches` and `to_matches` in the result to see which side is empty. Correct the pattern, or set `allow_empty: true` if the folder does not exist yet.
- **`policy file not found`** means that the file after `--policy` does not exist.

## `sync-tickets` refuses to run my command

This is a safety rule. The Cartographer does not run a shell command from a repository until you trust it. Read the command first. If you agree with it, run:

```sh
the-cartographer repos trust
```

## Remove The Cartographer from a repository

```sh
rm .cartographer/graph.db*
the-cartographer repos prune
```

`repos prune` removes repositories that no longer exist from the list on your computer. If your project still has a `.codegraph` folder, use that name in the first line. Delete the full folder only if you do not need your notes, features and rules.

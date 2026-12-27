# Changelog

## [0.2.0] - 2026-12-27

### Added
- **Install from any harness without installing first.** The plugin configs for Claude Code, Codex, Cursor and Antigravity now start CodeGraph with `npx -y @y-wenbin/codegraph mcp`. New: a Codex plugin and marketplace (`plugins/codex/`, `.agents/plugins/marketplace.json`), a Cursor marketplace (`.cursor-plugin/marketplace.json`), an MCP Registry entry (`server.json`), and one-click install badges in the README.
- `codegraph setup --harness vscode` for VS Code / GitHub Copilot, and `codegraph setup --npx`.
- **Calls link to route patterns.** ``fetch(`/orders/${id}`)``, `"/orders/" + id`, `/orders/123` and `/orders?limit=10` now lead to the handler for `/orders/:id` or `/orders`, in the syntax of every supported framework. As in a router, the most specific handler wins. Traces from a button to a table now cross these calls.
- An Antigravity `SessionStart` hook, equal to the one for Claude Code. Both only refresh real projects.
- **Next.js App Router.** `app/api/orders/[id]/route.ts` is indexed as `/api/orders/:id`, with its exported `GET`, `POST` and other handlers, and also with route groups, catch-all folders and re-exports.
- **Next.js `pages/api`.** `pages/api/orders/[id].ts` is indexed as `/api/orders/:id` for every method, with its default export as the handler, also inside a wrapper such as `withAuth(handler)`.
- **NestJS.** `@Controller('orders')` and `@Get(':id')` are joined to `GET /orders/:id`, with the method as the handler. Prefixes from `setGlobalPrefix` and versioning are not known.
- **SQL in more forms.** `TRUNCATE`, `JOIN`, comma lists, CTEs, `DELETE ... USING`, `MERGE`, queries on several lines and queries joined from several strings.
- More handler syntax: decorators on several lines or stacked on each other, Spring `@PatchMapping`, ASP.NET `[HttpPut]`, `[HttpPatch]` and `[HttpDelete]`, and Rust `#[put]`, `#[patch]` and `#[delete]`.
- `--allow-host <name>` for `codegraph mcp --transport http` and `codegraph serve`, for use behind a proxy that adds HTTPS. See "Remote access" in the MCP reference.
- `--repo` and the `repo` argument of MCP tools take a path, a repo id or a unique project name.

### Changed
- **One rule decides which folder is the project**, for the CLI, stdio and HTTP. A path that does not exist, your home folder, the folders above it and `/` are refused with an explanation. A Git repository wins over a nested `.codegraph/` folder, unless that folder holds files you wrote.
- **HTTP clients have their own session** (`Mcp-Session-Id`). Before, the project that one client opened changed the project of all others.
- The MCP server asks clients that support it for their project folders (`roots/list`), and answers JSON-RPC batches over HTTP.
- `codegraph setup` only configures VS Code when it is in use. A project's shared `.vscode/` folder no longer counts.
- `codegraph setup` writes the path of the downloaded binary when `codegraph` is not on your `PATH`. Before, `npx ... setup` wrote a command that did not exist.
- `codegraph setup` ends with exit code 1 when it could not configure a harness, and still configures the others.
- Existing databases are rebuilt once, on the first use after the upgrade.
- **New tagline:** "The free, agnostic and local knowledge graph for you and your agents". It now leads the README, the videos, `codegraph --help`, and every package and plugin description.

- **Changes to `product.yaml`, `knowledge.yaml`, `config.yaml`, `design.json`, design tokens and prototypes show up with the next question.** Before, they waited for the next code edit or `codegraph index`.
- `.codegraphignore` now also applies to prototypes.

### Security
- **Other websites could read your code in HTTP mode.** The MCP and Explorer servers answered every web page that knew the port. They now check `Host` and `Origin`, reject malformed host/port suffixes, and send no wildcard CORS header. Requests must name exactly one host, and browser extensions are refused. `SECURITY.md` explains who can use the servers.
- The Explorer and MCP tools no longer read files outside the project, and file names can't add headers to a download.

### Fixed
- **Incomplete index after an interruption.** A killed `index`, update or upgrade continues where it stopped, including its enrichment and Git history.
- **Updates that differed from a new index.** Renamed handlers, flags, tickets, designs shared between files, and the names shown in summaries are now updated in every file that uses them.
- **An upgrade kept old results.** Files are now parsed again when the extraction rules change. Synced design links, compiler-verified calls and Git history are kept.
- **"database is locked"** when two harnesses used the same project at the same time, and projects missing from the registry when several started at once. A damaged registry is kept as `registry.json.bak`.
- **Features that stayed after you removed them.** What is no longer in `product.yaml` is now removed from the graph. Flags and tickets that the code also mentions keep their place in the code.
- A route that several files serve no longer changes its signature with the file that was edited last.
- A JSON-RPC batch that sets the project folders without a session, or that contains `initialize`, is now refused. Before, it was answered but had no effect. Notification-only `initialize` messages no longer allocate an unreachable session.
- The registry lock also works where a lock needs write access to the file, as on some network drives.
- **Concepts that overwrote each other.** `C`, `C++` and `C#`, or `Rate Limit` and `rate-limit`, now have different ids. Existing ids stay.
- Files that are not UTF-8 (Latin-1, UTF-16) are indexed. Before, they were skipped without a message.
- PR walkthroughs read the old and the new version of a file in the same language and encoding, work in a subfolder of a Git repository, and handle any file name.
- Very deeply nested code, such as thousands of joined strings, no longer crashes the indexer.
- The Explorer says so when a project was removed. Before, it showed another project.
- **Settings loss in `codegraph setup`.** A settings file with comments was replaced, which removed your other MCP servers. Such a file is now left alone, and `setup` prints what to add. Other files keep their order and formatting.
- **Home directory indexed by accident.** After an `npx` run, using CodeGraph in a folder outside a git repository could index your whole home directory.
- **Test strings shown as real routes.** Routes, SQL, events, feature flags, design links and tickets inside string literals (for example Rust test fixtures) are no longer indexed. A route now points to its handler and not to a test that mentions it.
- **Test requests shown as handlers.** `request(app).get("/api/orders")` in a test is now a caller of the route. A small server that a test defines itself still counts as a handler.
- **Wrong method on `fetch` calls.** The method is now read from the call's options, also when they are on the next lines. Before, `DELETE` was shown as `GET`, and a path such as `/posts/1` was shown as `POST`.
- **Product table collapsed** to a thin line in windows of normal height.
- Routes, tables, events and tickets that several files share no longer disappear when one of those files is edited or deleted.
- Two indexes of the same code are now identical. Calls to a common name could resolve differently each time; uncertain ones are now marked `AMBIGUOUS`.
- The first `npx` run no longer mixes extractor output into the MCP stream, and several harnesses can start it at the same time.

## [0.1.1] - 2026-12-26

### Changed
- **CI & Release pipelines modernized for Node 24 runners.** Upgraded `actions/checkout`, `actions/setup-node`, `actions/upload-artifact`, `actions/download-artifact`, `pnpm/action-setup`, and `softprops/action-gh-release` to Node 24-native major releases (with SHA-pinned third-party actions) and moved the Explorer UI CI/release Node toolchain from EOL Node 20 to Node 24 LTS.
- **Single-build Explorer UI fan-out & caching.** Both CI and Release workflows now build `packages/explorer-ui/dist` once on `ubuntu-latest` and fan the identical static bundle out to every Rust target job, paired with `pnpm` store caching and `Swatinem/rust-cache@v2`.
- **Replaced retired `macos-13` release runner.** Switched the `x86_64-apple-darwin` release build in `.github/workflows/release.yml` to cross-compile cleanly on `macos-latest` (`rustup target add x86_64-apple-darwin`), avoiding the retired `macos-13` image and future Intel runner deprecation.
- **Aligned workspace & manifest versioning.** Extended `scripts/sync_harness_manifests.py` to also check `packages/explorer-ui/package.json` and `.claude-plugin/marketplace.json`, aligned `@types/node` to `^24` with `"engines": { "node": ">=22" }` on Explorer UI, and updated all manifests to `0.1.1`.

### Added
- **Automated dependency hygiene & CI gates.** Added `.github/dependabot.yml` (GitHub Actions, Cargo, and npm), CI `concurrency` cancellation + least-privilege `permissions`, a Linux `cargo clippy --workspace --all-targets -- -D warnings` check, and a `packages/npm-cli` launcher test suite (`npm test`).

## [0.1.0] - 2026-12-25

### Changed
- **Explorer UI redesigned.** The map draws every symbol, where the old view stopped at 48, in three layouts you can switch between: Ring (what depends on what), Web (what belongs together) and Tree (what rests on what, in 3D). The same symbols move from one layout to the next, and a panel explains the layout, points out what is worth a look, and shows, hides or focuses packages. Eight views each answer one question: Map, Data, Product, Health, Changes, Links, Flow and Impact. Adds light and dark themes, a ⌘K finder, full keyboard use, shareable URLs, phone and tablet layouts, and reduced-motion support.
- **New theme.** Winter night (`#0c162b`) and day (`#f5f3f5`). Each colour has one job: blue marks what you can press, yellow (amber by day) marks what you are looking at, and each package keeps one colour in every layout. `--accent` is now split into `--action` and `--gaze`.
- Untested symbols are counted in full; the old figure stopped at 50. End-to-end tests now count toward the control they exercise.

### Added
- **Snowy owl logo**, the new logo for CodeGraph: Representing wisdom, it represents how CodeGraph endeavours to help developers internalise their codebases and resources. Generated from the master drawings in `assets/brand` into `packages/explorer-ui/public/favicon.svg` (and mirrored to `plugins/antigravity/assets/logo.svg`). It assembles itself while a repository loads. Run `pnpm logo` after changing a master.
- `GET /api/graph` returns the whole graph in one compact response.
- `GET /api/snapshots` and `GET /api/diff?base=<name>` compare the current structure with a saved snapshot.
- One spring model (`packages/explorer-ui/src/motion/springs.ts`) drives both the canvas and the CSS easings; run `pnpm motion` after changing it.

## [0.0.1] - 2026-12-23

### Added
- **Core Graph Engine**: Local-first SQLite WAL + FTS5 schema v2 with 10 built-in Tree-sitter 0.25 languages (TypeScript, JavaScript, Java, Python, Go, Rust, R, C++, C, C#), hierarchical clustering, deterministic zero-LLM summaries, SCIP precision upgrade, and zero-staleness incremental dirty-file sync.
- **Adaptive Product, Design & Ticket Layer**: Dynamic `CapabilityProfile` discovery, TSX/JSX UI & button `TRIGGERS` extraction, Playwright/Cypress `VERIFIED_BY_E2E` links, tier-adaptive prototype linking (Figma Free & Paid Code Connect, Framer, Claude Artifacts, Storybook), git diff-hunk ticket attribution, multi-tracker JSON/CSV/GitHub/`custom_cmd` sync, `.codegraph/product.yaml`, and `design_drift`.
- **Semantic-Zoom Explorer UI**: React + TypeScript + ELKjs classic Web Worker (cross-browser Chrome/Safari/Firefox/Edge) with Zoom 0–3, Blast Radius, Execution Flow, UX Flow, Architecture Health, and SSE live updates — embedded directly into the native `codegraph` binary.
- **Multi-Repo Device Isolation**: Canonical `blake3` `repo_id`, device-wide `~/.codegraph/registry.json`, optional `--central-store` mode, automatic `.git/info/exclude`, MCP `roots/list` + per-call `repo` override, `list_repos` tool, and shared multi-repo HTTP MCP daemon.
- **Multi-Harness Plugin Support**: Canonical skills & rules, native bundles for Claude Code, Google Antigravity, OpenAI Codex CLI, OpenCode, and DeepSeek / open-source harnesses, plus `codegraph setup` and `codegraph doctor`.

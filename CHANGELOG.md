# Changelog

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

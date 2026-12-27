---
name: codegraph-orient
description: Orient quickly in an unfamiliar or multi-repository codebase using CodeGraph's deterministic architecture map, whole-graph overview, data ERD map, capability probe, and hybrid FTS5 lookup before reading raw files.
---

# Orient in a Codebase with CodeGraph

Use CodeGraph before doing broad directory scans or opening dozens of files. CodeGraph automatically stays fresh (`O(dirty)` incremental sync) against uncommitted edits across 16 languages and isolates multiple repositories on the same device by canonical `repo_id`.

## Workflow

1. **Check multi-repo context (when working across projects)**:
   - Call `list_repos` (or CLI `codegraph repos list`) to confirm the active `repo_id` and see other indexed projects on the device.
   - Pass `"repo": "<path-or-repo_id>"` on any tool call if you need to query a sibling repository.
2. **Probe available layers**:
   - Call `capabilities` (or CLI `codegraph capabilities`) to see detected languages, git signals, UI layer, design prototypes, ticket trackers, SCIP indexers, and `.codegraph/product.yaml`.
3. **Inspect top-level architecture & whole-repo topology**:
   - Call `arch_map(level="domains")` to get domains, inter-domain dependency counts, utility hubs, and circular dependencies in ~300–600 tokens.
   - Drill into a single domain with `arch_map(level="modules", scope="<domain>")`.
   - Call `full_graph_overview(max_nodes=150)` (or CLI `codegraph overview`) for a token-bounded whole-repo topology including domain cohesion, hub flags, and top-degree symbols.
4. **Inspect data stores & execution flows**:
   - Call `data_erd_map` (or CLI `codegraph erd`) to list all SQL/ORM tables (with exact readers/writers) and pub/sub events (with publishers/subscribers).
   - Call `sequence_trace(query="<entry point or route>", max_depth=8)` (or CLI `codegraph sequence <query>`) for ordered cross-layer swimlane calls.
5. **Jump straight to relevant symbols**:
   - Call `locate(query="<concept or symbol>")` to find exact file paths and line numbers via SQLite FTS5 BM25 before reading files.
6. **Share offline snapshots when collaborating**:
   - Run `codegraph export --html <path>` to emit a self-contained, zero-CDN offline HTML viewer for human review.

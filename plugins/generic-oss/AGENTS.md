# The Cartographer Instructions (DeepSeek, OpenHands, SWE-agent, Cline, Goose, Aider & Shell Harnesses)

This repository supports **The Cartographer**, the free, agnostic and local knowledge graph for you and your agents. It covers code and product context across 16 languages, in one SQLite file.

## Option A — MCP Tools (Preferred when MCP is supported)
Connect via stdio (`the-cartographer mcp`) or Streamable HTTP (`the-cartographer daemon --port 7421` → `POST http://127.0.0.1:7421/mcp`):
- `list_repos`: Verify active `repo_id` and discover other indexed repositories on this device.
- `capabilities`: Detect active languages, UI layer, prototypes, ticket sources, and `.cartographer/product.yaml`.
- `arch_map` / `full_graph_overview`: Get compact domains/modules, whole-repo topology, cohesion, hubs, and circular dependency alerts.
- `data_erd_map` / `sequence_trace`: Inspect SQL/ORM tables, pub/sub events, and ordered cross-layer swimlanes.
- `locate`: Hybrid FTS5 BM25 symbol/UI/route/ticket lookup.
- `context_pack`: Deterministic token-budgeted edit/debug/refactor subgraph (contracts, callers, callees, tests, ADRs, commit-verified agent knowledge).
- `impact_analysis`: Reverse blast radius, exact tests to re-run, git co-change warnings, and affected UI/prototypes/tickets.
- `trace_flow` / `trace_ux`: Vertical code or click-to-database execution traces.
- `product_map` / `ticket_context` / `design_drift` / `feature_coverage`: Adaptive product/design/ticket queries when present.
- `graph_diff` / `annotate` / `upsert_concept` / `link_nodes`: Snapshot diffs, ADRs, and commit-verified agent knowledge (`.cartographer/knowledge.yaml`).

## Option B — Direct CLI JSON Mode (For shell-only open-source harnesses)
Every query subcommand of The Cartographer's CLI outputs deterministic JSON and auto-syncs dirty files before answering:
```sh
the-cartographer --repo . capabilities
the-cartographer --repo . arch --level domains
the-cartographer --repo . overview --max-nodes 150
the-cartographer --repo . erd
the-cartographer --repo . sequence <entry_point> --depth 8
the-cartographer --repo . locate <symbol>
the-cartographer --repo . context <symbol> --intent edit --budget 1500
the-cartographer --repo . impact <symbol> --depth 3
the-cartographer --repo . trace <entry_point> --depth 6
the-cartographer --repo . pr-walkthrough --base main
the-cartographer --repo . check
the-cartographer --repo . export --html cartographer-map.html
```

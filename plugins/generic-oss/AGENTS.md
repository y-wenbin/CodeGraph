# CodeGraph Instructions (DeepSeek, OpenHands, SWE-agent, Cline, Goose, Aider & Shell Harnesses)

This repository supports **CodeGraph**, the free, agnostic and local knowledge graph for you and your agents. It covers code and product context across 16 languages, in one SQLite file.

## Option A — MCP Tools (Preferred when MCP is supported)
Connect via stdio (`codegraph mcp`) or Streamable HTTP (`codegraph daemon --port 7421` → `POST http://127.0.0.1:7421/mcp`):
- `list_repos`: Verify active `repo_id` and discover other indexed repositories on this device.
- `capabilities`: Detect active languages, UI layer, prototypes, ticket sources, and `.codegraph/product.yaml`.
- `arch_map` / `full_graph_overview`: Get compact domains/modules, whole-repo topology, cohesion, hubs, and circular dependency alerts.
- `data_erd_map` / `sequence_trace`: Inspect SQL/ORM tables, pub/sub events, and ordered cross-layer swimlanes.
- `locate`: Hybrid FTS5 BM25 symbol/UI/route/ticket lookup.
- `context_pack`: Deterministic token-budgeted edit/debug/refactor subgraph (contracts, callers, callees, tests, ADRs, commit-verified agent knowledge).
- `impact_analysis`: Reverse blast radius, exact tests to re-run, git co-change warnings, and affected UI/prototypes/tickets.
- `trace_flow` / `trace_ux`: Vertical code or click-to-database execution traces.
- `product_map` / `ticket_context` / `design_drift` / `feature_coverage`: Adaptive product/design/ticket queries when present.
- `graph_diff` / `annotate` / `upsert_concept` / `link_nodes`: Snapshot diffs, ADRs, and commit-verified agent knowledge (`.codegraph/knowledge.yaml`).

## Option B — Direct CLI JSON Mode (For shell-only open-source harnesses)
Every CodeGraph CLI query subcommand outputs deterministic JSON and auto-syncs dirty files before answering:
```sh
codegraph --repo . capabilities
codegraph --repo . arch --level domains
codegraph --repo . overview --max-nodes 150
codegraph --repo . erd
codegraph --repo . sequence <entry_point> --depth 8
codegraph --repo . locate <symbol>
codegraph --repo . context <symbol> --intent edit --budget 1500
codegraph --repo . impact <symbol> --depth 3
codegraph --repo . trace <entry_point> --depth 6
codegraph --repo . pr-walkthrough --base main
codegraph --repo . check
codegraph --repo . export --html codegraph-map.html
```

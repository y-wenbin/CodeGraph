# CodeGraph Agent Steering Rules

When working in a repository with CodeGraph available (via MCP tools or the `codegraph` CLI):

1. **Orient structurally first**: Prefer `capabilities` + `arch_map` + `full_graph_overview` + `locate` (and `data_erd_map` / `sequence_trace` for data or request flows) over blind recursive file scans.
2. **Check impact before editing shared symbols**: Call `context_pack` and `impact_analysis` before changing functions, types, routes, DB queries, or UI components so you honor contracts, pinned ADRs/annotations, commit-verified agent knowledge, git co-change warnings, and affected tests.
3. **Record only commit-verified knowledge**: When persisting semantic concepts or cross-node rationale via `upsert_concept` / `link_nodes`, always anchor to an exact `source_file`, `line`, and `verified_commit` (never invent anchors; respect `--read-only`).
4. **Respect multi-repo isolation**: Verify `repo_context.repo_id` in tool results when working across multiple projects on the same device; pass `repo` explicitly if querying a sibling repository.
5. **Preserve zero-noise adaptation**: Only call `product_map`, `trace_ux`, `ticket_context`, `design_drift`, or `feature_coverage` when `capabilities` indicates UI, prototype, ticket, or product manifest layers are active.
6. **Verify PR health & policy gates**: Before finishing multi-file refactors, run `graph_diff`, `codegraph pr-walkthrough --base <git-ref>`, and (when `.codegraph/policy.yaml` exists) `codegraph check`.
7. **CLI fallback (for non-MCP harnesses)**: Run `codegraph --repo <path> capabilities`, `arch`, `overview`, `erd`, `sequence <query>`, `locate <query>`, `context <target> --budget 1500`, `impact <target>`, `pr-walkthrough --base <ref>`, `check`, or `export --html <path>` — all query subcommands return deterministic JSON.

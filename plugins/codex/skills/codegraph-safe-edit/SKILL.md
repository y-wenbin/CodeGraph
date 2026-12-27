---
name: codegraph-safe-edit
description: Gather deterministic token-budgeted context, reverse blast radius, required tests, commit-verified agent knowledge, PR walkthroughs, and CI policy checks before and after editing symbols.
---

# Safe Editing & Refactoring with CodeGraph

Use this workflow before and after modifying any shared function, class, route, schema, or UI component.

## Before Editing

1. **Fetch a token-budgeted context pack**:
   - Call `context_pack(target="<symbol>", intent="edit", token_budget=2000)` (use `intent="debug"` for bugs or `intent="refactor"` for structural changes).
   - Pay attention to:
     - **Contracts** (`EXTENDS` / `IMPLEMENTS`)
     - **Human annotations / ADRs** and **commit-verified agent knowledge** pinned to the symbol (watch for `stale: true` items whose source anchor shifted)
     - **Framework boundaries** (routes, SQL tables, pub/sub events)
     - **Product context** (linked UI buttons, prototypes, tickets) when present
2. **Check blast radius & required tests**:
   - Call `impact_analysis(targets=["<symbol>"], max_depth=3)`.
   - Note every affected file, `tests_to_run`, `git_co_change_warnings`, and any impacted UI elements or prototypes.
3. **Trace execution & data boundaries when needed**:
   - Call `trace_flow(entry_point="<symbol>", max_depth=6)` or `sequence_trace(query="<symbol>", max_depth=8)` to confirm downstream callers, routes, tables, and events.

## After Editing

4. **Verify structural health, PR diff & policy gates**:
   - If a baseline snapshot exists, call `graph_diff(base_snapshot="<snapshot>")` to confirm no unintended circular dependencies or cross-domain leaks were introduced.
   - Run `codegraph pr-walkthrough --base <git-ref>` (e.g. `main` or `HEAD~1`) to review exact structural edge diffs, cycle delta, impacted tests/UI/tickets, and co-change warnings.
   - If `.codegraph/policy.yaml` exists, run `codegraph check` to verify forbidden dependency paths, cycle limits, design drift, and E2E coverage before committing.
5. **Persist durable invariants (commit-verified)**:
   - Pin human/ADR notes with `annotate(target_id="<node_id>", kind="adr", body="...")`.
   - Record discovered semantic concepts or cross-node rationales with `upsert_concept` and `link_nodes` (requires `source_file`, `line`, and `verified_commit`; automatically flagged `stale: true` if the anchored code later shifts). Both are disabled under `--read-only`.

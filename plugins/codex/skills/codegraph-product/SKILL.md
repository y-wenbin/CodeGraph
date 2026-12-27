---
name: codegraph-product
description: Trace user-facing features, UI buttons, design prototypes (Figma, Framer, Claude Artifacts), and tickets (GitHub, Linear, Jira, Lark Bitables) end-to-end to backend services and database tables.
---

# Product, Design & UX Traceability with CodeGraph

CodeGraph adapts automatically to whatever product/design/ticket resources exist in a repository (returning `layer_not_present` cleanly on pure-code repos).

## Workflow

1. **Check product & design overview**:
   - Call `capabilities` first to confirm product/UI/prototype/ticket layers are active.
   - Call `product_map` to view Features → Prototypes → UI Surfaces/Buttons → Tickets.
2. **Trace a UI interaction end-to-end**:
   - Call `trace_ux(query="<button label or screen>", max_depth=8)` to walk `Prototype ↔ UI Element → Frontend Handler → HTTP Route → Backend Service → DB Table / Event` plus linked Playwright/Cypress E2E tests.
   - Call `sequence_trace(query="<button label or route>", max_depth=8)` for ordered cross-layer swimlanes, or `data_erd_map` to see every table/event touched downstream.
3. **Start from a ticket**:
   - Call `ticket_context(query="<TICKET-ID or description>")` to retrieve ticket metadata, exact git diff-hunk-linked code symbols, features, and prototypes.
4. **Audit drift, coverage & policy compliance**:
   - Call `design_drift` to spot prototypes modified more recently than linked code, unimplemented prototypes, and unlinked UI screens.
   - Call `feature_coverage` to find features lacking E2E tests, unmapped UI controls, or orphaned feature flags.
   - Run `codegraph pr-walkthrough --base <git-ref>` or `codegraph check` to ensure PRs do not introduce design drift or break E2E coverage thresholds.
5. **Capture product-to-code rationale**:
   - Use `upsert_concept` (with `kind="requirement"`) and `link_nodes` anchored to `source_file`, `line`, and `verified_commit` to record non-obvious product invariants in `.codegraph/knowledge.yaml`.

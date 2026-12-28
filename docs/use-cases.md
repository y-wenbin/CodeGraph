# Use cases

Each example starts with a real question. The output comes from real runs, with some fields left out (shown as `…`). Examples 2 to 7 use the sample app from the [quickstart](quickstart.md#2-get-the-sample-app). Examples 1 and 8 use this project's own repository.

1. [Understand a codebase that is new to you](#1-understand-a-codebase-that-is-new-to-you)
2. [Change a function safely](#2-change-a-function-safely)
3. [Follow a button to the database](#3-follow-a-button-to-the-database)
4. [Start from a ticket](#4-start-from-a-ticket)
5. [Block a dependency that you do not allow](#5-block-a-dependency-that-you-do-not-allow)
6. [Review the structure of a pull request](#6-review-the-structure-of-a-pull-request)
7. [Record a decision where people will find it](#7-record-a-decision-where-people-will-find-it)
8. [Share the map with someone who has no tools](#8-share-the-map-with-someone-who-has-no-tools)

---

## 1. Understand a codebase that is new to you

**When to use it.** You join a project, or you open a repository that you have not seen for a year.

Start with the domains:

```sh
the-cartographer index
the-cartographer arch
```

```json
{
  "level": "domains",
  "status": "partial",
  "reasons": [ { "code": "entries_truncated", … } ],
  "total_files": 257,
  "total_nodes": 3416,
  "total_edges": 16463,
  …
  "domains": [
    { "name": "crates/cartographer-cli", "node_count": 1152, "cohesion": 0.91, … },
    { "name": "packages/explorer-ui", "node_count": 661, "cohesion": 1.0, … },
    …
```

`status` is `partial` because long lists, such as the entry points of each domain, are cut short. *Cohesion* goes from 0 to 1. A high value means that a domain mostly uses its own code.

Then run `the-cartographer serve` and press <kbd>1</kbd> for the map:

![The map changes between its three layouts](assets/gifs/map.gif)

Read the panel on the right. It shows the most used symbols, any import cycles, and symbols that many others use but no test calls directly.

**Ask your agent:**

```text
Use The Cartographer to orient yourself in this repository.
List the domains, how they depend on each other, and where you would start reading.
```

---

## 2. Change a function safely

**When to use it.** You want to change shared code and you need to know the cost first.

Ask what the change can affect:

```sh
the-cartographer impact saveOrderRecord
```

```json
{
  "status": "partial",
  "reasons": [ { "code": "depth_limit_reached", "message": "More dependents lie beyond depth 3." } ],
  "affected_symbols": [
    {
      "file": "api/orders.ts",
      "depth": 1,
      "symbols": [
        { "name": "order.created", "line": 5, "via_kind": "PUBLISHES_EVENT", … },
        { "name": "registerOrderRoutes", "line": 9, "via_kind": "CALLS", … },
        { "name": "POST /api/orders", "line": 10, "depth": 2, "via_kind": "EXPOSES_ROUTE", … }
      ]
    },
    {
      "file": "web/CheckoutPage.tsx",
      "symbols": [ { "name": "handlePay", "line": 4, "depth": 3, "via_kind": "CALLS_ROUTE", … } ]
    }
  ],
  "tests_to_run": [
    {
      "file": "tests/checkout.spec.ts",
      "symbols": [
        {
          "name": "testExpressCheckoutE2e",
          "line": 1,
          "depth": 5,
          "path": ["registerOrderRoutes", "POST /api/orders", "handlePay", "Pay Now"],
          …
        }
      ]
    }
  ],
  "affected_ui_elements": [ { "name": "Pay Now", … }, { "name": "CheckoutPage", … } ],
  "affected_features": [ { "name": "Express Checkout", … } ],
  "related_tickets": [ { "id": "ticket::LARK-88", … } ],
  …
}
```

Symbols are listed by file. A field beside `symbols`, such as `depth` here, holds for every symbol without its own.

`path` leads from your function to the test: a route calls it, **Pay Now** calls the route, and the test covers **Pay Now**. If `tests_to_run` is empty, `no_tests_reason` says why. With `no_test_reaches_target`, no test in the graph gets there. Write one before you edit.

`status` is `partial`, because more code depends on this function beyond three steps. Run it again with `--depth 6` to see all of it.

Then get the context for the edit:

```sh
the-cartographer context saveOrderRecord --intent edit --budget 1500
```

The result includes callers, contracts, tables, events, notes and tests. When the budget is too small for everything, The Cartographer keeps the most important items and counts the others in `left_out`.

In the Explorer, select a symbol and press <kbd>8</kbd>. The rings show how far a change can travel, and the sentence at the top gives the result.

![The Impact view for detect_file_cycles](assets/gifs/impact.gif)

**Ask your agent:**

```text
Before you edit saveOrderRecord, call context_pack and impact_analysis.
Tell me what can break. Then make the change and run the affected tests.
```

---

## 3. Follow a button to the database

**When to use it.** A customer reports a problem on a screen, and you do not know which code runs.

```sh
the-cartographer trace-ux "Pay Now"
```

<table>
<tr>
<th width="120" align="right">Depth</th>
<th width="360" align="left">From</th>
<th width="360" align="left">To</th>
<th width="360" align="left">Link</th>
</tr>
<tr>
<td align="right">1</td>
<td>Pay Now</td>
<td><code>handlePay</code></td>
<td><code>TRIGGERS</code></td>
</tr>
<tr>
<td align="right">2</td>
<td><code>handlePay</code></td>
<td><code>POST /api/orders</code></td>
<td><code>CALLS_ROUTE</code></td>
</tr>
<tr>
<td align="right">3</td>
<td><code>POST /api/orders</code></td>
<td><code>registerOrderRoutes</code></td>
<td><code>HANDLED_BY</code></td>
</tr>
<tr>
<td align="right">4</td>
<td><code>registerOrderRoutes</code></td>
<td><code>saveOrderRecord</code></td>
<td><code>CALLS</code></td>
</tr>
<tr>
<td align="right">5</td>
<td><code>saveOrderRecord</code></td>
<td><code>order.created</code></td>
<td><code>PUBLISHES_EVENT</code></td>
</tr>
<tr>
<td align="right">5</td>
<td><code>saveOrderRecord</code></td>
<td><code>inventory</code></td>
<td><code>READS_TABLE</code></td>
</tr>
<tr>
<td align="right">5</td>
<td><code>saveOrderRecord</code></td>
<td><code>orders</code></td>
<td><code>WRITES_TABLE</code></td>
</tr>
</table>

The answer also lists the linked designs, the feature and the E2E test.

![The Flow view plays each step](assets/gifs/trace-ux.gif)

To see the question from the other side, ask who uses each table:

```sh
the-cartographer erd
```

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-data-dark.png">
  <img src="assets/images/explorer-data-light.png" alt="The Data view showing writers on the left, tables and events in the centre, and readers on the right">
</picture>

**Good to know.** The Cartographer finds a button by its label, its `data-testid` or its `aria-label`. When a step makes an object, the trace goes from its class to the constructor through `CONSTRUCTED_BY`.

**Ask your agent:**

```text
A customer says Pay Now does nothing.
Use trace_ux to follow the button to the database. Then tell me where it could fail.
```

---

## 4. Start from a ticket

**When to use it.** You pick up a ticket and want to know which code it concerns.

Load the tickets first. The sample app has a Lark Bitable export:

```sh
the-cartographer sync-tickets --from-file .cartographer/lark_tickets.json --provider lark_bitable
the-cartographer ticket LARK-88
```

```json
{
  "ticket": { "name": "LARK-88", "signature": "One-click Pay Now button idempotency", … },
  "external_links": [ { "status": "In Progress", "priority": "P0", "epic": "Checkout v2", … } ],
  "linked_features": [ { "name": "Express Checkout", … } ],
  "linked_symbols": [ { "file": "api/orders.ts", "symbols": [ { "name": "saveOrderRecord", "line": 2, "kind": "function" } ] } ]
}
```

The Cartographer links a ticket to code in two ways. It reads ticket IDs in commit messages and matches the lines that the commit changed. It also reads comments such as `// @ticket LARK-88`, which belong to the symbol below them. The sample app has one above `saveOrderRecord`.

For GitHub issues, use the GitHub CLI that you already have:

```sh
the-cartographer sync-tickets --provider github
```

You can also use Jira, Linear, Notion or CSV exports. See [Tickets](configuration.md#tickets).

**Ask your agent:**

```text
Use ticket_context for LARK-88.
Summarise the goal, show me the linked code, and suggest a plan.
```

---

## 5. Block a dependency that you do not allow

**When to use it.** Your team has a rule such as "screens never write to the database", and you want CI to enforce it.

Write the rule in `.cartographer/policy.yaml`:

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
min_e2e_coverage: 0.8
```

Now suppose that someone adds this file:

```ts
// web/SaveDraft.tsx
export async function saveDraft(order: { id: string }) {
  return db.query("INSERT INTO orders (id) VALUES ($1)", [order.id]);
}
```

Index the change and check it:

```sh
the-cartographer index
the-cartographer check
```

Or ask your agent whether the change follows the rules:

![The agent runs the check, which fails and shows the path](assets/gifs/policy.gif)

The message names the rule and the path: `saveDraft (web/SaveDraft.tsx:1) -> orders (api/orders.ts:4)`. The command exits with code 1, so CI stops.

The rule only follows links that are certain, so a guess cannot block a pull request. If you rename the `web` folder, the rule has nothing left to check, and it fails until you correct it. See [Rules](configuration.md#rules) for both settings.

**Why is `max_depth` 2?** The correct path from the page to the table goes through the route, which takes more steps. A limit of 2 catches the shortcut and lets the correct path pass.

### Run it on every pull request

```yaml
# .github/workflows/cartographer.yml
name: The Cartographer
on: pull_request

jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0
      - name: Install The Cartographer
        run: |
          curl -fsSL https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.sh | sh
          echo "$HOME/.local/bin" >> "$GITHUB_PATH"
      - uses: y-wenbin/the-cartographer/.github/actions/cartographer-check@main
        with:
          base_ref: origin/${{ github.base_ref }}
```

`base_ref` is optional. With it, the action also adds a summary of the pull request to the job page.

---

## 6. Review the structure of a pull request

**When to use it.** The text diff is long, and you want to know what the change does to the architecture.

Get a short summary against a git ref:

```sh
the-cartographer pr-walkthrough --base main --format md
```

```markdown
## The Cartographer PR Architecture Walkthrough (`main` `17eb314` → `a6c05b7`)

- **Compared from**: `17eb314`, where this branch left `main`. Newer commits on `main` (now at `006a784`) are not included.
- **Changed files**: 2
- **Structural edges**: +1 added, −0 removed
- **Cycle delta**: +0 new, −0 resolved
- **Impacted tests**: 1

### 🧪 Recommended Tests to Run
- `testExpressCheckoutE2e` (`tests/checkout.spec.ts:1`)

### 🎨 Impacted Product, UI, Prototypes & Tickets
- **Feature**: Express Checkout
- **UI**: Pay Now
…
```

It compares with the commit where your branch started, so other people's newer work on `main` does not show up as yours. If part of the comparison was not possible, a **Partial analysis** line says what is missing.

To see every link that changed, save a snapshot before you start. Compare with it when you finish:

```sh
git switch main
the-cartographer index --snapshot main
git switch my-branch
the-cartographer index
the-cartographer diff main
```

Snapshots include tables, routes and events, so they show more than the summary. In the Explorer, press <kbd>5</kbd> and choose the snapshot:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-changes-dark.png">
  <img src="assets/images/explorer-changes-light.png" alt="Changes shows that saveDraft now writes to orders">
</picture>

The line **saveDraft writes orders** is easy to miss in a text diff. Here it is one of three lines.

---

## 7. Record a decision where people will find it

**When to use it.** You learn something that the code does not say, and the next person needs it.

Attach the note to the symbol. If several symbols have the same name, use the [full ID](mcp-reference.md#lists-of-symbols):

```sh
the-cartographer annotate saveOrderRecord \
  --kind adr \
  --body "Orders must stay idempotent. Do not remove the order id check."
```

The Cartographer writes the note to `.cartographer/annotations.yaml`. Commit that file. From then on, each `context` answer for this symbol includes the note, so your agent reads it before an edit.

You can also add a note in the Explorer. Select the symbol and open **Notes**.

**When the code changes.** A note stays as you wrote it. If you want to know when it no longer fits, ask your agent to record a fact with [`upsert_concept`](mcp-reference.md#upsert_concept). That needs a line and a commit as proof, and the fact is marked as stale when the code there changes.

---

## 8. Share the map with someone who has no tools

**When to use it.** A colleague, a client or an auditor needs to see the architecture.

```sh
the-cartographer export --html cartographer.html --title "Our architecture"
```

You get one HTML file. It loads nothing from the internet, so it works offline. For a document with diagrams that GitHub can show, use:

```sh
the-cartographer report --out ARCHITECTURE.md
```

**Before you share it.** The file contains symbol names, file paths and links. Check that the reader may see them.

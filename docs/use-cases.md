# Use cases

Each example starts with a real question. The output comes from real runs, with some fields left out (shown as `…`). Examples 2 to 7 use the sample app from the [quickstart](quickstart.md#2-get-the-sample-app). Examples 1 and 8 use the CodeGraph repository.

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
codegraph index
codegraph arch
```

```json
{
  "level": "domains",
  "total_files": 131,
  "total_nodes": 1380,
  "total_edges": 5185,
  "domains": [
    { "name": "packages/explorer-ui", "node_count": 544, "cohesion": 0.99, … },
    { "name": "crates/codegraph-graph", "node_count": 238, "cohesion": 0.76, … },
    …
```

*Cohesion* goes from 0 to 1. A high value means that a domain mostly uses its own code.

Then open the map with `codegraph serve`:

![The map changes between its three layouts](assets/gifs/map.gif)

Read the panel on the right. It shows the most used symbols, any import cycles, and symbols that many others use but no test covers.

**Ask your agent:**

```text
Use CodeGraph to orient yourself in this repository.
List the domains, how they depend on each other, and where you would start reading.
```

---

## 2. Change a function safely

**When to use it.** You want to change shared code and you need to know the cost first.

Ask what the change can affect:

```sh
codegraph impact saveOrderRecord
```

```json
{
  "affected_symbols": [
    { "name": "orders.ts", "location": "api/orders.ts:1", "via_kind": "CONTAINS", … },
    { "name": "registerOrderRoutes", "location": "api/orders.ts:9", "via_kind": "CALLS", … }
  ],
  "tests_to_run": [],
  "affected_ui_elements": [ { "name": "CheckoutPage", … }, { "name": "Pay Now", … } ],
  "affected_features": [ { "name": "Express Checkout", … } ],
  "related_tickets": [ { "id": "ticket::LARK-88", … } ]
}
```

An empty `tests_to_run` is useful news: no test calls this function. Write one before you edit.

Then get the context for the edit:

```sh
codegraph context saveOrderRecord --intent edit --budget 1500
```

The result includes callers, contracts, tables, events, notes and tests. CodeGraph keeps the most important items when the budget is small.

In the Explorer, select a symbol and press <kbd>8</kbd>. The rings show how far a change can travel.

![Impact shows 26 symbols and 8 tests for detect_file_cycles](assets/gifs/impact.gif)

**Ask your agent:**

```text
Before you edit saveOrderRecord, call context_pack and impact_analysis.
Tell me what can break. Then make the change and run the affected tests.
```

---

## 3. Follow a button to the database

**When to use it.** A customer reports a problem on a screen, and you do not know which code runs.

```sh
codegraph trace-ux "Pay Now"
```

| Step | From | To | Link |
| ---: | --- | --- | --- |
| 1 | Pay Now | `handlePay` | `TRIGGERS` |
| 2 | `handlePay` | `POST /api/orders` | `CALLS_ROUTE` |
| 3 | `POST /api/orders` | `registerOrderRoutes` | `HANDLED_BY` |
| 4 | `registerOrderRoutes` | `saveOrderRecord` | `CALLS` |
| 5 | `saveOrderRecord` | `inventory` | `READS_TABLE` |
| 6 | `saveOrderRecord` | `orders` | `WRITES_TABLE` |
| 7 | `saveOrderRecord` | `order.created` | `PUBLISHES_EVENT` |

The answer also lists the linked designs, the feature and the E2E test.

![The Flow view plays each step](assets/gifs/trace-ux.gif)

To see the question from the other side, ask who uses each table:

```sh
codegraph erd
```

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-data-dark.png">
  <img src="assets/images/explorer-data-light.png" alt="The Data view showing writers on the left, tables and events in the centre, and readers on the right">
</picture>

**Good to know.** CodeGraph finds a button by its label, its `data-testid` or its `aria-label`.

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
codegraph sync-tickets --from-file .codegraph/lark_tickets.json --provider lark_bitable
codegraph ticket LARK-88
```

```json
{
  "ticket": { "name": "LARK-88", "signature": "One-click Pay Now button idempotency", … },
  "external_links": [ { "status": "In Progress", "priority": "P0", "epic": "Checkout v2", … } ],
  "linked_features": [ { "name": "Express Checkout", … } ],
  "linked_symbols": [ { "name": "inventory", "kind": "table" } ]
}
```

CodeGraph links a ticket to code in two ways. It reads ticket IDs in commit messages and matches the lines that the commit changed. It also reads comments such as `// @ticket LARK-88`.

The sample app has only the comment, so the list is short. To see more, change `saveOrderRecord` and commit with `LARK-88` in the message. Then run `codegraph index`. The function is now in the list.

For GitHub issues, use the GitHub CLI that you already have:

```sh
codegraph sync-tickets --provider github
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

Write the rule in `.codegraph/policy.yaml`:

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
fail_on_design_drift: true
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
codegraph index
codegraph check
```

Or ask your agent whether the change follows the rules:

![The agent runs the check, which fails and shows the path](assets/gifs/policy.gif)

The message names the rule and the path: `saveDraft (web/SaveDraft.tsx:1) -> orders (api/orders.ts:4)`. The command exits with code 1, so CI stops.

**Why is `max_depth` 2?** The correct path from the page to the table goes through the route, which takes more steps. A limit of 2 catches the shortcut and lets the correct path pass.

### Run it on every pull request

```yaml
# .github/workflows/codegraph.yml
name: CodeGraph
on: pull_request

jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0
      - name: Install CodeGraph
        run: |
          curl -fsSL https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.sh | sh
          echo "$HOME/.local/bin" >> "$GITHUB_PATH"
      - uses: y-wenbin/CodeGraph/.github/actions/codegraph-check@main
        with:
          base_ref: origin/${{ github.base_ref }}
```

`base_ref` is optional. With it, the action also adds a summary of the pull request to the job page.

---

## 6. Review the structure of a pull request

**When to use it.** The text diff is long, and you want to know what the change does to the architecture.

Get a short summary against a git ref:

```sh
codegraph pr-walkthrough --base main --format md
```

```markdown
## CodeGraph PR Architecture Walkthrough (`main` `7eb8eb8` → `044ab42`)

- **Changed files**: 3
- **Cycle delta**: +0 new, −0 resolved
- **Impacted tests**: 1

### 🧪 Recommended Tests to Run
- `testExpressCheckoutE2e` (`tests/checkout.spec.ts:1`)

### 🎨 Impacted Product, UI, Prototypes & Tickets
- **Feature**: Express Checkout
- **UI**: Pay Now
…
```

To see every link that changed, save a snapshot before you start. Compare with it when you finish:

```sh
git switch main
codegraph index --snapshot main
git switch my-branch
codegraph index
codegraph diff main
```

Snapshots include tables, routes and events, so they show more than the summary. In the Explorer, press <kbd>5</kbd> for the same comparison:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-changes-dark.png">
  <img src="assets/images/explorer-changes-light.png" alt="Changes shows that saveDraft now writes to orders">
</picture>

The line **saveDraft writes orders** is easy to miss in a text diff. Here it is one of three lines.

---

## 7. Record a decision where people will find it

**When to use it.** You learn something that the code does not say, and the next person needs it.

Attach the note directly by symbol name (or use the full ID from `codegraph locate saveOrderRecord --limit 1` if multiple files share the same symbol name):

```sh
codegraph annotate saveOrderRecord \
  --kind adr \
  --body "Orders must stay idempotent. Do not remove the order id check."
```

CodeGraph resolves the symbol to its canonical ID and writes the note to `.codegraph/annotations.yaml`. Commit that file. From then on, each `context` answer for this symbol includes the note, so your agent reads it before an edit.

You can also add a note in the Explorer. Select the symbol and open **Notes**.

---

## 8. Share the map with someone who has no tools

**When to use it.** A colleague, a client or an auditor needs to see the architecture.

```sh
codegraph export --html codegraph.html --title "Our architecture"
```

You get one HTML file. It loads nothing from the internet, so it works offline. For a document with diagrams that GitHub can show, use:

```sh
codegraph report --out ARCHITECTURE.md
```

**Before you share it.** The file contains symbol names, file paths and links. Check that the reader may see them.

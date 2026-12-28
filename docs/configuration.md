# Configuration

The Cartographer works without any configuration. Add these files when you want more from it. They are all in the `.cartographer` folder of your repository. If you have a `.codegraph` folder from before the [new name](migrating-from-codegraph.md), it is used as it is.

<table>
<tr>
<th width="300" align="left">File</th>
<th width="600" align="left">What it holds</th>
<th width="300" align="center">Commit it?</th>
</tr>
<tr>
<td><code>product.yaml</code></td>
<td>Your <a href="#features">features</a></td>
<td align="center">Yes</td>
</tr>
<tr>
<td><code>policy.yaml</code></td>
<td>Your <a href="#rules">rules</a></td>
<td align="center">Yes</td>
</tr>
<tr>
<td><code>config.yaml</code></td>
<td><a href="#index-settings">Index</a>, <a href="#tickets">ticket</a> and <a href="#designs">design</a> settings</td>
<td align="center">Yes</td>
</tr>
<tr>
<td><code>annotations.yaml</code></td>
<td><a href="#notes-and-facts">Notes</a>. The Cartographer writes this file.</td>
<td align="center">Yes</td>
</tr>
<tr>
<td><code>knowledge.yaml</code></td>
<td><a href="#notes-and-facts">Facts</a> from agents. The Cartographer writes this file.</td>
<td align="center">Yes</td>
</tr>
<tr>
<td><code>tickets.json</code></td>
<td>A ticket export</td>
<td align="center">Your choice</td>
</tr>
<tr>
<td><code>design.json</code></td>
<td>A list of designs</td>
<td align="center">Your choice</td>
</tr>
<tr>
<td><code>scip.json</code></td>
<td>A <a href="#scip-indexes">SCIP index</a></td>
<td align="center">No. It is only right for one version of the code.</td>
</tr>
<tr>
<td><code>graph.db</code>, <code>graph.db.lock</code></td>
<td>The graph, and an empty file that keeps two running copies from writing at the same time</td>
<td align="center">No. The Cartographer tells git to ignore them.</td>
</tr>
</table>

`.cartographerignore` is different: put it at the top of your repository.

If The Cartographer cannot read one of these files, it leaves the file as it is and tells you why. `the-cartographer doctor` lists such files under `project_file_problems`.

When The Cartographer writes `product.yaml`, `knowledge.yaml` or `annotations.yaml`, it changes only the entries that are different. Your comments and the order of the file stay. Only a file with a layout that it cannot edit, such as one written like JSON, is written anew, with your comments at the top.

Changes to `product.yaml`, `knowledge.yaml`, `config.yaml` and `design.json` show up with the next command or question. Run `the-cartographer index` after you change `tickets.diff_hunk_commits`.

## Features

`product.yaml` connects the words that your team uses to the code that you have.

```yaml
version: 1
features:
  - id: checkout-express
    name: Express Checkout
    owner: payments-team
    status: active
    description: One-click checkout from Pay Now button to orders table.
    flags: [express_checkout]
    tickets: [LARK-88]
    designs:
      - name: Checkout Framer Prototype
        provider: framer
        url: https://checkout-demo.framer.website/pay
    specs:
      - title: Checkout RFC-007
        url: docs/rfcs/checkout.md
    selectors:
      paths: ["web/CheckoutPage.tsx", "api/orders.ts"]
      routes: ["POST /api/orders"]
      ui_testids: ["pay-now-btn"]
      symbols: ["CheckoutPage", "saveOrderRecord"]
```

Only `id` and `name` are required. `selectors` tells The Cartographer which code belongs to the feature. Start with one feature and one path. Add more when you need them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-product-dark.png">
  <img src="assets/images/explorer-product-light.png" alt="The Product view showing features, designs, UI parts, code, tests, and tickets">
</picture>

## Rules

`policy.yaml` holds the rules for [`the-cartographer check`](cli-reference.md#check).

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

<table>
<tr>
<th width="400" align="left">Rule</th>
<th width="800" align="left">The check fails when…</th>
</tr>
<tr>
<td><code>forbid_paths</code></td>
<td>code that matches <code>from</code> can reach something that matches <code>to</code> within <code>max_depth</code> steps</td>
</tr>
<tr>
<td><code>max_cycles</code></td>
<td>there are more import cycles than this number</td>
</tr>
<tr>
<td><code>fail_on_design_drift</code></td>
<td>a linked design is newer than its code</td>
</tr>
<tr>
<td><code>min_e2e_coverage</code></td>
<td>the share of features with an E2E test is lower than this number, from 0 to 1</td>
</tr>
</table>

All rules are optional. A key that The Cartographer does not know is an error, so a typo cannot switch a rule off.

A `forbid_paths` rule needs `name`, `from` and `to`. It also accepts:

<table>
<tr>
<th width="250" align="left">Key</th>
<th width="150" align="left">Default</th>
<th width="800" align="left">What it does</th>
</tr>
<tr>
<td><code>max_depth</code></td>
<td>6</td>
<td>How many steps a path can have, from 1 to 12</td>
</tr>
<tr>
<td><code>min_confidence</code></td>
<td>0.90</td>
<td>Ignores links that are <a href="mcp-reference.md#how-certain-is-a-link">less certain</a> than this, from 0 to 1. You can also set it once for all rules, at the top level of the file.</td>
</tr>
<tr>
<td><code>allow_empty</code></td>
<td><code>false</code></td>
<td>Lets the rule pass when <code>from</code> or <code>to</code> matches nothing</td>
</tr>
</table>

With the default `min_confidence`, a guess cannot fail your build. The result counts what it skipped in `low_confidence_edges_ignored`. Lower the number for a stricter check that can also report false paths.

**A rule that checks nothing fails.** If `from` or `to` matches nothing, or `fail_on_design_drift` finds no design with a known date, you get a violation with the category `unevaluated_rule`. A policy file without any rule gives the same, with `no_rules` as the name of the rule. Correct the rule or remove it. For a folder that does not exist yet, set `allow_empty: true`.

`from` and `to` accept:

<table>
<tr>
<th width="300" align="left">Form</th>
<th width="600" align="left">Matches</th>
<th width="300" align="left">Example</th>
</tr>
<tr>
<td>A path, with <code>*</code> or <code>**</code></td>
<td>File paths, IDs and names</td>
<td><code>web/**</code></td>
</tr>
<tr>
<td><code>kind:&lt;kind&gt;</code></td>
<td>All symbols of one kind</td>
<td><code>kind:table</code></td>
</tr>
<tr>
<td><code>domain:&lt;name&gt;</code></td>
<td>All symbols in a domain</td>
<td><code>domain:payments</code></td>
</tr>
</table>

A class or a file that matches also covers the symbols inside it. For a type, that includes methods that are written in another file, as in Go and Rust. A path or a domain only covers what is in its own files.

**If your repository already has cycles**, set `max_cycles` to the current number. The check then stops new ones. Lower the number as you fix the old ones.

## Notes and facts

The Cartographer writes both files, and you can review them like any other change in a pull request.

`annotations.yaml` holds notes from [`the-cartographer annotate`](cli-reference.md#annotate) and from the Explorer. They are free text, and are never marked as out of date.

`knowledge.yaml` holds facts and links that agents recorded, each tied to a piece of code:

```yaml
concepts:
- id: concept::order-idempotency
  kind: concept
  name: Order idempotency
  summary: An order id is written once.
  why: Retries from the payment page sent the same order twice.
  if_broken: Customers are charged twice.
  source: LARK-88
  source_file: api/orders.ts
  line: 4
  verified_commit: 8918b3f
  author: agent
  approved: false
  stale: false
  stale_reason: ''
  updated_at: 1798370025
  anchor:
    symbol: function::api/orders.ts::saveOrderRecord
    start_line: 2
    hash: b324a16761ab2d41143345348cdc84f7a93abeb8329cab2e24d019fc5a224976
```

`anchor` names the symbol and holds a hash of its code. It is used to set `stale` when that code changes or is gone. Moving the symbol within the file, or changing only blank lines, does not count as a change.

## Tickets

`the-cartographer sync-tickets` reads `.cartographer/tickets.json` by default. The simplest format is a list:

```json
[
  {
    "id": "SHOP-12",
    "title": "Show the total before payment",
    "status": "Todo",
    "priority": "P1",
    "url": "https://example.com/SHOP-12",
    "linked_features": ["checkout-express"]
  }
]
```

Only `id` is required. You can also use `epic` and `acceptance_criteria`.

### Use an export from your tracker

If the export has different field names, map them in `config.yaml`:

```yaml
tickets:
  field_mappings:
    lark_bitable:
      id: "fields.Ticket ID"
      title: "fields.Title"
      status: "fields.Status"
      priority: "fields.Priority"
      epic: "fields.Epic"
      url: "fields.Link.link"
      acceptance_criteria: "fields.Acceptance Criteria"
      linked_features: "fields.Features"
```

Then use the name of the mapping as the provider:

```sh
the-cartographer sync-tickets --from-file .cartographer/lark_tickets.json --provider lark_bitable
```

### Use a command

If you have a script that prints tickets as JSON, The Cartographer can run it:

```sh
the-cartographer repos trust
the-cartographer sync-tickets --provider-cmd "./scripts/tickets.sh"
```

Run `repos trust` only for a repository whose scripts you have read.

### Link tickets to code

The Cartographer finds ticket IDs in your commit messages and in comments:

```ts
// @ticket LARK-88 ensure idempotent order persistence
```

It reads the last 200 commits for this. To change that number, set `tickets.diff_hunk_commits` in `config.yaml`.

## Designs

The Cartographer finds designs without any setup when you do one of these:

- put a Figma or Framer address in a comment or in your code
- use Figma Code Connect files (`*.figma.tsx`)
- keep HTML prototypes in `prototypes`, `designs` or `mockups`

A new or changed prototype shows up with the next command or question.

To change the folders or add a different tool, use `config.yaml`:

```yaml
designs:
  prototype_dirs: ["prototypes"]
  custom_url_patterns:
    - provider: framer
      host_contains: "framer."
```

To load a list of designs yourself, write `.cartographer/design.json`:

```json
{
  "prototypes": [
    {
      "id": "checkout-v2",
      "provider": "penpot",
      "name": "Checkout v2",
      "kind": "prototype",
      "url": "https://design.example.com/checkout-v2",
      "last_modified_ts": 1798000000,
      "linked_symbols": ["CheckoutPage"]
    }
  ]
}
```

Then run `the-cartographer sync-design`. `last_modified_ts` is a Unix time in seconds. `design-drift` uses it to find code that is older than its design.

## Index settings

```yaml
index:
  max_file_bytes: 1048576
```

The Cartographer skips files that are larger than this. The default is 1 MB.

To skip files that git does not ignore, create `.cartographerignore` at the top of your repository. It uses the same format as `.gitignore`, and also applies to prototypes:

```gitignore
legacy/
**/*.generated.ts
```

## SCIP indexes

A SCIP index comes from a compiler or a language server. With one, The Cartographer can replace guesses with confirmed links (`COMPILER_VERIFIED`). Convert the index to JSON and save it as `.cartographer/scip.json`, where it is found without further settings. Or name the file:

```sh
the-cartographer index --scip index.scip.json
```

The index is only right for the code that it was made from. When a file changes later, The Cartographer skips that file's part of the index and counts it in `documents_skipped`, in the result of `the-cartographer index`. Create the index again to confirm the links in those files.

`the-cartographer capabilities` lists the SCIP indexers on your computer.

## Keep your repository clean

Use the central store to keep the database out of your repository:

```sh
the-cartographer --central-store index
```

The database then goes to `~/.cartographer/repos/<repo_id>/graph.db`. Set `CARTOGRAPHER_STORAGE=central` to make this your default. Notes and facts still go to `.cartographer` in your repository, because your team shares them.

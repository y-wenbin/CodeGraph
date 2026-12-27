# Configuration

CodeGraph works without any configuration. Add these files when you want more from it. They are all in the `.codegraph` folder of your repository.

| File | What it holds | Commit it? |
| --- | --- | :---: |
| `product.yaml` | Your [features](#features) | Yes |
| `policy.yaml` | Your [rules](#rules) | Yes |
| `config.yaml` | [Index](#index-settings), [ticket](#tickets) and [design](#designs) settings | Yes |
| `annotations.yaml` | Notes. CodeGraph writes this file. | Yes |
| `knowledge.yaml` | Facts from agents. CodeGraph writes this file. | Yes |
| `tickets.json` | A ticket export | Your choice |
| `design.json` | A list of designs | Your choice |
| `graph.db` | The graph | No. CodeGraph tells git to ignore it. |

`.codegraphignore` is different: put it at the top of your repository.

Changes to `product.yaml`, `knowledge.yaml`, `config.yaml` and `design.json` show up with the next command or question. Run `codegraph index` after you change `tickets.diff_hunk_commits`.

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

Only `id` and `name` are required. `selectors` tells CodeGraph which code belongs to the feature. Start with one feature and one path. Add more when you need them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-product-dark.png">
  <img src="assets/images/explorer-product-light.png" alt="The Product view showing features, designs, UI parts, code, tests, and tickets">
</picture>

## Rules

`policy.yaml` holds the rules for [`codegraph check`](cli-reference.md#check).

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

| Rule | The check fails when… |
| --- | --- |
| `forbid_paths` | code that matches `from` can reach something that matches `to` within `max_depth` steps |
| `max_cycles` | there are more import cycles than this number |
| `fail_on_design_drift` | a linked design is newer than its code |
| `min_e2e_coverage` | the share of features with an E2E test is lower than this number, from 0 to 1 |

All rules are optional. `max_depth` goes from 1 to 12, and its default is 6.

`from` and `to` accept:

| Form | Matches | Example |
| --- | --- | --- |
| A path, with `*` or `**` | File paths, IDs and names | `web/**` |
| `kind:<kind>` | All symbols of one kind | `kind:table` |
| `domain:<name>` | All symbols in a domain | `domain:payments` |

**If your repository already has cycles**, set `max_cycles` to the current number. The check then stops new ones. Lower the number as you fix the old ones.

## Tickets

`codegraph sync-tickets` reads `.codegraph/tickets.json` by default. The simplest format is a list:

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
codegraph sync-tickets --from-file .codegraph/lark_tickets.json --provider lark_bitable
```

### Use a command

If you have a script that prints tickets as JSON, CodeGraph can run it:

```sh
codegraph repos trust
codegraph sync-tickets --provider-cmd "./scripts/tickets.sh"
```

Run `repos trust` only for a repository whose scripts you have read.

### Link tickets to code

CodeGraph finds ticket IDs in your commit messages and in comments:

```ts
// @ticket LARK-88 ensure idempotent order persistence
```

It reads the last 200 commits for this. To change that number, set `tickets.diff_hunk_commits` in `config.yaml`.

## Designs

CodeGraph finds designs without any setup when you do one of these:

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

To load a list of designs yourself, write `.codegraph/design.json`:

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

Then run `codegraph sync-design`. `last_modified_ts` is a Unix time in seconds. `design-drift` uses it to find code that is older than its design.

## Index settings

```yaml
index:
  max_file_bytes: 1048576
```

CodeGraph skips files that are larger than this. The default is 1 MB.

To skip files that git does not ignore, create `.codegraphignore` at the top of your repository. It uses the same format as `.gitignore`, and also applies to prototypes:

```gitignore
legacy/
**/*.generated.ts
```

## SCIP indexes

A SCIP index comes from a compiler or a language server. With one, CodeGraph can replace inferred links with verified links. Convert the index to JSON, and then give it to CodeGraph:

```sh
codegraph index --scip index.scip.json
```

`codegraph capabilities` lists the SCIP indexers on your computer.

## Keep your repository clean

Use the central store to keep the database out of your repository:

```sh
codegraph --central-store index
```

The database then goes to `~/.codegraph/repos/<repo_id>/graph.db`. Set `CODEGRAPH_STORAGE=central` to make this your default.

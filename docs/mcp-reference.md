# MCP reference

CodeGraph gives your agent 19 tools, 4 prompts and 4 resources. To connect an agent, read the [quickstart](quickstart.md#6-connect-your-coding-agent).

## Which tool should the agent call?

| Situation | Call |
| --- | --- |
| New repository | `capabilities`, then `arch_map` |
| "Where is…?" | `locate` |
| Before an edit | `context_pack`, then `impact_analysis` |
| A bug in backend code | `trace_flow` |
| A bug on a screen | `trace_ux` |
| Work on a ticket | `ticket_context` |
| After an edit | `graph_diff` |

You can write these steps into your agent instructions:

```text
Before you edit a shared symbol, call context_pack and impact_analysis.
Run the tests in tests_to_run. After the edit, call graph_diff.
```

## Rules for all tools

- **Repository.** Each tool except `list_repos` accepts `repo`. Use a path, a `file://` address, a `repo_id` or a unique project name. Without it, the tool uses the active workspace.
- **Freshness.** Each tool except `list_repos` reads changed files again before it answers.
- **Answer.** Each result has three parts:

```json
{
  "freshness": { "git_head": "7eb8eb8", "dirty_files_reindexed": 0, "files_deleted": 0, "sync_ms": 8 },
  "repo_context": { "repo_id": "…", "repo_name": "shop", "repo_root": "…" },
  "data": { … }
}
```

In the tables below, **bold** parameters are required.

---

## Orient

### `list_repos`

Lists the indexed repositories on this computer and the active one. It has no parameters.

### `capabilities`

Shows the languages and layers that this repository has. An agent should call it first, so that it does not ask for a layer that is not there.

### `arch_map`

Shows domains or modules, the links between them, shared utilities and import cycles.

| Parameter | Type | Default |
| --- | --- | --- |
| `level` | `domains` or `modules` | `domains` |
| `scope` | text | The whole repository |

### `full_graph_overview`

Shows the shape of the whole repository, with its most connected symbols.

| Parameter | Type | Default |
| --- | --- | --- |
| `max_nodes` | integer | 150 |
| `scope` | text | The whole repository |

### `locate`

Finds code, buttons, screens, designs, features, routes, tables and tickets.

| Parameter | Type | Default |
| --- | --- | --- |
| **`query`** | text | |
| `kind` | text ([list of kinds](cli-reference.md#locate)) | All kinds |
| `limit` | integer | 10 |

```json
{ "name": "locate", "arguments": { "query": "Pay Now", "limit": 3 } }
```

---

## Prepare a change

### `context_pack`

Collects the contracts, tests, callers, tables, events, notes and product links of one symbol, within a budget.

| Parameter | Type | Default |
| --- | --- | --- |
| **`target`** | symbol name or ID | |
| `intent` | `edit`, `debug` or `refactor` | `edit` |
| `token_budget` | integer | 2000 |

```json
{ "name": "context_pack", "arguments": { "target": "saveOrderRecord", "intent": "edit", "token_budget": 1500 } }
```

### `impact_analysis`

Shows what a change can affect. The result includes `tests_to_run` and `git_co_change_warnings`. A co-change warning names files that people usually change together with this one.

| Parameter | Type | Default |
| --- | --- | --- |
| **`targets`** | list of names or IDs | |
| `max_depth` | integer | 3 |

```json
{ "name": "impact_analysis", "arguments": { "targets": ["saveOrderRecord"], "max_depth": 3 } }
```

### `graph_diff`

Compares the current graph with a snapshot. Save the snapshot first with `codegraph snapshot <name>`.

| Parameter | Type |
| --- | --- |
| **`base_snapshot`** | text |

---

## Follow the code

### `trace_flow`

Follows the calls from a function, a handler or a route to its tables and events.

| Parameter | Type | Default |
| --- | --- | --- |
| **`entry_point`** | text | |
| `max_depth` | integer | 6 |

### `trace_ux`

Follows a button, a screen or a design to its routes, tables and events.

| Parameter | Type | Default |
| --- | --- | --- |
| **`query`** | text | |
| `max_depth` | integer | 8 |

### `sequence_trace`

Gives the path as an ordered list of messages between layers.

| Parameter | Type | Default |
| --- | --- | --- |
| **`query`** | text | |
| `max_depth` | integer | 8 |

### `data_erd_map`

Lists each table with its readers and writers, and each event with its publishers and subscribers.

---

## Product and design

### `product_map`

Shows features with their designs, screens, tickets and code. The optional `scope` limits the result.

### `ticket_context`

Finds a ticket by ID or by words, and shows the linked code.

| Parameter | Type |
| --- | --- |
| **`query`** | text |

### `design_drift`

Lists designs that are newer than their code, designs without code, and screens without a design.

### `feature_coverage`

Counts the code, screens, designs, tests and tickets for each feature.

---

## Record knowledge

These three tools write files. They are off when the server runs with `--read-only`.

### `annotate`

Adds a note to a symbol or domain and saves it in `.codegraph/annotations.yaml`. Accepts a symbol name, community ID, or full node ID from `locate`.

| Parameter | Type | Default |
| --- | --- | --- |
| **`target_id`** | symbol name or full ID | |
| **`body`** | text | |
| `kind` | text | `note` |
| `author` | text | `agent` |

### `upsert_concept`

Records a fact that the agent learned, in `.codegraph/knowledge.yaml`. The agent must point to the line and the commit that prove it.

| Parameter | Type | Default |
| --- | --- | --- |
| **`name`** | text | |
| **`summary`** | text | |
| **`source_file`** | path | |
| **`line`** | integer from 1 | |
| **`verified_commit`** | git commit | |
| `id` | text | Made from the name |
| `kind` | `concept` or `requirement` | `concept` |
| `rationale` | text | |
| `author` | text | `agent` |

```json
{
  "name": "upsert_concept",
  "arguments": {
    "name": "Order idempotency",
    "summary": "An order id is written once.",
    "source_file": "api/orders.ts",
    "line": 4,
    "verified_commit": "7eb8eb8"
  }
}
```

A new fact has `approved: false`. A person can approve or dismiss it in the **Notes** tab of the Explorer. CodeGraph marks it as stale when the code at that line changes.

### `link_nodes`

Records a link between two symbols, with the same proof.

| Parameter | Type | Default |
| --- | --- | --- |
| **`src_id`** | full ID | |
| **`dst_id`** | full ID | |
| **`source_file`** | path | |
| **`line`** | integer from 1 | |
| **`verified_commit`** | git commit | |
| `kind` | text | `RATIONALE_FOR` |
| `rationale` | text | |
| `author` | text | `agent` |

---

## Prompts

| Prompt | Argument | What it asks the agent to do |
| --- | --- | --- |
| `orient_repo` | `repo` (optional) | Learn the repository before it reads files |
| `safe_edit_plan` | **`target`** | Get the context and the impact before an edit |
| `trace_bug` | **`entry_point`** | Follow the code from an entry point to find a bug |
| `ux_audit` | `query` (optional) | Check screens, designs and E2E tests |

## Resources

| Address | Content |
| --- | --- |
| `codegraph://repos` | The indexed repositories |
| `codegraph://capabilities` | The layers in the active repository |
| `codegraph://arch-map` | The domain map |
| `codegraph://product-map` | The features, designs, screens and tickets |

## Connect over HTTP

Use HTTP when the agent runs in a container, or when several agents share one server.

```sh
codegraph daemon --port 7421
```

Check that it runs:

```sh
curl http://127.0.0.1:7421/mcp/health
```

Call a tool:

```sh
curl -X POST http://127.0.0.1:7421/mcp \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"locate","arguments":{"query":"Pay Now","limit":1}}}'
```

Each agent that sends `initialize` gets its own session, in the `Mcp-Session-Id` header of the answer. It sends that header with every later request, and its project then stays separate from those of other agents. Without a session, as in the example above, pass `repo` to choose a project.

### Which requests are accepted

The server only answers requests that name `localhost` or an IP address as their host, and web pages that come from this computer. A website that you visit cannot use it.

Every web app that runs on this computer can, on any port. See the [security policy](../SECURITY.md#local-http-servers) if you run apps that you do not trust.

If an agent reaches the server under another name, allow that name. This is the case for a container that uses `host.docker.internal`:

```sh
codegraph daemon --port 7421 --allow-host host.docker.internal
```

### Remote access

The server has no login and uses plain HTTP, so keep it on `127.0.0.1`. Nothing leaves your computer that way, and HTTPS would add certificates without more protection.

To reach it from another computer, put something in front that checks who connects and encrypts the traffic. The simplest is an SSH tunnel, which needs no other settings:

```sh
ssh -N -L 7421:127.0.0.1:7421 you@your-server
```

A VPN such as Tailscale, or a reverse proxy such as Caddy with HTTPS and a login, also works. Give the name that agents connect to with `--allow-host graph.example.com`.

> [!WARNING]
> With `--host 0.0.0.0`, everyone on the network can read your code. Add `--read-only` for agents that should not write.

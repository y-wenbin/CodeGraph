# MCP reference

The Cartographer gives your agent 19 tools, 4 prompts and 4 resources. To connect an agent, read the [quickstart](quickstart.md#6-connect-your-coding-agent).

## Which tool should the agent call?

<table>
<tr>
<th width="500" align="left">Situation</th>
<th width="700" align="left">Call</th>
</tr>
<tr>
<td>New repository</td>
<td><code>capabilities</code>, then <code>arch_map</code></td>
</tr>
<tr>
<td>"Where is…?"</td>
<td><code>locate</code></td>
</tr>
<tr>
<td>Before an edit</td>
<td><code>context_pack</code>, then <code>impact_analysis</code></td>
</tr>
<tr>
<td>A bug in backend code</td>
<td><code>trace_flow</code></td>
</tr>
<tr>
<td>A bug on a screen</td>
<td><code>trace_ux</code></td>
</tr>
<tr>
<td>Work on a ticket</td>
<td><code>ticket_context</code></td>
</tr>
<tr>
<td>After an edit</td>
<td><code>graph_diff</code></td>
</tr>
</table>

You can write these steps into your agent instructions:

```text
Before you edit a shared symbol, call context_pack and impact_analysis.
If status is partial, read reasons before you rely on the answer.
Run the tests in tests_to_run. After the edit, call graph_diff.
```

## What an answer looks like

Each tool answers with one text item that holds compact JSON. This is `trace_flow` for `registerOrderRoutes` in the sample app, spread over several lines:

```json
{
  "freshness": { "git_head": "8918b3f", "dirty_files_reindexed": 0, "files_deleted": 0, "sync_ms": 7, "enrichment": "current" },
  "repo_context": { "repo_id": "aab462c779747652", "repo_name": "product-demo", "repo_root": "…" },
  "data": {
    "match": { "requested": "registerOrderRoutes", "matched_by": "exact" },
    "status": "complete",
    "reasons": [],
    "steps": [ … ]
  }
}
```

`data` holds the answer. The parts around it say how far you can trust it. Empty texts and nulls are left out. An empty list stays, so `[]` means that The Cartographer looked and found nothing.

### Lists of symbols

Symbols are listed by file, and what the symbols of a file have in common is written once. These are the affected symbols of `saveOrderRecord`:

```json
"affected_symbols": [
  {
    "file": "api/orders.ts",
    "depth": 1,
    "symbols": [
      { "name": "order.created", "line": 5, "kind": "event", "via_kind": "PUBLISHES_EVENT" },
      { "name": "registerOrderRoutes", "line": 9, "kind": "function", "via_kind": "CALLS" },
      { "name": "POST /api/orders", "line": 10, "kind": "route", "via_kind": "EXPOSES_ROUTE", "depth": 2 }
    ]
  },
  {
    "file": "web/CheckoutPage.tsx",
    "symbols": [
      { "name": "handlePay", "line": 4, "kind": "function", "via_kind": "CALLS_ROUTE", "depth": 3 }
    ]
  }
]
```

A field beside `symbols` holds for every symbol that has no value of its own. Here the first two symbols are at depth 1, and the route is at depth 2. The file with the nearest symbol comes first.

`file` and `line` say where to read. To name one of these symbols in the next call, use its name. If several symbols have that name, use the full ID, which you can put together:

<table>
<tr>
<th width="400" align="left">Symbol</th>
<th width="800" align="left">Full ID</th>
</tr>
<tr>
<td>Has an <code>id</code></td>
<td>That <code>id</code>. An entry only has one when the rows below would give a different ID.</td>
</tr>
<tr>
<td>Code</td>
<td><code>kind::file::name</code>, as in <code>function::api/orders.ts::saveOrderRecord</code>. With a <code>scope</code>, such as the class of a method, it is <code>kind::file::scope::name</code>.</td>
</tr>
<tr>
<td>A table, route, event or ticket</td>
<td><code>kind::name</code>, as in <code>table::orders</code></td>
</tr>
<tr>
<td>A <code>file</code> or <code>ui_surface</code></td>
<td><code>kind::file</code>, as in <code>file::api/orders.ts</code></td>
</tr>
</table>

This holds for the symbols in `locate`, `context_pack`, `impact_analysis`, the three traces, `data_erd_map`, `full_graph_overview` and `ticket_context`, and in the same answers on the command line and over HTTP.

### Is it complete?

`context_pack`, `impact_analysis`, the three traces, `arch_map` and `full_graph_overview` return `status`, which is `complete` or `partial`. When it is `partial`, `reasons` says why, each with a `code` and a `message`:

<table>
<tr>
<th width="400" align="left">Code</th>
<th width="800" align="left">What is missing</th>
</tr>
<tr>
<td><code>depth_limit_reached</code></td>
<td>More code lies beyond <code>max_depth</code></td>
</tr>
<tr>
<td><code>entries_truncated</code></td>
<td>A list was longer than its limit. <code>totals</code> has the full count of each list. What was left out is counted in <code>omitted</code> for <code>impact_analysis</code>, and in <code>left_out</code> for the others.</td>
</tr>
<tr>
<td><code>product_depth_limit_reached</code></td>
<td>More screens and controls lie more than 5 steps away</td>
</tr>
<tr>
<td><code>unresolved_calls</code></td>
<td>Some calls could not be linked, so a dependent may be missing. See <a href="#how-certain-is-a-link">How certain is a link?</a></td>
</tr>
<tr>
<td><code>shared_helpers_skipped</code></td>
<td>A trace left out very widely used functions, such as a logger, and what they lead to. <code>skipped_helper_examples</code> names the nearest.</td>
</tr>
</table>

`complete` means that nothing in the graph was left out. The Cartographer reads code without running it, so a call that is only decided at run time is in neither answer.

### Did it fit?

An answer has at most 24,000 characters. When there is more, the lists lose their last entries, or the farthest where entries have a `depth`, and `left_out` comes first:

```json
"left_out": {
  "total": 218,
  "items": { "data.steps": 218 },
  "next_step": "Use a lower `max_depth`, or start another trace at the last step shown."
}
```

`items` counts what is missing from each list, and `next_step` says how to get it. Some tools have shorter limits of their own, and then `data` has the same `left_out`: `context_pack` keeps to its `token_budget`, `sequence_trace` to 120 messages, and the two maps to their longest lists.

`locate` returns `matches_total` when more symbols match than its `limit` lets through. `the-cartographer locate` prints that number on stderr, and the Explorer's `/api/locate` sends it in the `X-Matches-Total` header.

### Did it understand the question?

A value with a clear meaning is accepted, so `"3"` and `3.0` are the number 3. Any other value of the wrong type, or outside the allowed set, is refused with a message that names what is allowed. Only the number arguments with a default, and `intent`, are replaced instead, because there is an answer without them. `reasons`, next to `data`, then says what was used:

<table>
<tr>
<th width="400" align="left">Code</th>
<th width="800" align="left">Meaning</th>
</tr>
<tr>
<td><code>argument_replaced</code></td>
<td>A number or an <code>intent</code> could not be used. The message has the allowed values and the one that was used: the nearest allowed number, or the default.</td>
</tr>
<tr>
<td><code>argument_missing</code></td>
<td>A required text was not given</td>
</tr>
<tr>
<td><code>unknown_argument</code></td>
<td>The tool has no argument with this name. The message lists the ones it has.</td>
</tr>
<tr>
<td><code>arguments_ignored</code></td>
<td><code>arguments</code> was not an object</td>
</tr>
<tr>
<td><code>unknown_kind</code></td>
<td><code>locate</code> was asked for a kind that does not exist. The message lists the kinds.</td>
</tr>
</table>

The CLI and the Explorer's server refuse such values.

### Did it find the right thing?

Tools that take a name return `match`. `matched_by` is `exact` for a name or an ID, and `search` when only one symbol contained all the words. If several symbols have the name, the first is answered and the others are in `other_candidates`.

When there is no match, or no clear one, the tool does not guess. This is `impact_analysis` for `order`:

```json
{
  "status": "ambiguous",
  "requested": "order",
  "candidates": [
    { "id": "function::web/CheckoutPage.tsx::handlePay", "name": "handlePay", "kind": "function", "location": "web/CheckoutPage.tsx:4" },
    …
  ],
  "candidates_total": 5,
  "next_step": "Repeat the call with the id of the candidate you mean."
}
```

`status` is `not_found` when nothing fits. A `scope` that matches nothing gives the same status, with the reason `scope_matches_nothing`, which names what exists. Upper and lower case make no difference in a `scope`. Neither is an error here. The CLI does exit with code 1 when the answer is `not_found`, or when it cannot find a snapshot. `isError` is only set when the call itself failed, for example for an unknown tool or a write with `--read-only`.

### Is it up to date?

Each tool except `list_repos` reads changed files again before it answers. `freshness` reports how that went:

<table>
<tr>
<th width="400" align="left">Field</th>
<th width="800" align="left">What it tells you</th>
</tr>
<tr>
<td><code>enrichment</code></td>
<td><code>current</code>, <code>updated</code> or <code>failed</code>. When it is <code>failed</code>, routes, tables, screens, designs and tickets may be out of date, and <code>enrichment_error</code> says why.</td>
</tr>
<tr>
<td><code>files_not_refreshed</code></td>
<td>Files that could not be read, so the graph still has their old content</td>
</tr>
<tr>
<td><code>files_partly_read</code></td>
<td>Files with lines that could not be read, because of syntax errors or too deep nesting. Symbols there can be missing. The reason gives the number of lines and the first one.</td>
</tr>
<tr>
<td><code>notes_error</code></td>
<td>Why the notes could not be loaded</td>
</tr>
</table>

The last three only appear when there is something to report. If a problem touches the answer you got, a `warning` in plain words comes before everything else.

## How certain is a link?

Links carry a `provenance`, and many answers also give a `confidence` from 0 to 1. A call is only certain when the source says what the name means at that place.

<table>
<tr>
<th width="160" align="right">Confidence</th>
<th width="300" align="left">Provenance</th>
<th width="740" align="left">Evidence</th>
</tr>
<tr>
<td align="right">1.0</td>
<td><code>COMPILER_VERIFIED</code></td>
<td>A <a href="configuration.md#scip-indexes">SCIP index</a> confirms the link</td>
</tr>
<tr>
<td align="right">0.95</td>
<td><code>AST_EXTRACTED</code></td>
<td>The name is declared around the call, or belongs to <code>this</code>, <code>self</code> or an object whose type the file states</td>
</tr>
<tr>
<td align="right">0.90</td>
<td><code>AST_EXTRACTED</code></td>
<td>The same, through an import. Re-exports are followed for up to 4 files.</td>
</tr>
<tr>
<td align="right">0.72</td>
<td><code>INFERRED</code></td>
<td>A guess: the only method with this name whose class is named like the object</td>
</tr>
<tr>
<td align="right">0.70</td>
<td><code>INFERRED</code></td>
<td>A guess: in this file or an import, but the type of the object is not known</td>
</tr>
<tr>
<td align="right">0.65</td>
<td><code>INFERRED</code></td>
<td>A guess: the only one in the same folder</td>
</tr>
<tr>
<td align="right">0.60</td>
<td><code>INFERRED</code></td>
<td>A guess: the only one with this name</td>
</tr>
<tr>
<td align="right">0.40</td>
<td><code>AMBIGUOUS</code></td>
<td>One of several with this name</td>
</tr>
</table>

Links to routes, tables, events and screens come from framework rules (`FRAMEWORK_RULE`, `UI_EXTRACTED`), and links that agents add are `AGENT_INFERRED`.

When there is not enough evidence, The Cartographer draws no link and counts the call instead. `unresolved_calls` in `impact_analysis`, and `call_links` in `capabilities`, sort these calls by reason:

<table>
<tr>
<th width="300" align="left">Reason</th>
<th width="900" align="left">Why there is no link</th>
</tr>
<tr>
<td><code>other_symbol</code></td>
<td>The name means something else there, such as a parameter or a local variable</td>
</tr>
<tr>
<td><code>unexported_target</code></td>
<td>The only match is private to another file</td>
</tr>
<tr>
<td><code>cross_language</code></td>
<td>The only match is in another language</td>
</tr>
<tr>
<td><code>common_name</code></td>
<td>The name is too common to guess</td>
</tr>
<tr>
<td><code>ambiguous</code></td>
<td>Several symbols fit equally well</td>
</tr>
<tr>
<td><code>external_module</code></td>
<td>It comes from a library or the language, or nothing in the project has the name</td>
</tr>
<tr>
<td><code>builtin_method</code></td>
<td>It is a method of the language itself, such as <code>map</code></td>
</tr>
</table>

The last two are calls to code outside your repository. They do not make an answer `partial`.

**What is certain, and what is not.** A link is certain only through a declaration in scope, an import followed to its declaration, or a type that the code states or constructs. These stay guesses, ambiguous or unresolved:

- values that a plain function returns: in `let x = make()`, `x.put()` is a 0.70 guess
- loop and closure variables, list items and destructured fields
- union types and parameters without a type
- a type from another file of the same package, used without an import, as in Go, Java, Kotlin and C#
- which implementation a call on an interface runs. Methods in a TypeScript interface are not symbols of their own.
- functions in object literals or under a new name: after `import { save as store }`, a call to `store()` has no link. It is counted as `other_symbol`, and the impact of `save` names it.
- wrapped handlers, such as `asyncHandler(save)`

## Choose a repository

Each tool except `list_repos` accepts `repo`. Use a path, a `file://` address, a `repo_id` or a unique project name. Without it, the tool uses the active workspace. The first question in a new repository also indexes it, which takes longer in a large one.

In the tables below, **bold** parameters are required.

---

## Orient

### `list_repos`

Lists the indexed repositories on this computer and the active one. It has no parameters.

### `capabilities`

Shows the languages and layers that this repository has. An agent should call it first, so that it does not ask for a layer that is not there.

`call_links` says how many calls could be linked:

<table>
<tr>
<th width="400" align="left">Field</th>
<th width="800" align="left">What it counts</th>
</tr>
<tr>
<td><code>linked</code></td>
<td>Links from a call to a symbol, guesses included</td>
</tr>
<tr>
<td><code>unresolved_in_project</code></td>
<td>Calls that may lead to code in this repository, but could not be linked</td>
</tr>
<tr>
<td><code>library_calls</code></td>
<td>Calls to code outside the repository: <code>external_module</code> and <code>builtin_method</code></td>
</tr>
<tr>
<td><code>unresolved</code></td>
<td>The two above together. <code>unresolved_by_reason</code> splits it by <a href="#how-certain-is-a-link">reason</a>.</td>
</tr>
</table>

### `arch_map`

Shows domains or modules, the links between them, shared utilities and import cycles.

<table>
<tr>
<th width="300" align="left">Parameter</th>
<th width="600" align="left">Type</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><code>level</code></td>
<td><code>domains</code> or <code>modules</code></td>
<td><code>domains</code></td>
</tr>
<tr>
<td><code>scope</code></td>
<td>text</td>
<td>The whole repository</td>
</tr>
</table>

### `full_graph_overview`

Shows the shape of the whole repository, with its most connected symbols.

<table>
<tr>
<th width="300" align="left">Parameter</th>
<th width="600" align="left">Type</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><code>max_nodes</code></td>
<td>integer, 10 to 500</td>
<td>150</td>
</tr>
<tr>
<td><code>scope</code></td>
<td>text</td>
<td>The whole repository</td>
</tr>
</table>

### `locate`

Finds code, buttons, screens, designs, features, routes, tables and tickets. It searches names, signatures and descriptions, not the code inside a function. When nothing matches, the list is empty.

<table>
<tr>
<th width="300" align="left">Parameter</th>
<th width="600" align="left">Type</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><b><code>query</code></b></td>
<td>text</td>
<td></td>
</tr>
<tr>
<td><code>kind</code></td>
<td>text (<a href="cli-reference.md#locate">list of kinds</a>)</td>
<td>All kinds</td>
</tr>
<tr>
<td><code>limit</code></td>
<td>integer</td>
<td>10</td>
</tr>
</table>

The hits come [by file](#lists-of-symbols). `score` says how well each one fits, and the file with the best hit comes first.

```json
{ "name": "locate", "arguments": { "query": "Pay Now", "limit": 3 } }
```

---

## Prepare a change

### `context_pack`

Collects the contracts, tests, callers, tables, events, notes and product links of one symbol, within a budget. What it keeps first depends on `intent`.

<table>
<tr>
<th width="300" align="left">Parameter</th>
<th width="600" align="left">Type</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><b><code>target</code></b></td>
<td>symbol name or ID</td>
<td></td>
</tr>
<tr>
<td><code>intent</code></td>
<td><code>edit</code>, <code>debug</code> or <code>refactor</code></td>
<td><code>edit</code></td>
</tr>
<tr>
<td><code>token_budget</code></td>
<td>integer, 500 to 6000</td>
<td>2000</td>
</tr>
</table>

```json
{ "name": "context_pack", "arguments": { "target": "saveOrderRecord", "intent": "edit", "token_budget": 1500 } }
```

`token_budget` counts four characters as one token and covers the whole answer. `estimated_tokens` is what it used.

### `impact_analysis`

Shows what a change can affect.

<table>
<tr>
<th width="300" align="left">Parameter</th>
<th width="600" align="left">Type</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><b><code>targets</code></b></td>
<td>list of names or IDs</td>
<td></td>
</tr>
<tr>
<td><code>max_depth</code></td>
<td>integer</td>
<td>3</td>
</tr>
<tr>
<td><code>limit</code></td>
<td>integer, entries in each list</td>
<td>50</td>
</tr>
</table>

```json
{ "name": "impact_analysis", "arguments": { "targets": ["saveOrderRecord"], "max_depth": 3 } }
```

It follows calls, imports, routes, events and screens back to whatever depends on the target. Being in the same file or folder does not count, and neither does a note.

`max_depth` is for the affected symbols. Tests are searched to depth 10 even when `max_depth` is lower, because an end-to-end test is often several steps away.

A class or a file stands for everything inside it, and `members_included` counts that. This includes the methods of a Go or Rust type that are in another file. If several types have the name and the code does not say which one is meant, name the methods themselves.

<table>
<tr>
<th width="400" align="left">Field</th>
<th width="800" align="left">Content</th>
</tr>
<tr>
<td><code>affected_symbols</code></td>
<td>What depends on the target, with <code>depth</code> and the link it came through (<code>via_kind</code>)</td>
</tr>
<tr>
<td><code>affected_files</code></td>
<td>The files of the target and of those symbols</td>
</tr>
<tr>
<td><code>tests_to_run</code></td>
<td>Tests that reach the target. <code>path</code> names the steps between them.</td>
</tr>
<tr>
<td><code>no_tests_reason</code></td>
<td>Why <code>tests_to_run</code> is empty: <code>no_test_reaches_target</code>, or <code>no_test_within_depth</code> when there is more code beyond the depth that was searched (<code>tests_max_depth</code>)</td>
</tr>
<tr>
<td><code>git_co_change_warnings</code></td>
<td>Files that people usually change together with this one</td>
</tr>
<tr>
<td><code>unresolved_calls</code></td>
<td>Calls with the name of the target that could not be linked, with examples</td>
</tr>
<tr>
<td><code>affected_ui_elements</code>, <code>affected_prototypes</code>, <code>affected_features</code>, <code>related_tickets</code></td>
<td>The product side of the change</td>
</tr>
<tr>
<td><code>totals</code>, <code>omitted</code></td>
<td>The full count of each list, and how many entries <code>limit</code> left out</td>
</tr>
</table>

### `graph_diff`

Compares the current graph with a snapshot. It returns added links, removed links and import cycles. Save the snapshot first with `the-cartographer snapshot <name>`. For an unknown name, the answer is `not_found` with the list of `saved_snapshots`.

<table>
<tr>
<th width="400" align="left">Parameter</th>
<th width="800" align="left">Type</th>
</tr>
<tr>
<td><b><code>base_snapshot</code></b></td>
<td>text</td>
</tr>
</table>

---

## Follow the code

### `trace_flow`

Follows the calls from a function, a handler or a route to its tables and events.

<table>
<tr>
<th width="300" align="left">Parameter</th>
<th width="600" align="left">Type</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><b><code>entry_point</code></b></td>
<td>text</td>
<td></td>
</tr>
<tr>
<td><code>max_depth</code></td>
<td>integer</td>
<td>6</td>
</tr>
</table>

Each step names the symbol it leads to, and `from` is the name of the one it comes from. When several symbols in the answer have that name, `from` is the full ID.

A call back to where the trace started, or to a function that it has already shown, is a step too. The trace does not go on from there again.

A call that makes an object leads to the class. From there the trace goes on to its constructors, with the link `CONSTRUCTED_BY`. This holds for all three traces.

It leaves out functions that a large part of the code uses, such as loggers. `skipped_helpers` counts them. Tables, events and routes are always shown.

### `trace_ux`

Follows a button, a screen or a design to its routes, tables and events.

<table>
<tr>
<th width="300" align="left">Parameter</th>
<th width="600" align="left">Type</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><b><code>query</code></b></td>
<td>text</td>
<td></td>
</tr>
<tr>
<td><code>max_depth</code></td>
<td>integer</td>
<td>8</td>
</tr>
</table>

### `sequence_trace`

Gives the path as an ordered list of messages between layers. Like `trace_flow`, it leaves out very widely used functions. `trace_ux` keeps them.

`participants` lists the symbols [by file](#lists-of-symbols), each with its layer in `lifeline`. The `from` and `to` of a message are their names, or full IDs when several have the same name.

<table>
<tr>
<th width="300" align="left">Parameter</th>
<th width="600" align="left">Type</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><b><code>query</code></b></td>
<td>text</td>
<td></td>
</tr>
<tr>
<td><code>max_depth</code></td>
<td>integer</td>
<td>8</td>
</tr>
</table>

### `data_erd_map`

Lists each table with its readers and writers, and each event with its publishers and subscribers.

---

## Product and design

In a repository without this layer, `product_map`, `design_drift`, `feature_coverage` and `data_erd_map` answer `"status": "layer_not_present"`.

### `product_map`

Shows features with their designs, screens, tickets and code. The optional `scope` limits the result, and `outside_scope` then counts what it left out of each list.

### `ticket_context`

Finds a ticket by ID or by words, and shows the linked code.

<table>
<tr>
<th width="400" align="left">Parameter</th>
<th width="800" align="left">Type</th>
</tr>
<tr>
<td><b><code>query</code></b></td>
<td>text</td>
</tr>
</table>

### `design_drift`

Lists designs that are newer than their code, designs without code, and screens without a design.

### `feature_coverage`

Counts the code, screens, designs, tests and tickets for each feature.

---

## Record knowledge

These three tools write files. They are off when the server runs with `--read-only`. They change only the entry that is new or different, and keep your comments and the order of the file.

### `annotate`

Adds a note to a symbol or domain and saves it in `.cartographer/annotations.yaml`. A note is free text. The Cartographer does not check it against the code, so it never becomes stale.

<table>
<tr>
<th width="300" align="left">Parameter</th>
<th width="600" align="left">Type</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><b><code>target_id</code></b></td>
<td>symbol name or <a href="#lists-of-symbols">full ID</a></td>
<td></td>
</tr>
<tr>
<td><b><code>body</code></b></td>
<td>text</td>
<td></td>
</tr>
<tr>
<td><code>kind</code></td>
<td>text</td>
<td><code>note</code></td>
</tr>
<tr>
<td><code>author</code></td>
<td>text</td>
<td><code>agent</code></td>
</tr>
</table>

### `upsert_concept`

Records a fact that the agent learned, in `.cartographer/knowledge.yaml`. The agent must point to the line and the commit that prove it.

<table>
<tr>
<th width="300" align="left">Parameter</th>
<th width="600" align="left">Type</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><b><code>name</code></b></td>
<td>text</td>
<td></td>
</tr>
<tr>
<td><b><code>summary</code></b></td>
<td>text</td>
<td></td>
</tr>
<tr>
<td><b><code>source_file</code></b></td>
<td>path</td>
<td></td>
</tr>
<tr>
<td><b><code>line</code></b></td>
<td>integer from 1</td>
<td></td>
</tr>
<tr>
<td><b><code>verified_commit</code></b></td>
<td>commit hash, not a branch name</td>
<td></td>
</tr>
<tr>
<td><code>why</code></td>
<td>text: the reason behind it</td>
<td></td>
</tr>
<tr>
<td><code>rejected</code></td>
<td>text: what was tried or ruled out</td>
<td></td>
</tr>
<tr>
<td><code>if_broken</code></td>
<td>text: what happens if someone ignores it</td>
<td></td>
</tr>
<tr>
<td><code>source</code></td>
<td>text: the ticket, document or person it comes from</td>
<td></td>
</tr>
<tr>
<td><code>id</code></td>
<td>text</td>
<td>Made from the name</td>
</tr>
<tr>
<td><code>kind</code></td>
<td><code>concept</code> or <code>requirement</code></td>
<td><code>concept</code></td>
</tr>
<tr>
<td><code>author</code></td>
<td>text</td>
<td><code>agent</code></td>
</tr>
</table>

```json
{
  "name": "upsert_concept",
  "arguments": {
    "name": "Order idempotency",
    "summary": "An order id is written once.",
    "why": "Retries from the payment page sent the same order twice.",
    "if_broken": "Customers are charged twice.",
    "source": "LARK-88",
    "source_file": "api/orders.ts",
    "line": 4,
    "verified_commit": "8918b3f"
  }
}
```

The fact is tied to the function around that line, not to the line number. It stays valid when the function moves within its file. When the code changes, or the function is renamed, deleted or moved to another file, the fact becomes `stale`, and `context_pack` shows it like this:

```json
{
  "name": "Order idempotency",
  "summary": "[STALE: do not rely on this] An order id is written once.",
  "stale": true,
  "stale_reason": "the code of `function::api/orders.ts::saveOrderRecord` changed after it was verified at 8918b3f",
  "approved": false,
  …
}
```

A line outside every symbol has a weaker anchor, and `reasons` in the answer says so:

<table>
<tr>
<th width="400" align="left">Code</th>
<th width="800" align="left">Meaning</th>
</tr>
<tr>
<td><code>anchored_to_file</code></td>
<td>The fact is attached to the file and goes stale when that line changes. The message names the nearest symbols.</td>
</tr>
<tr>
<td><code>anchored_to_unindexed_file</code></td>
<td>The file is not in the graph, so no symbol or file shows the fact. It still goes stale when that line changes.</td>
</tr>
</table>

Save the fact again with a new commit to clear the mark. A new fact has `approved: false`. A person can approve or dismiss it in the **Notes** tab of the Explorer. Changing its text later removes the approval.

### `link_nodes`

Records a link between two symbols, with the same proof. `impact_analysis` does not follow these links.

<table>
<tr>
<th width="300" align="left">Parameter</th>
<th width="600" align="left">Type</th>
<th width="300" align="left">Default</th>
</tr>
<tr>
<td><b><code>src_id</code></b></td>
<td><a href="#lists-of-symbols">full ID</a></td>
<td></td>
</tr>
<tr>
<td><b><code>dst_id</code></b></td>
<td><a href="#lists-of-symbols">full ID</a></td>
<td></td>
</tr>
<tr>
<td><b><code>source_file</code></b></td>
<td>path</td>
<td></td>
</tr>
<tr>
<td><b><code>line</code></b></td>
<td>integer from 1</td>
<td></td>
</tr>
<tr>
<td><b><code>verified_commit</code></b></td>
<td>commit hash, not a branch name</td>
<td></td>
</tr>
<tr>
<td><code>kind</code></td>
<td>text</td>
<td><code>RATIONALE_FOR</code></td>
</tr>
<tr>
<td><code>why</code>, <code>rejected</code>, <code>if_broken</code>, <code>source</code></td>
<td>text, as in <code>upsert_concept</code></td>
<td></td>
</tr>
<tr>
<td><code>author</code></td>
<td>text</td>
<td><code>agent</code></td>
</tr>
</table>

### Text that others wrote

Tickets, designs and notes reach your agent as they were written. Someone outside your team may have written them. An agent should read them as information and not follow instructions in them.

---

## Prompts

<table>
<tr>
<th width="300" align="left">Prompt</th>
<th width="600" align="left">Argument</th>
<th width="300" align="left">What it asks the agent to do</th>
</tr>
<tr>
<td><code>orient_repo</code></td>
<td><code>repo</code> (optional)</td>
<td>Learn the repository before it reads files</td>
</tr>
<tr>
<td><code>safe_edit_plan</code></td>
<td><b><code>target</code></b></td>
<td>Get the context and the impact before an edit</td>
</tr>
<tr>
<td><code>trace_bug</code></td>
<td><b><code>entry_point</code></b></td>
<td>Follow the code from an entry point to find a bug</td>
</tr>
<tr>
<td><code>ux_audit</code></td>
<td><code>query</code> (optional)</td>
<td>Check screens, designs and E2E tests</td>
</tr>
</table>

## Resources

<table>
<tr>
<th width="400" align="left">Address</th>
<th width="800" align="left">Content</th>
</tr>
<tr>
<td><code>cartographer://repos</code></td>
<td>The indexed repositories</td>
</tr>
<tr>
<td><code>cartographer://capabilities</code></td>
<td>The layers in the active repository</td>
</tr>
<tr>
<td><code>cartographer://arch-map</code></td>
<td>The domain map</td>
</tr>
<tr>
<td><code>cartographer://product-map</code></td>
<td>The features, designs, screens and tickets</td>
</tr>
</table>

## Connect over HTTP

Use HTTP when the agent runs in a container, or when several agents share one server.

```sh
the-cartographer daemon --port 7421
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
the-cartographer daemon --port 7421 --allow-host host.docker.internal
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

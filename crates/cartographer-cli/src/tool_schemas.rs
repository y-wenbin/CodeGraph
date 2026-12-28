//! The tools as a client sees them: names, descriptions, arguments and defaults.

use cartographer_graph::{DEFAULT_IMPACT_LIMIT, MAX_ANSWER_TOKENS, MAX_OVERVIEW_NODES, MIN_CONTEXT_TOKENS, MIN_OVERVIEW_NODES};
use serde_json::{json, Value};
use std::sync::LazyLock;

// The defaults of the tools, the HTTP API and the command line
pub const LOCATE_LIMIT: usize = 10;
pub const CONTEXT_TOKENS: usize = 2_000;
pub const IMPACT_DEPTH: i64 = 3;
pub const FLOW_DEPTH: usize = 6;
/// For `trace_ux` and `sequence_trace`, which start at a screen
pub const UX_DEPTH: usize = 8;
pub const OVERVIEW_NODES: usize = 150;

/// How to read what `by_file` writes, for agents that see only the answers
pub const LISTS_BY_FILE: &str = "\
Lists of symbols are grouped by `file`. A field beside `symbols` holds for every entry without its own. \
An entry's id is its `id` or else `kind::file::scope::name`, without `scope::` if it has none; `kind::file` for \
a file or ui_surface; `kind::name` for a table, route, event or ticket.";

/// The answer to `tools/list`. Every call reads its arguments by it.
pub(crate) static TOOLS: LazyLock<Value> = LazyLock::new(tools);

/// The `inputSchema` of a tool, or `None` if there is no such tool.
pub(crate) fn input_schema(tool: &str) -> Option<&'static Value> {
    TOOLS.as_array()?.iter().find(|t| t["name"] == tool).map(|t| &t["inputSchema"])
}

/// Adds what `upsert_concept` and `link_nodes` both need: a reason, and the code that it was read in.
fn with_reason(mut properties: Value) -> Value {
    let shared = json!({
        "why": { "type": "string", "description": "The decision, outside constraint or past incident that made the code this way." },
        "rejected": { "type": "string", "description": "Alternatives that were considered and why they were dropped." },
        "if_broken": { "type": "string", "description": "What fails, and for whom, if this no longer holds." },
        "source": { "type": "string", "description": "Where the reason comes from: a ticket, PR, commit or URL." },
        "source_file": { "type": "string", "description": "Repository-relative file with the code this describes." },
        "line": { "type": "integer", "minimum": 1, "description": "A line inside the function or class this describes; a change to that code marks this stale." },
        "verified_commit": { "type": "string", "description": "Hash of the existing commit you read the code at, usually HEAD; NO_GIT only in a folder without git commits." },
        "author": { "type": "string", "default": "agent" }
    });
    if let (Some(properties), Value::Object(shared)) = (properties.as_object_mut(), shared) {
        properties.extend(shared);
    }
    properties
}

fn tools() -> Value {
    let repo_prop = json!({
        "type": "string",
        "description": "Optional repository path, file:// URI, repo_id, or unique project name on this device (defaults to active workspace root)."
    });
    json!([
        {
            "name": "list_repos",
            "description": "Lists all repositories on this device that The Cartographer has indexed (distinguished by canonical repo_id) plus the currently active workspace root.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "capabilities",
            "description": "Reports dynamically detected capabilities for this repository (languages, git, UI layer, ticket sources, prototype/design providers & tiers, product manifest, SCIP indexers), and how many calls could not be linked, by reason.",
            "inputSchema": { "type": "object", "properties": { "repo": repo_prop } }
        },
        {
            "name": "arch_map",
            "description": "Returns a compact architectural map of domains or modules, inter-domain dependency counts, dampened utility hubs, and circular dependency alerts.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "level": { "type": "string", "enum": ["domains", "modules"], "default": "domains" },
                    "scope": { "type": "string" },
                    "repo": repo_prop
                }
            }
        },
        {
            "name": "product_map",
            "description": "Returns a top-down Product & Design map (Features -> Prototypes [Figma/Framer/Claude Artifacts] -> UI Surfaces/Buttons -> Tickets -> Code) when product layers are present.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scope": { "type": "string" },
                    "repo": repo_prop
                }
            }
        },
        {
            "name": "locate",
            "description": "Hybrid FTS5 BM25 + exact symbol lookup across code symbols, UI buttons/screens, prototypes, features, routes, tables, and tickets.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "kind": { "type": "string", "description": "Such as function, method, class, route, table, event, ui_element, feature or ticket." },
                    "limit": { "type": "integer", "minimum": 0, "default": LOCATE_LIMIT, "description": "`matches_total` says how many match when there are more." },
                    "repo": repo_prop
                },
                "required": ["query"]
            }
        },
        {
            "name": "context_pack",
            "description": "Returns a deterministic, token-budgeted subgraph around a target symbol including contracts, linked tests, prioritized callers/callees, framework boundaries, human annotations, and (when present) product/prototype/ticket context.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": { "type": "string" },
                    "intent": { "type": "string", "enum": ["edit", "debug", "refactor"], "default": "edit" },
                    "token_budget": { "type": "integer", "default": CONTEXT_TOKENS, "minimum": MIN_CONTEXT_TOKENS, "maximum": MAX_ANSWER_TOKENS },
                    "repo": repo_prop
                },
                "required": ["target"]
            }
        },
        {
            "name": "impact_analysis",
            "description": "Computes blast radius: static reverse dependencies, also across routes and events, tests to re-run with the path to them (or the reason there are none), calls to the same name that could not be linked, git CO_CHANGES_WITH warnings, and (when present) impacted UI buttons, design prototypes, features, and tickets. `status` is `complete` or `partial`, with the `reasons`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "targets": { "type": "array", "items": { "type": "string" } },
                    "max_depth": { "type": "integer", "minimum": 0, "default": IMPACT_DEPTH, "description": "For the affected symbols. Tests are searched to depth 10, or to this if it is higher." },
                    "limit": { "type": "integer", "minimum": 0, "default": DEFAULT_IMPACT_LIMIT, "description": "Most entries in each list, nearest first. `totals` and `omitted` count the rest." },
                    "repo": repo_prop
                },
                "required": ["targets"]
            }
        },
        {
            "name": "trace_flow",
            "description": "Traces a focused vertical execution flow from an entry point (function, handler, or route) down to downstream callees and DB/event boundaries. `status` and `reasons` say what was left out.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "entry_point": { "type": "string" },
                    "max_depth": { "type": "integer", "minimum": 0, "default": FLOW_DEPTH },
                    "repo": repo_prop
                },
                "required": ["entry_point"]
            }
        },
        {
            "name": "trace_ux",
            "description": "End-to-end Design/Prototype -> UI Button/Screen -> Frontend Handler -> HTTP Route -> Backend Service -> DB Table/Event vertical trace, including linked E2E tests.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "max_depth": { "type": "integer", "minimum": 0, "default": UX_DEPTH },
                    "repo": repo_prop
                },
                "required": ["query"]
            }
        },
        {
            "name": "ticket_context",
            "description": "Resolves any ticket ID (Jira/Linear/Lark Bitable/GitHub/custom) or natural-language query via FTS5, returning ticket metadata, diff-hunk-linked code symbols, features, UI elements, and prototypes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "repo": repo_prop
                },
                "required": ["query"]
            }
        },
        {
            "name": "design_drift",
            "description": "Reports design-to-code drift across Figma, Framer, Claude Artifacts, and local prototypes: stale implementations, unlinked UI surfaces, and unimplemented prototypes.",
            "inputSchema": { "type": "object", "properties": { "repo": repo_prop } }
        },
        {
            "name": "feature_coverage",
            "description": "Reports per-feature code, UI, prototype, unit test, E2E test, ticket, and feature-flag coverage plus unmapped UI controls and orphaned flags.",
            "inputSchema": { "type": "object", "properties": { "repo": repo_prop } }
        },
        {
            "name": "graph_diff",
            "description": "Diffs the current live graph against a saved snapshot and reports added/removed edges and circular dependencies.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "base_snapshot": { "type": "string" },
                    "repo": repo_prop
                },
                "required": ["base_snapshot"]
            }
        },
        {
            "name": "annotate",
            "description": "Pins an architectural note or ADR onto a node or domain and syncs it to .cartographer/annotations.yaml so future context_pack calls include it.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target_id": { "type": "string" },
                    "body": { "type": "string" },
                    "kind": { "type": "string", "default": "note" },
                    "author": { "type": "string", "default": "agent" },
                    "repo": repo_prop
                },
                "required": ["target_id", "body"]
            }
        },
        {
            "name": "upsert_concept",
            "description": "Creates or updates a commit-verified agent semantic concept or requirement in .cartographer/knowledge.yaml under Provenance::AgentInferred, and marks it stale once the code at source_file:line changes. Saving it again after re-reading the code clears that. The summary must describe behaviour you have read in the code, not restate the name. Disabled in --read-only mode.",
            "inputSchema": {
                "type": "object",
                "properties": with_reason(json!({
                    "id": { "type": "string" },
                    "kind": { "type": "string", "enum": ["concept", "requirement"], "default": "concept" },
                    "name": { "type": "string" },
                    "summary": { "type": "string" },
                    "repo": repo_prop
                })),
                "required": ["name", "summary", "source_file", "line", "verified_commit"]
            }
        },
        {
            "name": "link_nodes",
            "description": "Creates or updates a commit-verified semantic link between two graph nodes in .cartographer/knowledge.yaml under Provenance::AgentInferred, and marks it stale once the code at source_file:line changes. Saving it again after re-reading the code clears that. Disabled in --read-only mode.",
            "inputSchema": {
                "type": "object",
                "properties": with_reason(json!({
                    "src_id": { "type": "string" },
                    "dst_id": { "type": "string" },
                    "kind": { "type": "string", "default": "RATIONALE_FOR" },
                    "repo": repo_prop
                })),
                "required": ["src_id", "dst_id", "source_file", "line", "verified_commit"]
            }
        },
        {
            "name": "full_graph_overview",
            "description": "Returns a token-bounded whole-repository topology overview: domains with cohesion & top symbols, inter-domain edge weights, utility hubs, cycle count, and top-degree symbols.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "max_nodes": { "type": "integer", "default": OVERVIEW_NODES, "minimum": MIN_OVERVIEW_NODES, "maximum": MAX_OVERVIEW_NODES },
                    "scope": { "type": "string" },
                    "repo": repo_prop
                }
            }
        },
        {
            "name": "sequence_trace",
            "description": "Traces ordered cross-layer swimlane interactions (Prototype -> UI -> Frontend -> HTTP Route -> Service -> DB Table -> Event) from an entry point or UI control.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "max_depth": { "type": "integer", "minimum": 0, "default": UX_DEPTH },
                    "repo": repo_prop
                },
                "required": ["query"]
            }
        },
        {
            "name": "data_erd_map",
            "description": "Returns all SQL/ORM tables (with exact readers & writers) and pub/sub event channels (with exact publishers & subscribers).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "repo": repo_prop
                }
            }
        }
    ])
}

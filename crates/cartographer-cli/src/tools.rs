//! Runs a tool on the graph of one project, and wraps its data in the answer that all tools share.

use crate::arguments::Arguments;
use crate::tool_answer::{mentions_file, Freshness, ToolAnswer};
use crate::workspace::{canonical, compute_repo_id, repo_name};
use anyhow::{bail, Result};
use cartographer_graph::{
    anchored_outside_symbols, arch_map, compute_design_drift, context_pack, data_erd_map, feature_coverage,
    full_graph_overview, graph_diff_with_health, impact_analysis, locate, pin_annotation, probe_capabilities,
    product_map, sequence_trace, ticket_context, trace_flow, trace_ux, upsert_agent_concept, upsert_agent_link, ByFile, Evidence,
    NewConcept, NewLink, Reason, UnresolvedTarget, CHARS_PER_TOKEN,
};
use cartographer_store::{GraphStore, UnknownSnapshot};
use serde_json::{json, to_value, Value};
use std::path::Path;

const WRITING_TOOLS: [&str; 3] = ["annotate", "upsert_concept", "link_nodes"];

pub(crate) fn run_tool(
    repo_root: &Path,
    store: &mut GraphStore,
    name: &str,
    mut args: Arguments,
    read_only: bool,
) -> Result<ToolAnswer> {
    if read_only && WRITING_TOOLS.contains(&name) {
        bail!("MCP server is running in --read-only mode; `{name}` is disabled");
    }
    let freshness = Freshness::refresh(repo_root, store)?;
    let mut answer = ToolAnswer {
        tool: name.to_string(),
        // The longest it can get, until the data is known
        warning: freshness.warning(|_| true),
        reasons: std::mem::take(&mut args.reasons),
        freshness: to_value(&freshness)?,
        repo_context: repo_context(repo_root),
        ..ToolAnswer::default()
    };
    let data = tool_data(repo_root, store, name, &args, &mut answer).or_else(nothing_found)?;
    let text = data.to_string();
    answer.warning = freshness.warning(|path| mentions_file(&text, path));
    answer.data = data;
    Ok(answer)
}

pub(crate) fn repo_context(repo_root: &Path) -> Value {
    let root = canonical(repo_root);
    json!({ "repo_id": compute_repo_id(&root), "repo_name": repo_name(&root), "repo_root": root.to_string_lossy() })
}

/// What can be asked for instead is an answer, and not a failure of the tool.
pub(crate) fn nothing_found(error: anyhow::Error) -> Result<Value> {
    match error.downcast::<UnknownSnapshot>() {
        Ok(unknown) => Ok(json!({
            "status": "not_found",
            "requested": unknown.name,
            "saved_snapshots": unknown.saved,
            "next_step": "Repeat the call with one of `saved_snapshots`, or save one with `the-cartographer snapshot <name>`.",
        })),
        Err(e) => Ok(to_value(e.downcast::<UnresolvedTarget>()?)?),
    }
}

/// The data for `answer`, which already has everything around it.
fn tool_data(repo_root: &Path, store: &mut GraphStore, name: &str, args: &Arguments, answer: &mut ToolAnswer) -> Result<Value> {
    let data = match name {
        "capabilities" => to_value(probe_capabilities(repo_root, store)?),
        "arch_map" => to_value(arch_map(store, args.text("level"), args.optional_text("scope"))?),
        "product_map" => to_value(product_map(store, args.optional_text("scope"))?),
        "locate" => {
            let found = locate(store, args.text("query"), args.optional_text("kind"), args.size("limit"))?;
            answer.reasons.extend(found.unknown_kind);
            answer.matches_total = Some(found.total).filter(|total| *total > found.hits.len());
            to_value(ByFile(&found.hits))
        }
        "context_pack" => {
            // The budget is for the whole answer
            let envelope = answer.envelope_len().div_ceil(CHARS_PER_TOKEN);
            let budget = args.size("token_budget").saturating_sub(envelope);
            let mut pack = context_pack(store, args.text("target"), args.text("intent").parse()?, budget)?;
            pack.token_budget += envelope;
            pack.estimated_tokens += envelope;
            to_value(pack)
        }
        "impact_analysis" => {
            let (targets, limit) = (args.texts("targets"), args.size("limit"));
            to_value(impact_analysis(store, &targets, args.number("max_depth"), Some(limit))?)
        }
        "trace_flow" => to_value(trace_flow(store, args.text("entry_point"), args.size("max_depth"))?),
        "trace_ux" => to_value(trace_ux(store, args.text("query"), args.size("max_depth"))?),
        "sequence_trace" => to_value(sequence_trace(store, args.text("query"), args.size("max_depth"))?),
        "ticket_context" => to_value(ticket_context(store, args.text("query"))?),
        "design_drift" => to_value(compute_design_drift(store)?),
        "feature_coverage" => to_value(feature_coverage(store)?),
        "graph_diff" => to_value(graph_diff_with_health(store, args.text("base_snapshot"))?),
        "full_graph_overview" => to_value(full_graph_overview(store, args.size("max_nodes"), args.optional_text("scope"))?),
        "data_erd_map" => to_value(data_erd_map(store)?),
        "annotate" => {
            let (target, body) = (args.text("target_id"), args.text("body"));
            to_value(pin_annotation(repo_root, store, target, body, args.text("kind"), args.text("author"))?)
        }
        "upsert_concept" => {
            let concept = NewConcept {
                id: args.optional_text("id"),
                kind: args.optional_text("kind"),
                name: args.text("name"),
                summary: args.text("summary"),
                evidence: evidence(args),
            };
            let concept = upsert_agent_concept(repo_root, store, concept)?;
            answer.reasons.extend(anchored_outside_symbols(store, &concept)?);
            to_value(concept)
        }
        "link_nodes" => {
            let link = NewLink {
                src_id: args.text("src_id"),
                dst_id: args.text("dst_id"),
                kind: args.optional_text("kind"),
                evidence: evidence(args),
            };
            to_value(upsert_agent_link(repo_root, store, link)?)
        }
        _ => bail!("unknown tool `{name}`"),
    }?;
    if WRITING_TOOLS.contains(&name) {
        store.mark_changed()?;
    }
    Ok(data)
}

fn evidence(args: &Arguments) -> Evidence<'_> {
    let text = |name: &str| args.text(name).to_string();
    Evidence {
        reason: Reason { why: text("why"), rejected: text("rejected"), if_broken: text("if_broken"), source: text("source") },
        source_file: args.text("source_file"),
        line: args.number("line"),
        verified_commit: args.text("verified_commit"),
        author: args.optional_text("author"),
    }
}

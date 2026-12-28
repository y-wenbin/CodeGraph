//! `context_pack`: what an agent needs to know about one symbol, within a token budget.

use crate::answer::{
    by_file, clip, drop_empty_fields, json_len, AnswerReason, AnswerStatus, ByFile, LeftOut, ListedSymbol, CHARS_PER_TOKEN,
};
use crate::cluster::node_is_hub;
use crate::knowledge::{notes_about, NoteStatus};
use crate::product_context::{collect_product_context_for_node, NodeProductContext};
use crate::targets::{code_first, resolve_target, ResolvedTarget, TargetMatch};
use crate::unresolved::UnresolvedCalls;
use anyhow::{bail, Result};
use cartographer_store::{Annotation, Edge, EdgeKind, GraphStore, Node, NodeKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextIntent {
    Edit,
    Debug,
    Refactor,
}

impl FromStr for ContextIntent {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "edit" => Self::Edit,
            "debug" => Self::Debug,
            "refactor" => Self::Refactor,
            _ => bail!("there is no intent `{s}`; valid are `edit`, `debug` and `refactor`"),
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ContextItem {
    pub relation: String,
    #[serde(flatten)]
    pub symbol: ListedSymbol,
    pub signature: String,
    pub summary: String,
    pub provenance: String,
    pub confidence: f64,
    /// Only for what agents recorded
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub note: Option<NoteStatus>,
}

impl AsRef<ListedSymbol> for ContextItem {
    fn as_ref(&self) -> &ListedSymbol {
        &self.symbol
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ContextPack {
    #[serde(rename = "match")]
    pub matched: TargetMatch,
    pub target: Node,
    pub status: AnswerStatus,
    /// Why the status is `partial`
    pub reasons: Vec<AnswerReason>,
    pub intent: ContextIntent,
    pub token_budget: usize,
    pub estimated_tokens: usize,
    pub truncated_items: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_out: Option<LeftOut>,
    pub annotations: Vec<Annotation>,
    #[serde(serialize_with = "by_file")]
    pub contracts: Vec<ContextItem>,
    #[serde(serialize_with = "by_file")]
    pub tests: Vec<ContextItem>,
    #[serde(serialize_with = "by_file")]
    pub callers: Vec<ContextItem>,
    /// Calls to the name of the target that are missing from `callers`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unresolved_calls: Option<UnresolvedCalls>,
    #[serde(serialize_with = "by_file")]
    pub callees: Vec<ContextItem>,
    #[serde(serialize_with = "by_file")]
    pub framework_links: Vec<ContextItem>,
    #[serde(skip_serializing_if = "Vec::is_empty", serialize_with = "by_file")]
    pub agent_knowledge: Vec<ContextItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_context: Option<NodeProductContext>,
}

/// The target and its links need about this much to be of use, so smaller budgets are raised to it.
pub const MIN_CONTEXT_TOKENS: usize = 500;
/// The part of a budget that is too small for everything that product context may take, so that it is neither lost nor crowds out code
const PRODUCT_CONTEXT_SHARE: usize = 5;
/// For the counts of `left_out`, if some of every section is missing
const LEFT_OUT_LEN: usize = 400;
/// For the names of the sections that are only sent when they have entries
const SECTION_NAMES_LEN: usize = 150;
const CONTEXT_NEXT_STEP: &str = "Raise `token_budget`, or call `impact_analysis` for all callers and tests, `trace_flow` for what it calls, or `trace_ux` for its screens and designs.";
const CONTEXT_UNRESOLVED_EXAMPLES: usize = 3;

/// Fills the sections of a context pack, and counts what does not fit. Sizes are bytes of JSON.
struct Packer {
    used: usize,
    left_out: BTreeMap<String, usize>,
}

impl Packer {
    /// The entries that fit before the whole pack is larger than `room`, in their order.
    fn fill<T: Serialize>(&mut self, section: &str, mut entries: Vec<T>, room: usize) -> Vec<T> {
        let total = entries.len();
        entries.retain(|entry| {
            let len = answer_len(entry) + 1;
            let fits = self.used + len <= room;
            self.used += if fits { len } else { 0 };
            fits
        });
        self.count_left_out(section, total - entries.len());
        entries
    }

    /// The same for a list that is written by file. What entries share is only known once they are together, so
    /// each is first counted as if it shared nothing, and what that leaves free is given to the others.
    fn fill_by_file(&mut self, section: &str, entries: Vec<ContextItem>, room: usize) -> Vec<ContextItem> {
        let used_before = self.used;
        let total = entries.len();
        let mut fits = vec![false; total];
        loop {
            let mut has_more = false;
            for (entry, fits) in entries.iter().zip(&mut fits).filter(|(_, fits)| !**fits) {
                let len = answer_len(&ByFile(&[entry])) + 1;
                if self.used + len <= room {
                    self.used += len;
                    (*fits, has_more) = (true, true);
                }
            }
            let kept: Vec<&ContextItem> = entries.iter().zip(&fits).filter(|(_, fits)| **fits).map(|(e, _)| e).collect();
            self.used = used_before + answer_len(&ByFile(&kept));
            if !has_more {
                break;
            }
        }
        let kept: Vec<ContextItem> = entries.into_iter().zip(fits).filter(|(_, fits)| *fits).map(|(e, _)| e).collect();
        self.count_left_out(section, total - kept.len());
        kept
    }

    fn fill_product_context(&mut self, all: NodeProductContext, room: usize) -> NodeProductContext {
        let mut fill = |section: &str, refs| self.fill(&format!("product_context.{section}"), refs, room);
        NodeProductContext {
            features: fill("features", all.features),
            tickets: fill("tickets", all.tickets),
            prototypes: fill("prototypes", all.prototypes),
            ui_elements: fill("ui_elements", all.ui_elements),
            feature_flags: fill("feature_flags", all.feature_flags),
            beyond_depth: all.beyond_depth,
        }
    }

    fn count_left_out(&mut self, section: &str, count: usize) {
        if count > 0 {
            self.left_out.insert(section.to_string(), count);
        }
    }
}

/// The links and notes of a symbol, those that matter most for `intent` first. The budget is for the JSON of the
/// whole pack.
pub fn context_pack(
    store: &GraphStore,
    target_query: &str,
    intent: ContextIntent,
    token_budget: usize,
) -> Result<ContextPack> {
    let budget = token_budget.max(MIN_CONTEXT_TOKENS);
    let ResolvedTarget { node: target, matched } = resolve_target(store, target_query, code_first)?;

    let annotations = notes_about(store, &target)?;

    let out_edges = store.neighbors_out(&target.id)?;
    let in_edges = store.neighbors_in(&target.id)?;
    let links: Vec<(&Edge, &String, bool)> =
        out_edges.iter().map(|e| (e, &e.dst_id, true)).chain(in_edges.iter().map(|e| (e, &e.src_id, false))).collect();
    let neighbor_ids: HashSet<&String> = links.iter().map(|(_, id, _)| *id).collect();
    let neighbors = store.get_nodes_by_ids(neighbor_ids)?;

    let mut contracts = Vec::new();
    let mut tests = Vec::new();
    let mut framework_links = Vec::new();
    let mut knowledge = Vec::new();
    // Each with a number that puts the more useful ones first
    let mut callers: Vec<(f64, ContextItem)> = Vec::new();
    let mut callees: Vec<(f64, ContextItem)> = Vec::new();
    for (e, neighbor_id, is_out) in links {
        let Some(neighbor) = neighbors.get(neighbor_id) else { continue };
        let item = context_item(neighbor, e);
        match e.kind {
            EdgeKind::Tests if !is_out => tests.push(item),
            EdgeKind::Extends | EdgeKind::Implements => contracts.push(item),
            EdgeKind::ExposesRoute
            | EdgeKind::CallsRoute
            | EdgeKind::ReadsTable
            | EdgeKind::WritesTable
            | EdgeKind::PublishesEvent
            | EdgeKind::SubscribesEvent => framework_links.push(item),
            EdgeKind::RationaleFor | EdgeKind::Related | EdgeKind::SpecifiedBy => knowledge.push(item),
            EdgeKind::Calls | EdgeKind::Uses | EdgeKind::Imports if is_out => {
                callees.push((if node_is_hub(neighbor) { 0.2 } else { e.confidence }, item));
            }
            EdgeKind::Calls | EdgeKind::Uses | EdgeKind::Imports => {
                callers.push((if neighbor.kind == NodeKind::Test { 1.5 } else { e.confidence }, item));
            }
            _ => {}
        }
    }
    let ranked = |mut items: Vec<(f64, ContextItem)>| -> Vec<ContextItem> {
        items.sort_by(|(a, _), (b, _)| b.total_cmp(a));
        items.into_iter().map(|(_, item)| item).collect()
    };
    let product_context = collect_product_context_for_node(store, &target.id)?;
    let unresolved_calls = UnresolvedCalls::to(store, [&target], CONTEXT_UNRESOLVED_EXAMPLES)?;

    let mut pack = ContextPack {
        matched,
        target,
        status: AnswerStatus::Complete,
        reasons: product_context
            .iter()
            .filter_map(NodeProductContext::depth_reason)
            .chain(unresolved_calls.iter().filter_map(|calls| calls.reason("this name")))
            .collect(),
        intent,
        token_budget: budget,
        // As many digits as these can get
        estimated_tokens: budget,
        truncated_items: budget,
        left_out: None,
        annotations: Vec::new(),
        contracts: Vec::new(),
        tests: Vec::new(),
        callers: Vec::new(),
        unresolved_calls,
        callees: Vec::new(),
        framework_links: Vec::new(),
        agent_knowledge: Vec::new(),
        product_context: None,
    };
    let room = budget.saturating_mul(CHARS_PER_TOKEN);
    let mut packer = Packer { used: 0, left_out: BTreeMap::new() };
    if answer_len(&pack.target) > room / 2 {
        let Node { signature, docstring, summary, .. } = &mut pack.target;
        for (name, text) in [("signature", signature), ("docstring", docstring), ("summary", summary)] {
            let short = clip(text, room / 10);
            packer.count_left_out(&format!("target.{name}"), usize::from(short != *text));
            *text = short;
        }
    }

    let priority = match intent {
        ContextIntent::Edit => ["contracts", "agent_knowledge", "tests", "callers", "callees", "framework_links"],
        ContextIntent::Debug => ["framework_links", "agent_knowledge", "callees", "callers", "tests", "contracts"],
        ContextIntent::Refactor => ["callers", "tests", "contracts", "agent_knowledge", "framework_links", "callees"],
    };
    packer.used = answer_len(&pack) + SECTION_NAMES_LEN;
    let mut sections = [
        ("contracts", contracts, &mut pack.contracts),
        ("agent_knowledge", knowledge, &mut pack.agent_knowledge),
        ("tests", tests, &mut pack.tests),
        ("callers", ranked(callers), &mut pack.callers),
        ("callees", ranked(callees), &mut pack.callees),
        ("framework_links", framework_links, &mut pack.framework_links),
    ];
    sections.sort_by_key(|(name, ..)| priority.iter().position(|p| p == name));

    let wanted: usize = sections.iter().map(|(_, items, _)| answer_len(&ByFile(items))).sum();
    let is_tight = packer.used + wanted + answer_len(&annotations) + answer_len(&product_context) > room;
    if is_tight {
        packer.used += LEFT_OUT_LEN + json_len(CONTEXT_NEXT_STEP) + answer_len(&over_budget(budget));
    }
    pack.annotations = packer.fill("annotations", annotations, room);
    let product_room =
        if is_tight { room.min(packer.used + room / PRODUCT_CONTEXT_SHARE) } else { room };
    pack.product_context = product_context
        .map(|all| packer.fill_product_context(all, product_room))
        .filter(|kept| !kept.is_empty());
    for (name, items, section) in sections {
        *section = packer.fill_by_file(name, items, room);
    }

    pack.left_out =
        (!packer.left_out.is_empty()).then(|| LeftOut::new(packer.left_out, CONTEXT_NEXT_STEP));
    pack.truncated_items = pack.left_out.as_ref().map_or(0, |l| l.total);
    pack.reasons.extend(pack.left_out.as_ref().map(|l| over_budget(l.total)));
    pack.status = AnswerStatus::from_reasons(&pack.reasons);
    pack.estimated_tokens = answer_len(&pack).div_ceil(CHARS_PER_TOKEN);
    Ok(pack)
}

fn over_budget(left_out: usize) -> AnswerReason {
    AnswerReason::new("entries_truncated", format!("The token budget left out {left_out} entries, counted in `left_out`."))
}

fn context_item(n: &Node, e: &Edge) -> ContextItem {
    ContextItem {
        relation: e.kind.as_str().to_string(),
        symbol: n.into(),
        signature: n.signature.clone(),
        summary: n.summary.clone(),
        provenance: e.provenance.as_str().to_string(),
        confidence: e.confidence,
        note: NoteStatus::of_neighbor(n, e),
    }
}

/// Bytes of JSON that an agent receives for `value`.
fn answer_len<T: Serialize>(value: &T) -> usize {
    let mut json = serde_json::to_value(value).unwrap_or_default();
    drop_empty_fields(&mut json);
    json_len(&json)
}

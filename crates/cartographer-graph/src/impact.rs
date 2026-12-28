//! `impact_analysis`: what can break when a symbol changes, and which tests show it.

use crate::answer::{by_file, AnswerReason, AnswerStatus, Caps, ListedSymbol};
use crate::product_context::{collect_product_context, ProductRef};
use crate::targets::{code_first, resolve_target, ResolvedTarget, TargetMatch};
use crate::unresolved::UnresolvedCalls;
use anyhow::{bail, Result};
use cartographer_parser::{extract::file_node_id, is_test_file};
use cartographer_store::{Dependent, EdgeKind, GraphStore, Node, NodeKind, Provenance, Traversal};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// How many entries each list of an impact answer holds, unless the caller asks for another limit.
pub const DEFAULT_IMPACT_LIMIT: usize = 50;
/// Tests are looked for at least this far, whatever depth was asked for: an end-to-end test is easily five
/// links away from a query, through a function, a route, a hook and a button.
const TEST_SEARCH_DEPTH: i64 = 10;
const IMPACT_UNRESOLVED_EXAMPLES: usize = 10;

#[derive(Debug, Clone, Default, Serialize)]
pub struct ImpactReport {
    pub targets: Vec<String>,
    /// How each of `targets` was found, in their order
    #[serde(rename = "match")]
    pub matches: Vec<TargetMatch>,
    /// Symbols inside the targets, such as the methods of a class. They count as targets too, so what
    /// depends on them is listed, but they are not.
    #[serde(skip_serializing_if = "is_zero")]
    pub members_included: usize,
    pub max_depth: i64,
    /// How far away the tests in `tests_to_run` can be
    pub tests_max_depth: i64,
    pub status: AnswerStatus,
    /// Why the status is `partial`
    pub reasons: Vec<AnswerReason>,
    /// Size of each list before the limit
    pub totals: BTreeMap<String, usize>,
    pub affected_symbols_by_depth: BTreeMap<i64, usize>,
    /// Entries the limit left out, by list
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub omitted: BTreeMap<String, usize>,
    /// Set whenever `tests_to_run` is empty
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_tests_reason: Option<AnswerReason>,
    #[serde(serialize_with = "by_file")]
    pub affected_symbols: Vec<ImpactEntry>,
    pub affected_files: Vec<String>,
    #[serde(serialize_with = "by_file")]
    pub tests_to_run: Vec<ImpactEntry>,
    pub git_co_change_warnings: Vec<CoChangeWarning>,
    /// Calls to the names of the targets that are missing from `affected_symbols`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unresolved_calls: Option<UnresolvedCalls>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub affected_ui_elements: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub affected_prototypes: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub affected_features: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub related_tickets: Vec<ProductRef>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImpactEntry {
    #[serde(flatten)]
    pub symbol: ListedSymbol,
    pub depth: i64,
    pub via_kind: String,
    /// For tests: the names of what lies between the target and this, nearest to the target first
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<String>,
}

impl AsRef<ListedSymbol> for ImpactEntry {
    fn as_ref(&self) -> &ListedSymbol {
        &self.symbol
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoChangeWarning {
    pub source_file: String,
    pub coupled_file: String,
    pub confidence: f64,
    pub metadata_json: String,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// What depends on the targets, the tests that reach them, and the files that git history ties to them.
/// Every list is ranked nearest first and holds at most `limit` entries; `None` returns them all.
/// `max_depth` is for the affected symbols; tests are searched to [`TEST_SEARCH_DEPTH`] or further.
pub fn impact_analysis(
    store: &GraphStore,
    target_queries: &[String],
    max_depth: i64,
    limit: Option<usize>,
) -> Result<ImpactReport> {
    if target_queries.is_empty() {
        bail!("impact analysis needs at least one target");
    }
    let max_depth = max_depth.max(0);
    let mut nodes: HashMap<String, Node> = HashMap::new();
    let mut targets = Vec::new();
    let mut matches = Vec::new();
    let mut files: BTreeMap<String, i64> = BTreeMap::new();
    for q in target_queries {
        let ResolvedTarget { node, matched } = resolve_target(store, q, code_first)?;
        files.insert(node.file_path.clone(), 0);
        if !nodes.contains_key(&node.id) {
            targets.push(node.id.clone());
            matches.push(matched);
            nodes.insert(node.id.clone(), node);
        }
    }
    let changed = store.with_members(&targets)?;
    let members = &changed[targets.len()..];
    load_nodes(store, members.iter(), &mut nodes)?;
    let unresolved_calls = UnresolvedCalls::to(store, nodes.values(), IMPACT_UNRESOLVED_EXAMPLES)?;
    let mut git_co_change_warnings = co_change_warnings(store, files.keys())?;

    let tests_max_depth = max_depth.max(TEST_SEARCH_DEPTH);
    let reach = store.traverse_reverse_from(&changed, tests_max_depth)?;
    load_nodes(store, reach.nodes.iter().map(|t| &t.node_id), &mut nodes)?;
    let near = reach.nodes.partition_point(|t| t.depth <= max_depth);
    let depth_limited = near < reach.nodes.len() || reach.depth_limited;

    let mut affected_symbols = Vec::new();
    let mut affected_symbols_by_depth = BTreeMap::new();
    for t in &reach.nodes[..near] {
        let Some(node) = nodes.get(&t.node_id) else { continue };
        files.entry(node.file_path.clone()).or_insert(t.depth);
        *affected_symbols_by_depth.entry(t.depth).or_insert(0) += 1;
        affected_symbols.push(impact_entry(node, t.depth, &t.via_kind));
    }
    let mut affected_files: Vec<(String, i64)> = files.into_iter().collect();
    affected_files.sort_by_key(|(_, depth)| *depth);
    let mut affected_files: Vec<String> = affected_files.into_iter().map(|(f, _)| f).collect();

    let mut tests_to_run = reaching_tests(store, &changed, &reach, tests_max_depth, &mut nodes)?;
    let no_tests_reason = tests_to_run.is_empty().then(|| {
        if reach.depth_limited {
            let message = format!(
                "No test reaches the target within depth {tests_max_depth}, and more dependents lie beyond it. A higher `max_depth` also searches those."
            );
            return AnswerReason::new("no_test_within_depth", message);
        }
        let checked = match reach.nodes.len() {
            0 => "Nothing in the index depends on it.".to_string(),
            1 => "Its only linked dependent was checked.".to_string(),
            n => format!("All {n} linked dependents were checked."),
        };
        AnswerReason::new("no_test_reaches_target", format!("No indexed test reaches the target. {checked}"))
    });

    let mut product = collect_product_context(store, &targets, members)?.unwrap_or_default();

    let mut caps = Caps::default();
    let max = limit.map_or(usize::MAX, |l| l.max(1));
    caps.cap("affected_symbols", &mut affected_symbols, max);
    caps.cap("affected_files", &mut affected_files, max);
    caps.cap("tests_to_run", &mut tests_to_run, max);
    caps.cap("git_co_change_warnings", &mut git_co_change_warnings, max);
    caps.cap("affected_ui_elements", &mut product.ui_elements, max);
    caps.cap("affected_prototypes", &mut product.prototypes, max);
    caps.cap("affected_features", &mut product.features, max);
    caps.cap("related_tickets", &mut product.tickets, max);

    let mut reasons = Vec::new();
    if depth_limited {
        reasons.push(AnswerReason::new(
            "depth_limit_reached",
            format!("More dependents lie beyond depth {max_depth}."),
        ));
    }
    reasons.extend(product.depth_reason());
    let called = if changed.len() == 1 { "this name" } else { "these names" };
    reasons.extend(unresolved_calls.as_ref().and_then(|calls| calls.reason(called)));
    reasons.extend(caps.reason());

    Ok(ImpactReport {
        targets,
        matches,
        members_included: members.len(),
        max_depth,
        tests_max_depth,
        status: AnswerStatus::from_reasons(&reasons),
        reasons,
        totals: caps.totals,
        affected_symbols_by_depth,
        omitted: caps.omitted,
        no_tests_reason,
        affected_symbols,
        affected_files,
        tests_to_run,
        git_co_change_warnings,
        unresolved_calls,
        affected_ui_elements: product.ui_elements,
        affected_prototypes: product.prototypes,
        affected_features: product.features,
        related_tickets: product.tickets,
    })
}

fn load_nodes<'a>(
    store: &GraphStore,
    ids: impl Iterator<Item = &'a String>,
    nodes: &mut HashMap<String, Node>,
) -> Result<()> {
    let missing: HashSet<&String> = ids.filter(|id| !nodes.contains_key(*id)).collect();
    nodes.extend(store.get_nodes_by_ids(missing)?);
    Ok(())
}

/// Tests among the targets, and everything that tests a target or one of its dependents, nearest first.
/// It reads the edges themselves: a walk keeps one link per node, which can hide a `TESTS` link.
fn reaching_tests(
    store: &GraphStore,
    targets: &[String],
    reach: &Traversal,
    max_depth: i64,
    nodes: &mut HashMap<String, Node>,
) -> Result<Vec<ImpactEntry>> {
    let depth_of: HashMap<&str, i64> = targets
        .iter()
        .map(|id| (id.as_str(), 0))
        .chain(reach.nodes.iter().map(|t| (t.node_id.as_str(), t.depth)))
        .filter(|(_, depth)| *depth < max_depth)
        .collect();
    let ids: Vec<String> = depth_of.keys().map(|id| id.to_string()).collect();
    let edges = store.get_edges_into(&ids)?;
    // The walk skips `CONTAINS`, but a test runs what it contains
    load_nodes(store, edges.iter().filter(|e| e.kind == EdgeKind::Contains).map(|e| &e.src_id), nodes)?;

    // Keyed by node; the nearest link wins, and `TESTS` before others at the same depth
    let mut found: HashMap<&str, (i64, bool, &str, &str)> = targets
        .iter()
        .filter(|id| {
            let node = &nodes[*id];
            node.kind == NodeKind::Test || (node.kind == NodeKind::File && is_test_file(&node.file_path))
        })
        .map(|id| (id.as_str(), (0, false, "TARGET", id.as_str())))
        .collect();
    for e in &edges {
        let Some(src) = nodes.get(&e.src_id) else { continue };
        let depth = depth_of[e.dst_id.as_str()] + 1;
        let is_test = src.kind == NodeKind::Test;
        let runs_it = match (&e.kind, e.kind.dependent()) {
            (EdgeKind::Tests, _) => true,
            (EdgeKind::Contains, _) => is_test,
            (_, None) => false,
            // Another handler of a route, or publisher of an event, doesn't use this one
            (_, Some(Dependent::Target)) if depth > 1 => false,
            // Importing the file of a dependent does not mean using that dependent
            (EdgeKind::Imports, _) => depth == 1 && is_test_file(&src.file_path),
            _ => is_test || is_test_file(&src.file_path),
        };
        if runs_it {
            let link = (depth, e.kind != EdgeKind::Tests, e.kind.as_str(), e.dst_id.as_str());
            let best = found.entry(src.id.as_str()).or_insert(link);
            *best = link.min(*best);
        }
    }

    let from: HashMap<&str, &str> =
        reach.nodes.iter().map(|t| (t.node_id.as_str(), t.from_id.as_str())).collect();
    let mut tests: Vec<ImpactEntry> = found
        .into_iter()
        .map(|(id, (depth, _, via_kind, tested))| {
            // The target itself came from nowhere
            let mut path: Vec<String> = std::iter::successors(Some(tested), |id| from.get(id).copied())
                .take_while(|id| from.contains_key(id))
                .filter_map(|id| nodes.get(id).map(|n| n.name.clone()))
                .collect();
            path.reverse();
            ImpactEntry { path, ..impact_entry(&nodes[id], depth, via_kind) }
        })
        .collect();
    tests.sort_by(|a, b| a.depth.cmp(&b.depth).then_with(|| a.symbol.node_id.cmp(&b.symbol.node_id)));
    Ok(tests)
}

fn impact_entry(node: &Node, depth: i64, via_kind: &str) -> ImpactEntry {
    ImpactEntry {
        symbol: node.into(),
        depth,
        via_kind: via_kind.to_string(),
        path: Vec::new(),
    }
}

/// Files that git history ties to the given ones, most confident first.
fn co_change_warnings<'a>(
    store: &GraphStore,
    files: impl Iterator<Item = &'a String>,
) -> Result<Vec<CoChangeWarning>> {
    let mut warnings = Vec::new();
    let mut seen_pairs = HashSet::new();
    for f in files {
        for e in store.neighbors_out(&file_node_id(f))? {
            if e.kind == EdgeKind::CoChangesWith && e.provenance == Provenance::GitObserved {
                let coupled = e.dst_id.strip_prefix("file::").unwrap_or(&e.dst_id).to_string();
                if seen_pairs.insert((f.clone(), coupled.clone())) {
                    warnings.push(CoChangeWarning {
                        source_file: f.clone(),
                        coupled_file: coupled,
                        confidence: e.confidence,
                        metadata_json: e.metadata_json,
                    });
                }
            }
        }
    }
    warnings.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    Ok(warnings)
}

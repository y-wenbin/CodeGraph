//! Finds the node that a tool was asked about, and says how it was found.

use crate::answer::{clip, AnswerReason, ListedSymbol};
use anyhow::Result;
use cartographer_store::{GraphStore, LocateHit, Node, NodeKind};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;

const MAX_CANDIDATES: usize = 8;
/// Beside an answer the candidates are only a hint, so fewer are enough
const MAX_OTHER_CANDIDATES: usize = 3;
const MAX_SCOPES_NAMED: usize = 5;
const MAX_REQUESTED_CHARS: usize = 200;

/// Which kinds of nodes a tool accepts: `None` for never, and the lowest number for the best.
pub type KindRank = fn(&NodeKind) -> Option<u8>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchedBy {
    /// The request is the node's id, name or qualified name
    Exact,
    /// The only node whose name, scope, signature or documentation has every word of the request
    Search,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetCandidate {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub location: String,
}

impl From<&Node> for TargetCandidate {
    fn from(n: &Node) -> Self {
        Self {
            id: n.id.clone(),
            name: n.name.clone(),
            kind: n.kind.as_str().to_string(),
            location: n.location(),
        }
    }
}

/// How the target of an answer was found.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetMatch {
    pub requested: String,
    pub matched_by: MatchedBy,
    /// Other nodes with the same name
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_candidates: Vec<TargetCandidate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_candidates_total: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ResolvedTarget {
    pub node: Node,
    pub matched: TargetMatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UnresolvedStatus {
    NotFound,
    Ambiguous,
}

/// No node can stand for the request without guessing.
#[derive(Debug, Clone, Serialize)]
pub struct UnresolvedTarget {
    pub status: UnresolvedStatus,
    pub requested: String,
    pub candidates: Vec<TargetCandidate>,
    pub candidates_total: usize,
    pub next_step: &'static str,
}

impl fmt::Display for UnresolvedTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.status {
            UnresolvedStatus::NotFound => write!(f, "target not found: `{}`.", self.requested)?,
            UnresolvedStatus::Ambiguous => {
                write!(f, "`{}` matches {} nodes.", self.requested, self.candidates_total)?;
            }
        }
        write!(f, " {}", self.next_step)?;
        for c in &self.candidates {
            write!(f, "\n  {} {} ({}) id: {}", c.kind, c.name, c.location, c.id)?;
        }
        Ok(())
    }
}

impl std::error::Error for UnresolvedTarget {}

pub fn code_first(kind: &NodeKind) -> Option<u8> {
    Some(match kind {
        k if k.is_code_symbol() => 0,
        NodeKind::File => 2,
        _ => 1,
    })
}

/// Fails with [`UnresolvedTarget`] instead of answering for another node than the one asked for.
pub fn resolve_target(store: &GraphStore, query: &str, rank: KindRank) -> Result<ResolvedTarget> {
    let query = query.trim();
    let requested = clip(query, MAX_REQUESTED_CHARS);
    let found = |node: Node, matched_by: MatchedBy, others: &[Node]| ResolvedTarget {
        node,
        matched: TargetMatch {
            requested: requested.clone(),
            matched_by,
            other_candidates: candidates(others, MAX_OTHER_CANDIDATES),
            other_candidates_total: (others.len() > MAX_OTHER_CANDIDATES).then_some(others.len()),
        },
    };

    if let Some(node) = store.get_node(query)?.filter(|n| rank(&n.kind).is_some()) {
        return Ok(found(node, MatchedBy::Exact, &[]));
    }

    let mut named = store.nodes_named(query)?;
    named.retain(|n| rank(&n.kind).is_some());
    if !named.is_empty() {
        named.sort_by_key(|n| (rank(&n.kind), n.name != query, !n.name.eq_ignore_ascii_case(query)));
        let node = named.remove(0);
        return Ok(found(node, MatchedBy::Exact, &named));
    }

    let terms = words(query);
    let mut matches = if terms.is_empty() { Vec::new() } else { store.list_nodes()? };
    matches.retain(|n| rank(&n.kind).is_some() && terms.is_subset(&own_words(n)));
    if matches.len() == 1 {
        return Ok(found(matches.remove(0), MatchedBy::Search, &[]));
    }

    let (status, nodes, next_step) = if !matches.is_empty() {
        matches.sort_by_cached_key(|n| (rank(&n.kind), words(&n.name).len(), n.id.clone()));
        (UnresolvedStatus::Ambiguous, matches, "Repeat the call with the id of the candidate you mean.")
    } else {
        let mut near: Vec<Node> = store.locate(query, None, usize::MAX)?.into_iter().map(|h| h.node).collect();
        near.retain(|n| rank(&n.kind).is_some());
        // Stable, so the best hits stay first within a kind
        near.sort_by_key(|n| rank(&n.kind));
        let next_step = if near.is_empty() {
            "Try `locate` with fewer words, or search the text of the files."
        } else {
            "These are only the closest names. Repeat the call with an id if one is what you mean; otherwise the target is not in the graph."
        };
        (UnresolvedStatus::NotFound, near, next_step)
    };
    Err(UnresolvedTarget {
        status,
        requested,
        candidates: candidates(&nodes, MAX_CANDIDATES),
        candidates_total: nodes.len(),
        next_step,
    }
    .into())
}

fn candidates(nodes: &[Node], limit: usize) -> Vec<TargetCandidate> {
    nodes.iter().take(limit).map(TargetCandidate::from).collect()
}

/// Whether one of `names` contains the scope, in any case. Without a scope, everything is in it.
pub fn in_scope(scope: Option<&str>, names: &[&str]) -> bool {
    scope.is_none_or(|scope| {
        let scope = scope.to_lowercase();
        names.iter().any(|name| name.to_lowercase().contains(&scope))
    })
}

/// Why a map with this scope is empty. `known` are the names of what a scope can match, best first.
pub fn scope_without_match(scope: &str, what: &str, known: &[&str]) -> AnswerReason {
    let named = known[..known.len().min(MAX_SCOPES_NAMED)].join("`, `");
    let hint = match known.len().saturating_sub(MAX_SCOPES_NAMED) {
        _ if known.is_empty() => format!("The graph has no {what}."),
        0 => format!("There are `{named}`."),
        more => format!("There are `{named}` and {more} more."),
    };
    let scope = clip(scope, MAX_REQUESTED_CHARS);
    AnswerReason::new("scope_matches_nothing", format!("No {what} matches the scope `{scope}`. {hint}"))
}

/// A symbol that a search found, best first
#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    #[serde(flatten)]
    pub symbol: ListedSymbol,
    pub end_line: i64,
    /// Only where the rest does not say it, as for the `db::orders` of a table
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualified_name: Option<String>,
    pub signature: String,
    pub docstring: String,
    pub summary: String,
    pub community_id: Option<String>,
    pub metrics_json: String,
    pub score: f64,
}

impl AsRef<ListedSymbol> for SearchHit {
    fn as_ref(&self) -> &ListedSymbol {
        &self.symbol
    }
}

impl From<LocateHit> for SearchHit {
    fn from(LocateHit { node, score }: LocateHit) -> Self {
        let symbol = ListedSymbol::from(&node);
        Self {
            end_line: node.end_line,
            qualified_name: symbol.id.is_some().then_some(node.qualified_name),
            signature: node.signature,
            docstring: node.docstring,
            summary: node.summary,
            community_id: node.community_id,
            metrics_json: node.metrics_json,
            symbol,
            score,
        }
    }
}

/// What a search found, of which `hits` can be a part.
#[derive(Debug)]
pub struct Located {
    pub hits: Vec<SearchHit>,
    pub total: usize,
    pub unknown_kind: Option<AnswerReason>,
}

pub fn locate(store: &GraphStore, query: &str, kind_name: Option<&str>, limit: usize) -> Result<Located> {
    let kind = kind_name.map(NodeKind::parse);
    Ok(Located {
        hits: store.locate(query, kind.as_ref(), limit)?.into_iter().map(SearchHit::from).collect(),
        total: store.count_matches(query, kind.as_ref())?,
        unknown_kind: unknown_kind(kind_name),
    })
}

/// Why no node has the `kind` that was asked for, if there is no such kind.
fn unknown_kind(kind: Option<&str>) -> Option<AnswerReason> {
    let kind = kind.filter(|kind| NodeKind::parse(kind) == NodeKind::Unknown)?;
    let valid: Vec<&str> = NodeKind::KNOWN.iter().map(NodeKind::as_str).collect();
    let kind = clip(kind, MAX_REQUESTED_CHARS);
    Some(AnswerReason::new("unknown_kind", format!("There is no kind `{kind}`. Valid are `{}`.", valid.join("`, `"))))
}

/// What a node says about itself. Its path is left out, because all nodes of a file share it.
fn own_words(n: &Node) -> HashSet<String> {
    let scope = n.qualified_name.split_once("::").map_or("", |(_, scope)| scope);
    words(&[n.name.as_str(), scope, &n.signature, &n.docstring].join(" "))
}

/// Lower-case words, with `saveOrderRecord` as three. Whole words, so `ENG-14` is not `ENG-142`.
fn words(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut word = String::new();
    let mut prev = ' ';
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let starts_word = c.is_uppercase()
            && (!prev.is_uppercase() || chars.peek().is_some_and(|next| next.is_lowercase()));
        if (starts_word || !c.is_alphanumeric()) && !word.is_empty() {
            out.insert(std::mem::take(&mut word));
        }
        if c.is_alphanumeric() {
            word.extend(c.to_lowercase());
        }
        prev = c;
    }
    if !word.is_empty() {
        out.insert(word);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_with(nodes: &[(&str, NodeKind, &str, &str)]) -> (tempfile::TempDir, GraphStore) {
        let dir = tempfile::tempdir().unwrap();
        let mut store = GraphStore::open(&dir.path().join("graph.db")).unwrap();
        let nodes: Vec<Node> = nodes
            .iter()
            .map(|(id, kind, name, doc)| {
                let mut n = Node::new(*id, kind.clone(), *name, *id, "a.ts", 1, 1);
                n.docstring = doc.to_string();
                n
            })
            .collect();
        store.upsert_nodes(&nodes).unwrap();
        (dir, store)
    }

    fn unresolved(store: &GraphStore, query: &str, rank: KindRank) -> UnresolvedTarget {
        resolve_target(store, query, rank).unwrap_err().downcast().unwrap()
    }

    #[test]
    fn words_are_split_like_identifiers() {
        let of = |text: &str| {
            let mut w: Vec<String> = words(text).into_iter().collect();
            w.sort();
            w
        };
        assert_eq!(of("saveOrderRecord"), ["order", "record", "save"]);
        assert_eq!(of("HTTPServer e2e_run LARK-88"), ["88", "e2e", "http", "lark", "run", "server"]);
        assert!(of(" -- ").is_empty());
    }

    #[test]
    fn exact_names_win_and_name_the_others() {
        let (_dir, store) = store_with(&[
            ("ui::1", NodeKind::UiSurface, "checkout", ""),
            ("fn::1", NodeKind::Function, "Checkout", ""),
            ("fn::2", NodeKind::Function, "checkoutAll", "checkout of all"),
        ]);
        let hit = resolve_target(&store, "CHECKOUT", code_first).unwrap();
        assert_eq!((hit.node.id.as_str(), hit.matched.matched_by), ("fn::1", MatchedBy::Exact));
        assert_eq!(hit.matched.other_candidates.len(), 1);
        assert_eq!(hit.matched.other_candidates[0].id, "ui::1");
    }

    #[test]
    fn a_search_hit_must_be_the_only_one_with_every_word() {
        let (_dir, store) = store_with(&[
            ("fn::1", NodeKind::Function, "payNow", ""),
            ("fn::2", NodeKind::Function, "refundPayment", "Returns the money"),
            ("fn::3", NodeKind::Function, "refundOrder", ""),
        ]);
        let hit = resolve_target(&store, "refund money", code_first).unwrap();
        assert_eq!((hit.node.id.as_str(), hit.matched.matched_by), ("fn::2", MatchedBy::Search));

        let both = unresolved(&store, "refund", code_first);
        assert_eq!((both.status, both.candidates_total), (UnresolvedStatus::Ambiguous, 2));

        let none = unresolved(&store, "pay later", code_first);
        assert_eq!(none.status, UnresolvedStatus::NotFound);
        assert!(none.candidates.iter().any(|c| c.name == "payNow"), "{none}");
        for empty in ["", "  ", "?!"] {
            assert_eq!(unresolved(&store, empty, code_first).status, UnresolvedStatus::NotFound);
        }
    }

    #[test]
    fn a_ticket_number_is_not_a_prefix_and_other_kinds_are_refused() {
        let only_tickets: KindRank = |k| (*k == NodeKind::Ticket).then_some(0);
        let (_dir, store) = store_with(&[
            ("ticket::ENG-142", NodeKind::Ticket, "ENG-142", ""),
            ("fn::1", NodeKind::Function, "eng", ""),
        ]);
        assert_eq!(resolve_target(&store, "eng-142", only_tickets).unwrap().node.name, "ENG-142");
        assert_eq!(unresolved(&store, "ENG-14", only_tickets).status, UnresolvedStatus::NotFound);
        assert_eq!(unresolved(&store, "fn::1", only_tickets).status, UnresolvedStatus::NotFound);
    }
}

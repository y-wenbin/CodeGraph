//! Calls that could be to a symbol, but that nothing links to it.

use crate::answer::AnswerReason;
use anyhow::Result;
use cartographer_parser::lang::family_of;
use cartographer_store::{GraphStore, Node, NodeKind, UnresolvedCall, UnresolvedReason};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Calls to the name of a symbol that are without a link, so its list of callers can have gaps.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnresolvedCalls {
    pub total: usize,
    pub by_reason: BTreeMap<String, usize>,
    /// Where the first of them are, with the name that is used there if an import gives another one
    pub examples: Vec<String>,
    /// More calls to the name, on something that comes from a library or the language. Not in `total`.
    pub library_calls: usize,
}

impl UnresolvedCalls {
    /// `None` if there are none for any of `targets`. A call has only a name, so it counts for every
    /// symbol that has this name and that its language can call.
    pub fn to<'a>(
        store: &GraphStore,
        targets: impl IntoIterator<Item = &'a Node>,
        max_examples: usize,
    ) -> Result<Option<Self>> {
        let mut calls: BTreeSet<UnresolvedCall> = BTreeSet::new();
        for target in targets {
            if !target.kind.is_code_symbol() || matches!(target.kind, NodeKind::Module | NodeKind::Test) {
                continue;
            }
            let family = family_of(&target.file_path);
            calls.extend(store.unresolved_calls_to(&target.name)?.into_iter().filter(|call| {
                let is_same_family = family_of(&call.file_path) == family;
                call.caller_id != target.id
                    && is_same_family == (call.reason != UnresolvedReason::CrossLanguage)
            }));
        }
        let (library, own): (Vec<_>, Vec<_>) = calls.into_iter().partition(|c| c.reason.is_library());
        let mut by_reason = BTreeMap::new();
        for call in &own {
            *by_reason.entry(call.reason.as_str().to_string()).or_default() += 1;
        }
        let found = Self {
            total: own.len(),
            by_reason,
            examples: own.iter().take(max_examples).map(place).collect(),
            library_calls: library.len(),
        };
        Ok((found != Self::default()).then_some(found))
    }

    /// Why a list of callers can have gaps. `called` stands for the names of the targets.
    pub(crate) fn reason(&self, called: &str) -> Option<AnswerReason> {
        let noun = if self.total == 1 { "call" } else { "calls" };
        let message =
            format!("{} {noun} to {called} could not be linked to a symbol, so callers may be missing.", self.total);
        (self.total > 0).then(|| AnswerReason::new("unresolved_calls", message))
    }
}

/// `src/a.ts:3`, and what the call is written as there if that is not the name of the symbol.
fn place(call: &UnresolvedCall) -> String {
    let alias = if call.declared_as.is_some() { format!(" (as `{}`)", call.target_name) } else { String::new() };
    format!("{}:{}{alias}", call.file_path, call.line)
}

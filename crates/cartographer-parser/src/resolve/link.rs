//! Links, and how one is picked from what a name can mean.

use crate::guess::{ONE_OF_SEVERAL, WEAK_EVIDENCE};
use crate::lang::{family_of, Language};
use crate::symbols::{Scope, Symbol};
use cartographer_store::{Edge, EdgeKind, FileRefRecord, Provenance, UnresolvedReason};

pub(super) const CERTAIN_IN_FILE: f64 = 0.95;
const CERTAIN_IN_IMPORT: f64 = 0.90;

pub(super) struct Link<'a> {
    pub symbol: Symbol<'a>,
    provenance: Provenance,
    confidence: f64,
}

impl<'a> Link<'a> {
    pub fn certain(symbol: Symbol<'a>, src_file: &str) -> Self {
        let confidence = if symbol.file == src_file { CERTAIN_IN_FILE } else { CERTAIN_IN_IMPORT };
        Self { symbol, provenance: Provenance::AstExtracted, confidence }
    }

    pub fn guess((symbol, confidence): (Symbol<'a>, f64)) -> Self {
        Self { symbol, provenance: Provenance::Inferred, confidence }
    }

    pub fn is_certain(&self) -> bool {
        self.provenance == Provenance::AstExtracted
    }

    pub fn edge(&self, r: &FileRefRecord, kind: EdgeKind) -> Edge {
        Edge::new(r.src_id.clone(), self.symbol.id, kind, self.provenance.clone(), self.confidence, r.line)
    }

    /// From the symbol that was found to `id`
    pub fn edge_to(&self, id: &str, kind: EdgeKind, line: i64) -> Edge {
        Edge::new(self.symbol.id, id, kind, self.provenance.clone(), self.confidence, line)
    }
}

/// Why there is no link
pub(super) struct Miss<'a> {
    pub reason: UnresolvedReason,
    /// What the import that the call goes through says the symbol is really called
    pub declared_as: Option<&'a str>,
}

impl From<UnresolvedReason> for Miss<'_> {
    fn from(reason: UnresolvedReason) -> Self {
        Self { reason, declared_as: None }
    }
}

pub(super) type Found<'a> = Result<Link<'a>, Miss<'a>>;
/// Symbols that a name can mean, and whether that is certain
pub(super) type Candidates<'a> = Vec<(Symbol<'a>, bool)>;
/// Types, and whether it is certain that they are the right ones
pub(super) type Owners<'a> = Vec<(Scope<'a>, bool)>;

/// `found` through something else, which has to be certain too.
pub(super) fn through<T>(is_certain: bool, found: impl IntoIterator<Item = (T, bool)>) -> impl Iterator<Item = (T, bool)> {
    found.into_iter().map(move |(found, certain)| (found, certain && is_certain))
}

pub(super) fn as_owners<'a>(types: Candidates<'a>) -> Owners<'a> {
    types.into_iter().map(|(s, is_certain)| (s.as_scope(), is_certain)).collect()
}

/// Without the guesses, if anything is certain.
pub(super) fn only_certain(mut candidates: Candidates) -> Candidates {
    if candidates.iter().any(|(_, is_certain)| *is_certain) {
        candidates.retain(|(_, is_certain)| *is_certain);
    }
    candidates.sort_by_key(|(s, _)| s.id);
    candidates.dedup_by_key(|(s, _)| s.id);
    candidates
}

/// [`pick`] for what an import gives the called name to. A link always goes to what the call names, so that a
/// reader finds it in the line.
pub(super) fn pick_called<'a>(candidates: &Candidates<'a>, name: &str, src_file: &str) -> Found<'a> {
    let same_name: Candidates = candidates.iter().filter(|(s, _)| s.name == name).copied().collect();
    match candidates.first() {
        Some((other, _)) if same_name.is_empty() => {
            Err(Miss { reason: UnresolvedReason::OtherSymbol, declared_as: Some(other.name) })
        }
        _ => pick(&same_name, src_file),
    }
}

/// The one candidate that `src_file` can use. When nothing tells several apart the first by id is used and
/// marked `Ambiguous`, so a guess is never reported as an extracted fact.
pub(super) fn pick<'a>(candidates: &[(Symbol<'a>, bool)], src_file: &str) -> Found<'a> {
    // `#include` pastes the whole text of a file, with all that is private in it
    let is_usable = |(s, is_certain): &&(Symbol, bool)| {
        s.is_usable_from(src_file) || (*is_certain && family_of(src_file) == Some(Language::C))
    };
    let mut usable: Vec<_> = candidates.iter().filter(is_usable).collect();
    // TypeScript can have an interface and a function of one name
    if usable.iter().any(|(s, _)| !s.is_type()) {
        usable.retain(|(s, _)| !s.is_type());
    }
    let (symbol, is_certain) = usable.iter().min_by_key(|(s, _)| s.id).ok_or(UnresolvedReason::UnexportedTarget)?;
    Ok(match (usable.len(), is_certain) {
        (1, true) => Link::certain(*symbol, src_file),
        (1, false) => Link::guess((*symbol, WEAK_EVIDENCE)),
        _ => Link { symbol: *symbol, provenance: Provenance::Ambiguous, confidence: ONE_OF_SEVERAL },
    })
}

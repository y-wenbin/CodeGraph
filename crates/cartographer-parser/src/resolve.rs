//! Links between files, and from calls to what they call.
//!
//! A link is certain, with a confidence of 0.90 or more, when the source says what the name means there: what
//! encloses the call, what the file imports, or whose method it is. All else is a guess below that (see
//! [`crate::guess`]), or no link. Whatever happens to a call, it becomes a link or an [`UnresolvedCall`].

mod bindings;
mod calls;
mod language;
mod link;
mod types;

use crate::imports::SourceFiles;
use crate::lang::{family_of, Language};
use crate::refs::of_kind;
use crate::rust_modules::RustModules;
use crate::symbols::{Scope, Symbols};
use bindings::Binding;
use cartographer_store::{Edge, EdgeKind, FileRefRecord, Node, NodeKind, UnresolvedCall};
use link::Owners;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub use crate::refs::parsed_file_to_refs;
pub(crate) use language::is_language_global;

/// What the references between files resolve to. Every `call` is in one of the two.
#[derive(Debug, Default)]
pub struct Resolution {
    pub edges: Vec<Edge>,
    pub unresolved: Vec<UnresolvedCall>,
}

/// Resolves cross-file edges directly from persisted `FileRefRecord` rows (zero re-parsing).
pub fn resolve_cross_file_refs(all_nodes: &[Node], refs: &[FileRefRecord]) -> Resolution {
    let mut resolver = Resolver::new(all_nodes, refs);
    let mut edges = resolver.link_imports(of_kind(refs, "import"));
    edges.extend(resolver.link_parents(all_nodes, of_kind(refs, "heritage")));
    for r in of_kind(refs, "member") {
        if let Some(owner) = resolver.extended_type(Scope::of_id(&r.src_id, &r.file_path), &r.target_name) {
            edges.push(owner.edge_to(&r.src_id, EdgeKind::Contains, r.line));
        }
    }

    // Calls, and TESTS where a test calls something that is not a test
    let mut unresolved = Vec::new();
    for r in of_kind(refs, "call") {
        match resolver.resolve_call(r) {
            Ok(link) => {
                edges.push(link.edge(r, EdgeKind::Calls));
                if r.flags & !FileRefRecord::LOCAL != 0 && *link.symbol.kind != NodeKind::Test {
                    edges.push(link.edge(r, EdgeKind::Tests));
                }
            }
            Err(miss) => unresolved.push(UnresolvedCall {
                file_path: r.file_path.clone(),
                caller_id: r.src_id.clone(),
                target_name: r.target_name.clone(),
                declared_as: miss.declared_as.map(str::to_string),
                line: r.line,
                reason: miss.reason,
            }),
        }
    }
    Resolution { edges: strongest(edges), unresolved }
}

/// The best of the links that one line has to the same symbol: `a.save(); other.save();`
fn strongest(mut edges: Vec<Edge>) -> Vec<Edge> {
    let key = |e: &Edge| (e.src_id.clone(), e.dst_id.clone(), e.kind.as_str(), e.line);
    edges.sort_by_cached_key(|e| (key(e), std::cmp::Reverse((e.confidence * 100.0) as i64)));
    edges.dedup_by(|a, b| (&a.src_id, &a.dst_id, &a.kind, a.line) == (&b.src_id, &b.dst_id, &b.kind, b.line));
    edges
}

/// How many parents above a type are searched, which also ends circles
const MAX_ANCESTORS: usize = 16;

struct Resolver<'a> {
    symbols: Symbols<'a>,
    files: SourceFiles<'a>,
    rust_modules: RustModules<'a>,
    /// What an import calls something, in the file, module or function that the import is in
    bindings: HashMap<(Scope<'a>, &'a str), Vec<Binding<'a>>>,
    /// Modules whose whole content is imported, such as with `use a::*` and `#include`, and whether the import
    /// certainly means that module. Ordered, so the same sources always resolve to the same edges.
    open_imports: HashMap<Scope<'a>, BTreeMap<Scope<'a>, bool>>,
    /// Files whose types a file can come across
    known_files: HashMap<&'a str, BTreeSet<&'a str>>,
    default_exports: HashMap<&'a str, &'a str>,
    /// The real names of what is imported under another one from a place that could not be found
    names_without_file: HashMap<(Scope<'a>, &'a str), &'a str>,
    /// Names that come from outside of the project
    library_names: HashSet<(Scope<'a>, &'a str)>,
    /// The parent types of each type, and whether they are certain
    parents: HashMap<Scope<'a>, Owners<'a>>,
    /// Types with a parent that is not in the project
    has_unknown_parent: HashSet<Scope<'a>>,
    /// The type of each field, or `None` if the code gives it several
    fields: HashMap<(Scope<'a>, &'a str), Option<&'a str>>,
    /// The type that a function says it returns
    returns: HashMap<&'a str, &'a str>,
}

impl<'a> Resolver<'a> {
    fn new(all_nodes: &'a [Node], refs: &'a [FileRefRecord]) -> Self {
        let symbols = Symbols::new(all_nodes, refs);
        let files = SourceFiles::new(all_nodes, refs);
        let rust_files = files.paths().filter(|path| family_of(path) == Some(Language::Rust));
        let modules = all_nodes.iter().filter(|n| n.kind == NodeKind::Module && family_of(&n.file_path) == Some(Language::Rust));

        let mut fields: HashMap<_, (Option<&str>, bool)> = HashMap::new();
        for r in of_kind(refs, "field") {
            let Some(owner) = symbols.enclosing_type(Scope::of_id(&r.src_id, &r.file_path)) else { continue };
            let (type_path, is_declared) = (Some(r.extra.as_str()).filter(|path| !path.is_empty()), r.flags != 0);
            let known = fields.entry((owner, r.target_name.as_str())).or_insert((type_path, is_declared));
            // A stated type holds for every value, and two values can have different ones
            if is_declared && !known.1 {
                *known = (type_path, true);
            } else if is_declared == known.1 && known.0 != type_path {
                known.0 = None;
            }
        }

        Self {
            rust_modules: RustModules::new(rust_files, modules.map(|n| Scope::of_id(&n.id, &n.file_path))),
            symbols,
            files,
            bindings: HashMap::new(),
            open_imports: HashMap::new(),
            known_files: HashMap::new(),
            default_exports: of_kind(refs, "default").map(|r| (r.file_path.as_str(), r.target_name.as_str())).collect(),
            names_without_file: HashMap::new(),
            library_names: HashSet::new(),
            parents: HashMap::new(),
            has_unknown_parent: HashSet::new(),
            fields: fields.into_iter().map(|(field, (type_path, _))| (field, type_path)).collect(),
            returns: of_kind(refs, "returns").map(|r| (r.src_id.as_str(), r.extra.as_str())).collect(),
        }
    }
}

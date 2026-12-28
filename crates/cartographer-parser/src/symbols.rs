//! The symbols of a project by name and place, and which of them a file can use.

use crate::lang::{family_of, Language};
use crate::refs::of_kind;
use cartographer_store::{FileRefRecord, Node, NodeKind, UnresolvedReason};
use std::collections::{HashMap, HashSet};

/// Which files can use a symbol.
#[derive(Clone, Copy)]
pub(crate) enum Reach<'a> {
    AllFiles,
    Below(&'a str),
    OwnFolder,
    OwnFile,
}

/// What a symbol is declared in, which decides how code can name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holder {
    File,
    Module,
    Function,
    Type,
    /// A value that code can change: an object literal, or a type's or module's property with a function in it
    Object,
}

/// A place in a file: `GraphStore::open` in `src/store.rs`, or empty for the file itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Scope<'a> {
    pub file: &'a str,
    pub path: &'a str,
}

impl<'a> Scope<'a> {
    pub fn of_file(file: &'a str) -> Self {
        Self { file, path: "" }
    }

    pub fn of_id(id: &'a str, file: &'a str) -> Self {
        let path = id.split_once("::").and_then(|(_, rest)| rest.strip_prefix(file)).unwrap_or("");
        // The second symbol of a name has its line in the id
        let path = path.split("@L").next().unwrap_or(path).trim_start_matches("::");
        Self { file, path }
    }

    /// What `node` is declared in
    fn around(node: &'a Node) -> Self {
        let scope = Self::of_id(&node.id, &node.file_path);
        Self { path: scope.path.strip_suffix(node.name.as_str()).unwrap_or("").trim_end_matches("::"), ..scope }
    }

    pub fn last(&self) -> &'a str {
        last_step(self.path)
    }

    pub fn outer(self) -> Option<Self> {
        (!self.path.is_empty()).then(|| Self { path: self.path.rsplit_once("::").map_or("", |(outer, _)| outer), ..self })
    }

    /// The scope itself and all around it, the innermost first
    pub fn enclosing(self) -> impl Iterator<Item = Scope<'a>> {
        std::iter::successors(Some(self), |scope| scope.outer())
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Symbol<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub file: &'a str,
    pub kind: &'a NodeKind,
    pub reach: Reach<'a>,
    /// `GraphStore` for `method::src/store.rs::GraphStore::open`
    pub scope: Scope<'a>,
    pub holder: Holder,
}

impl<'a> Symbol<'a> {
    pub fn is_type(&self) -> bool {
        // Of the modules, only Ruby's are here
        is_type(self.kind) || *self.kind == NodeKind::Module
    }

    /// Whether an import can bring it into another file
    pub fn is_importable(&self) -> bool {
        matches!(self.holder, Holder::File | Holder::Module)
    }

    /// Whether it is called on something: `x.save()`
    pub fn is_member(&self) -> bool {
        matches!(self.holder, Holder::Type | Holder::Object)
    }

    pub fn as_scope(&self) -> Scope<'a> {
        Scope::of_id(self.id, self.file)
    }

    pub fn is_usable_from(&self, src_file: &str) -> bool {
        match self.reach {
            Reach::AllFiles => true,
            Reach::Below(folder) => {
                self.file == src_file || src_file.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
            }
            Reach::OwnFolder => parent_folder(self.file) == parent_folder(src_file),
            Reach::OwnFile => self.file == src_file,
        }
    }

    /// Why this can't be what `src_file` means, although the name fits.
    pub fn refusal(&self, src_file: &str) -> Option<UnresolvedReason> {
        if family_of(self.file) != family_of(src_file) {
            Some(UnresolvedReason::CrossLanguage)
        } else if !self.is_usable_from(src_file) {
            Some(UnresolvedReason::UnexportedTarget)
        } else {
            None
        }
    }
}

pub(crate) struct Symbols<'a> {
    by_file: HashMap<&'a str, HashMap<&'a str, Vec<Symbol<'a>>>>,
    by_name: HashMap<&'a str, Vec<Symbol<'a>>>,
    /// What the symbols that hold others are. A type from another file is not here.
    holders: HashMap<Scope<'a>, Holder>,
    /// Where a type of this name has members, by the name alone
    type_scopes: HashMap<&'a str, Vec<Scope<'a>>>,
    /// Methods of a class itself and not of its objects
    statics: HashSet<&'a str>,
}

impl<'a> Symbols<'a> {
    pub fn new(all_nodes: &'a [Node], refs: &'a [FileRefRecord]) -> Self {
        let private: HashMap<&str, &str> = of_kind(refs, "private").map(|r| (r.src_id.as_str(), r.extra.as_str())).collect();
        let properties: HashSet<&str> = of_kind(refs, "property").map(|r| r.src_id.as_str()).collect();
        let mut holders = HashMap::new();
        for n in all_nodes.iter().filter(|n| n.kind.is_code_symbol()) {
            let holder = match n.kind {
                NodeKind::Module => Holder::Module,
                _ if is_type(&n.kind) => Holder::Type,
                _ => Holder::Function,
            };
            let known = holders.entry(Scope::of_id(&n.id, &n.file_path)).or_insert(holder);
            if holder == Holder::Type {
                *known = holder;
            }
        }

        let mut by_file: HashMap<&str, HashMap<&str, Vec<_>>> = HashMap::new();
        let mut by_name: HashMap<&str, Vec<_>> = HashMap::new();
        let mut type_scopes: HashMap<&str, Vec<Scope>> = HashMap::new();
        for n in all_nodes {
            let file = n.file_path.as_str();
            let family = family_of(file);
            // Tables, routes, UI and product nodes can't be called or extended, although a table `snapshots` is
            // named like a function. A module can't be called, and only Ruby's can be a parent.
            if !n.kind.is_code_symbol() || (n.kind == NodeKind::Module && family != Some(Language::Ruby)) {
                continue;
            }
            let scope = Scope::around(n);
            let holder = match holders.get(&scope) {
                _ if properties.contains(n.id.as_str()) => Holder::Object,
                Some(holder) => *holder,
                None if scope.path.is_empty() => Holder::File,
                None => Holder::Type,
            };
            // `new Cart()` names the class, which stands for its constructor too
            let is_constructor = matches!(family, Some(Language::C | Language::Java | Language::CSharp)) && scope.last() == n.name;
            if holder == Holder::Type && is_constructor && !is_type(&n.kind) {
                continue;
            }
            let reach = match private.get(n.id.as_str()) {
                Some(&"") => Reach::OwnFile,
                Some(folder) => Reach::Below(folder),
                // A Go name with a lowercase letter belongs to its package, which is one folder
                None if family == Some(Language::Go) && !n.name.starts_with(char::is_uppercase) => Reach::OwnFolder,
                None => Reach::AllFiles,
            };
            if holder == Holder::Type {
                let scopes = type_scopes.entry(scope.last()).or_default();
                if !scopes.contains(&scope) {
                    scopes.push(scope);
                }
            }
            let symbol = Symbol { id: &n.id, name: &n.name, file, kind: &n.kind, reach, scope, holder };
            by_file.entry(file).or_default().entry(&n.name).or_default().push(symbol);
            by_name.entry(&n.name).or_default().push(symbol);
        }
        let statics = of_kind(refs, "static").map(|r| r.src_id.as_str()).collect();
        Self { by_file, by_name, holders, type_scopes, statics }
    }

    pub fn named(&self, name: &str) -> &[Symbol<'a>] {
        self.by_name.get(name).map_or(&[], Vec::as_slice)
    }

    pub fn in_file(&self, file: &str, name: &str) -> &[Symbol<'a>] {
        self.by_file.get(file).and_then(|names| names.get(name)).map_or(&[], Vec::as_slice)
    }

    pub fn types_in_file<'s>(&'s self, file: &str, name: &str) -> impl Iterator<Item = Symbol<'a>> + use<'s, 'a> {
        self.in_file(file, name).iter().filter(|s| s.is_type()).copied()
    }

    /// What stands directly in `scope`
    pub fn declared_in(&self, scope: Scope<'a>, name: &str) -> impl Iterator<Item = Symbol<'a>> + '_ {
        self.in_file(scope.file, name).iter().filter(move |s| s.scope == scope).copied()
    }

    /// The types of one name in the languages that can use each other's
    pub fn types(&self, name: &str, family: Option<Language>) -> impl Iterator<Item = Symbol<'a>> + '_ {
        self.named(name).iter().filter(move |s| s.is_type() && family_of(s.file) == family).copied()
    }

    /// The bodies, `impl`s and extensions outside of `owner` that can belong to the same type
    pub fn other_parts(&self, owner: Scope<'a>) -> impl Iterator<Item = Scope<'a>> + '_ {
        let family = family_of(owner.file);
        let scopes = self.type_scopes.get(owner.last()).into_iter().flatten().copied();
        scopes.filter(move |scope| *scope != owner && family_of(scope.file) == family)
    }

    /// A type whose methods are here can be declared in another file, like that of a Rust `impl`.
    pub fn is_type_scope(&self, scope: Scope<'a>) -> bool {
        !scope.path.is_empty() && self.holders.get(&scope).is_none_or(|holder| *holder == Holder::Type)
    }

    pub fn is_module(&self, scope: Scope<'a>) -> bool {
        scope.path.is_empty() || self.holders.get(&scope) == Some(&Holder::Module)
    }

    pub fn enclosing_type(&self, scope: Scope<'a>) -> Option<Scope<'a>> {
        scope.enclosing().find(|scope| self.is_type_scope(*scope))
    }

    pub fn is_static(&self, symbol: &Symbol) -> bool {
        self.statics.contains(symbol.id)
    }
}

pub(crate) fn is_type(kind: &NodeKind) -> bool {
    matches!(kind, NodeKind::Class | NodeKind::Interface | NodeKind::Struct | NodeKind::Trait | NodeKind::Enum)
}

/// `Cart` for `shop::Cart`
pub(crate) fn last_step(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path)
}

/// Whether the last parts of `path` are `end`: `src/a/b` ends in `a/b`, but `src/aa/b` does not.
pub(crate) fn ends_in(path: &str, end: &str, separator: &str) -> bool {
    path.strip_suffix(end).is_some_and(|start| start.is_empty() || start.ends_with(separator))
}

pub(crate) fn parent_folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

pub(crate) fn strip_ext(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(stem, _)| stem)
}

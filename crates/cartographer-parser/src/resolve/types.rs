//! Which types a name, a field or a receiver has, and what those types and their parents hold.

use super::calls::Receiver;
use super::language::{has_implicit_this, objects_hold_functions};
use super::link::{as_owners, pick, through, Candidates, Found, Link, Owners};
use super::{Resolver, MAX_ANCESTORS};
use crate::guess::guess;
use crate::heritage::Relation;
use crate::lang::{family_of, Language};
use crate::symbols::{ends_in, last_step, parent_folder, Holder, Scope, Symbol};
use cartographer_store::{Edge, EdgeKind, FileRefRecord, Node, UnresolvedReason};
use std::collections::{BTreeSet, HashSet};

impl<'a> Resolver<'a> {
    pub(super) fn link_parents(&mut self, all_nodes: &'a [Node], heritage: impl Iterator<Item = &'a FileRefRecord>) -> Vec<Edge> {
        let ids: HashSet<&str> = all_nodes.iter().map(|n| n.id.as_str()).collect();
        let mut edges = Vec::new();
        for r in heritage {
            // An `impl` or an extension can be in another file than its type
            let child = Scope::of_id(&r.src_id, &r.file_path);
            let declared = if ids.contains(r.src_id.as_str()) { None } else { self.extended_type(child, child.path) };
            let here = Scope { path: child.last(), ..child };
            let children = BTreeSet::from([declared.as_ref().map_or(child, |link| link.symbol.as_scope()), here]);
            let Ok(link) = self.resolve_parent(r) else {
                self.has_unknown_parent.extend(children);
                continue;
            };
            let child_id = declared.as_ref().map_or(r.src_id.as_str(), |link| link.symbol.id);
            if link.symbol.id != child_id {
                let kind = match r.flags {
                    flags if flags == Relation::Extends as i64 => Some(EdgeKind::Extends),
                    flags if flags == Relation::Implements as i64 => Some(EdgeKind::Implements),
                    _ => None,
                };
                edges.extend(kind.map(|kind| Edge { src_id: child_id.to_string(), ..link.edge(r, kind) }));
                for child in children {
                    self.parents.entry(child).or_default().push((link.symbol.as_scope(), link.is_certain()));
                }
            }
        }
        edges
    }

    /// The type that a class or `impl` names as its parent.
    fn resolve_parent(&self, r: &'a FileRefRecord) -> Found<'a> {
        let scope = Scope::of_id(&r.src_id, &r.file_path);
        let types = self.types_named(scope, &r.target_name);
        if !types.is_empty() {
            return pick(&types, &r.file_path);
        }
        if self.is_library(scope, r.target_name.split("::").next().unwrap_or("")) {
            return Err(UnresolvedReason::ExternalModule.into());
        }
        let named = self.symbols.named(last_step(&r.target_name));
        let types: Vec<Symbol<'a>> = named.iter().filter(|s| s.is_type()).copied().collect();
        if types.is_empty() {
            return Err(UnresolvedReason::ExternalModule.into());
        }
        Ok(Link::guess(guess(r, None, &types)?))
    }

    /// The type that `path` means where an `impl`, an extension, a receiver or `Type::method` adds something to it
    /// from outside. `None` unless that is certain.
    pub(super) fn extended_type(&self, scope: Scope<'a>, path: &'a str) -> Option<Link<'a>> {
        let (family, name) = (family_of(scope.file), last_step(path));
        let everywhere = |fits: &dyn Fn(&Symbol) -> bool| -> Candidates<'a> {
            self.symbols.types(name, family).filter(|s| s.as_scope().path == name && fits(s)).map(|s| (s, true)).collect()
        };
        let mut types = match family {
            Some(Language::Go) => everywhere(&|s| parent_folder(s.file) == parent_folder(scope.file)),
            Some(Language::Swift) => everywhere(&|_| true),
            Some(Language::Rust) => self.types_named(scope, path),
            // `shop::Cart::add` is in no other `Cart`
            _ => {
                let mut types = self.types_named(scope, name);
                types.retain(|(s, _)| family != Some(Language::C) || ends_in(s.as_scope().path, path, "::"));
                types
            }
        };
        types.retain(|(s, _)| s.file != scope.file || scope.enclosing().any(|around| around == s.scope));
        pick(&types, scope.file).ok().filter(Link::is_certain)
    }

    /// The types that the receiver of a call can have. None if the source does not tell.
    pub(super) fn types_of(&self, receiver: &Receiver<'a>, caller: Scope<'a>) -> Owners<'a> {
        let own_type = self.symbols.enclosing_type(caller);
        let mut types: Owners = match (receiver.root, receiver.type_path) {
            (_, Some(path)) => self.types_at(caller, path),
            (_, None) if receiver.is_local => return Vec::new(),
            ("this" | "Self", _) => own_type.map(|own| (own, true)).into_iter().collect(),
            ("super", _) if !receiver.is_path => own_type.map(|own| self.parents_of(own)).unwrap_or_default(),
            ("", _) => return Vec::new(),
            (root, _) => {
                // `shop.Cart.open()`, unless a field of the own type is called like that
                let of_field = || caller.enclosing().filter(|scope| self.symbols.is_type_scope(*scope)).find_map(|own| self.field(own, root));
                if let Some(types) = of_field().filter(|_| !receiver.is_path && has_implicit_this(family_of(caller.file))) {
                    types
                } else {
                    let whole = [&[root], receiver.fields.as_slice()].concat().join("::");
                    let types = self.symbol_types(caller, &whole);
                    if !types.is_empty() {
                        return as_owners(types);
                    }
                    as_owners(self.types_named(caller, root))
                }
            }
        };
        for field in &receiver.fields {
            let of_field = types.iter().flat_map(|(owner, is_certain)| through(*is_certain, self.field(*owner, field).unwrap_or_default()));
            types = of_field.collect();
        }
        types
    }

    /// The types with a path that is only known here, such as the text of a whole receiver
    fn symbol_types(&self, scope: Scope<'a>, path: &str) -> Candidates<'a> {
        let (owner, name) = path.rsplit_once("::").unwrap_or(("", path));
        let known = self.symbols.named(name).first();
        known.map_or(Vec::new(), |known| self.types_in(scope, owner, known.name))
    }

    /// The types that a declaration in `scope` states: `Cart`, `*Cart` or `Cart::open()` for what that returns.
    fn types_at(&self, scope: Scope<'a>, path: &'a str) -> Owners<'a> {
        let path = path.trim_start_matches('*');
        let Some((owner, function)) = path.strip_suffix("()").and_then(|call| call.rsplit_once("::")) else {
            return as_owners(self.types_named(scope, path));
        };
        let owners = self.types_named(scope, owner).into_iter();
        let functions = owners.flat_map(|(s, is_certain)| through(is_certain, self.members(s.as_scope(), function, false)));
        let returned = functions.filter_map(|(s, is_certain)| Some((s.scope, *self.returns.get(s.id)?, is_certain)));
        returned.flat_map(|(scope, path, is_certain)| through(is_certain, self.types_at(scope, path))).collect()
    }

    /// The types of the field `name`. `None` without such a field.
    fn field(&self, owner: Scope<'a>, name: &str) -> Option<Owners<'a>> {
        let found = self.up_from(owner, MAX_ANCESTORS, &|scope| {
            let field = self.fields.get_key_value(&(scope, name));
            field.map(|((scope, _), type_path)| (*scope, *type_path)).into_iter().collect()
        });
        let is_known = !found.is_empty();
        let types = found.into_iter().flat_map(|((scope, type_path), is_certain)| {
            through(is_certain, type_path.map(|path| self.types_at(scope, path)).unwrap_or_default())
        });
        is_known.then(|| types.collect())
    }

    /// What a type or one of its parents declares as `name`. A static method is none of an object's.
    pub(super) fn members(&self, owner: Scope<'a>, name: &str, is_instance: bool) -> Candidates<'a> {
        let found = self.up_from(owner, MAX_ANCESTORS, &|scope| {
            let own: Vec<Symbol<'a>> = self.symbols.declared_in(scope, name).collect();
            if is_instance && own.iter().all(|s| self.symbols.is_static(s)) { Vec::new() } else { own }
        });
        // Code can put another function into a property, also over a method
        let is_replaced = |s: &Symbol<'a>| {
            s.holder == Holder::Object || (objects_hold_functions(family_of(s.file)) && self.fields.contains_key(&(owner, name)))
        };
        found.into_iter().map(|(s, is_certain)| (s, is_certain && !is_replaced(&s))).collect()
    }

    /// What `look` finds in a type, or else in its parents, and whether it is certainly that.
    fn up_from<T>(&self, owner: Scope<'a>, depth: usize, look: &dyn Fn(Scope<'a>) -> Vec<T>) -> Vec<(T, bool)> {
        let own = look(owner);
        if !own.is_empty() {
            return own.into_iter().map(|found| (found, true)).collect();
        }
        if self.is_only_type(owner) {
            let elsewhere: Vec<T> = self.symbols.other_parts(owner).flat_map(look).collect();
            if !elsewhere.is_empty() {
                return elsewhere.into_iter().map(|found| (found, true)).collect();
            }
        }
        if depth == 0 {
            return Vec::new();
        }
        let mut inherited: Vec<Vec<(T, bool)>> = Vec::new();
        for (parent, is_certain) in self.parents_of(owner) {
            let found = self.up_from(parent, depth - 1, look);
            if !found.is_empty() {
                inherited.push(through(is_certain, found).collect());
            }
        }
        // The order of the parents decides between them, and one that is not in the project can have it too
        let family = family_of(owner.file);
        let is_mixed = matches!(family, Some(Language::Python | Language::Ruby)) && self.has_unknown_parent.contains(&owner);
        let is_doubtful = inherited.len() > 1 || is_mixed;
        through(!is_doubtful, inherited.into_iter().flatten()).collect()
    }

    pub(super) fn parents_of(&self, owner: Scope<'a>) -> Owners<'a> {
        let declaration = self.declarations_of(owner).next().filter(|_| self.is_only_type(owner));
        let scopes = BTreeSet::from_iter(declaration.into_iter().chain([owner]));
        scopes.iter().filter_map(|scope| self.parents.get(scope)).flatten().copied().collect()
    }

    fn declarations_of(&self, owner: Scope<'a>) -> impl Iterator<Item = Scope<'a>> + '_ {
        self.symbols.types(owner.last(), family_of(owner.file)).map(|s| s.as_scope())
    }

    /// Whether an `impl`, an extension or the source of a C++ class surely belongs to the type of its name.
    fn is_only_type(&self, owner: Scope<'a>) -> bool {
        self.declarations_of(owner).take(2).count() <= 1
    }

    /// The types that `path` means in `scope`: declared around it or in the file, or imported.
    fn types_named(&self, scope: Scope<'a>, path: &'a str) -> Candidates<'a> {
        let (owner, name) = path.rsplit_once("::").unwrap_or(("", path));
        self.types_in(scope, owner, name)
    }

    fn types_in(&self, scope: Scope<'a>, owner: &str, name: &'a str) -> Candidates<'a> {
        if owner.is_empty() { self.types_called(scope, name) } else { self.types_at_path(scope, owner, name) }
    }

    fn types_called(&self, scope: Scope<'a>, name: &'a str) -> Candidates<'a> {
        if matches!(name, "Self" | "this") {
            let Some(own) = self.symbols.enclosing_type(scope) else { return Vec::new() };
            let mut types: Candidates = self.symbols.types(own.last(), family_of(own.file)).map(|s| (s, true)).collect();
            // An `impl` can be in another file than its type
            if types.len() > 1 || types.iter().any(|(s, _)| s.as_scope() == own) {
                types.retain(|(s, _)| s.as_scope() == own);
            }
            return types;
        }
        for around in scope.enclosing() {
            let mut types: Candidates = self.symbols.declared_in(around, name).filter(Symbol::is_type).map(|s| (s, true)).collect();
            if types.is_empty() {
                types = self.imported(around, scope, name, |s| !self.is_in_own_package(scope.file, name, s));
                types.retain(|(s, _)| s.is_type());
            }
            if !types.is_empty() {
                return types;
            }
            if self.library_names.contains(&(around, name)) || (family_of(scope.file) == Some(Language::Rust) && self.symbols.is_module(around)) {
                return Vec::new();
            }
        }
        // The body of a type or namespace somewhere else in the file
        let in_file: Candidates = self.symbols.in_file(scope.file, name).iter().filter(|s| s.is_type()).map(|s| (*s, false)).collect();
        if !in_file.is_empty() {
            return in_file;
        }
        self.symbols.types(name, family_of(scope.file)).filter(|s| self.is_in_package(scope.file, s)).map(|s| (s, false)).collect()
    }

    /// `Cart` in `shop::Cart`, where `shop` is a module, a namespace or another type.
    fn types_at_path(&self, scope: Scope<'a>, owner: &str, name: &'a str) -> Candidates<'a> {
        let mut found: Candidates = self.in_module(scope, &format!("{owner}::"), name);
        if found.is_empty() {
            let owners = self.symbol_types(scope, owner);
            let inner = owners.iter().flat_map(|(s, certain)| self.symbols.declared_in(s.as_scope(), name).map(move |s| (s, *certain)));
            found = inner.collect();
        }
        if found.is_empty() && family_of(scope.file) == Some(Language::C) {
            // Whatever the file includes comes with its namespaces
            let opened = self.open_imports.get(&Scope::of_file(scope.file)).into_iter().flatten();
            let files = opened.map(|(module, is_certain)| (module.file, *is_certain)).chain([(scope.file, true)]);
            let named = files.flat_map(|(file, is_certain)| self.symbols.in_file(file, name).iter().map(move |s| (*s, is_certain)));
            found = named.filter(|(s, _)| ends_in(s.scope.path, owner, "::")).collect();
        }
        found.retain(|(s, _)| s.is_type());
        found
    }
}

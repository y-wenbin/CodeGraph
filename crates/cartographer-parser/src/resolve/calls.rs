//! What a call means: the symbol that is certain or probable, or why there is none.

use super::language::{has_dynamic_types, has_implicit_this, is_language_global, objects_hold_functions};
use super::link::{only_certain, pick, pick_called, through, Candidates, Found, Link, Miss, Owners};
use super::{Resolver, MAX_ANCESTORS};
use crate::guess::{belongs_to, guess, is_builtin_method, is_named_like, names_a_type};
use crate::lang::{family_of, Language};
use crate::symbols::{last_step, Holder, Scope, Symbol};
use cartographer_store::{FileRefRecord, NodeKind, UnresolvedReason};

/// What a method is called on, see [`crate::callee`].
pub(super) struct Receiver<'a> {
    /// `shop::Cart` for `shop::Cart.save()`, or empty for a value without a name
    pub root: &'a str,
    /// The type of the variable `root`, or of a value without a name
    pub type_path: Option<&'a str>,
    /// `items`, `first` for `cart.items.first.save()`
    pub fields: Vec<&'a str>,
    /// `Cart::` and not `cart.`
    pub is_path: bool,
    pub is_local: bool,
}

impl<'a> Receiver<'a> {
    fn of(r: &'a FileRefRecord) -> Self {
        let mut parts = r.extra.split('.');
        let first = parts.next().unwrap_or("");
        // `cart:shop::Cart`, but `shop::Cart` alone
        let typed = first.split_once(':').filter(|(name, rest)| !name.is_empty() && !rest.starts_with(':'));
        let (root, type_path) = typed.map_or((first, None), |(root, type_path)| (root, Some(type_path)));
        Self {
            root: root.trim_end_matches("::").trim_matches(')'),
            type_path,
            fields: parts.collect(),
            is_path: type_path.is_none() && root.ends_with("::"),
            is_local: r.flags & FileRefRecord::LOCAL != 0,
        }
    }

    /// A variable, or the result of a call
    fn is_value(&self) -> bool {
        self.is_local || self.root.is_empty()
    }

    /// The name that says most about it: the last one, but React keeps the value of a ref in `current`.
    fn last_name(&self) -> &'a str {
        let field = self.fields.iter().rev().find(|field| **field != "current");
        field.copied().unwrap_or_else(|| last_step(self.root))
    }
}

impl<'a> Resolver<'a> {
    pub(super) fn resolve_call(&self, r: &'a FileRefRecord) -> Found<'a> {
        let caller = Scope::of_id(&r.src_id, &r.file_path);
        if r.extra.is_empty() { self.resolve_plain(r, caller) } else { self.resolve_on_receiver(r, caller) }
    }

    /// `save()`: what encloses the call, the methods of the own type where they need no `this`, or an import.
    fn resolve_plain(&self, r: &'a FileRefRecord, caller: Scope<'a>) -> Found<'a> {
        let (src_file, name, family) = (r.file_path.as_str(), r.target_name.as_str(), family_of(&r.file_path));
        if r.flags & FileRefRecord::LOCAL != 0 {
            return Err(UnresolvedReason::OtherSymbol.into());
        }
        if name == "super" && family != Some(Language::Python) {
            return self.parent_constructor(caller);
        }
        let has_implicit_this = has_implicit_this(family);
        for scope in caller.enclosing() {
            let declared: Candidates = match self.symbols.is_type_scope(scope) {
                false => self.symbols.declared_in(scope, name).filter(|s| s.holder != Holder::Object).map(|s| (s, true)).collect(),
                true if has_implicit_this => self.members(scope, name, false),
                true => Vec::new(),
            };
            if !declared.is_empty() {
                return pick(&declared, src_file);
            }
            let mut imported = self.imported(scope, caller, name, |s| !s.is_type() || !self.is_in_own_package(src_file, name, s));
            let is_library = self.library_names.contains(&(scope, name));
            if !imported.is_empty() {
                // Python tries one import and then the other
                imported.iter_mut().for_each(|(_, is_certain)| *is_certain &= !is_library);
                return pick_called(&imported, name, src_file);
            }
            if let Some(real) = self.names_without_file.get(&(scope, name)) {
                let declared_as = Some(*real).filter(|real| !self.symbols.named(real).is_empty());
                return Err(Miss { reason: UnresolvedReason::OtherSymbol, declared_as });
            }
            if is_library {
                return Err(UnresolvedReason::ExternalModule.into());
            }
            if family == Some(Language::Rust) && self.symbols.is_module(scope) {
                break;
            }
        }
        let named = self.others_named(r);
        if named.is_empty() || is_language_global(family, name) {
            return Err(UnresolvedReason::ExternalModule.into());
        }
        let candidates: Vec<Symbol<'a>> = named.into_iter().filter(|s| has_implicit_this || !s.is_member()).collect();
        if candidates.is_empty() {
            return Err(UnresolvedReason::OtherSymbol.into());
        }
        Ok(Link::guess(guess(r, None, &candidates)?))
    }

    /// `super()` runs the constructor of the parent, which the parent stands for.
    fn parent_constructor(&self, caller: Scope<'a>) -> Found<'a> {
        let parents = self.symbols.enclosing_type(caller).map(|own| self.parents_of(own)).unwrap_or_default();
        let types = parents.iter().flat_map(|(parent, is_certain)| {
            let outer = parent.outer().unwrap_or(*parent);
            self.symbols.declared_in(outer, parent.last()).filter(Symbol::is_type).map(|s| (s, *is_certain))
        });
        // An interface has no constructor
        let classes: Candidates = types.filter(|(s, _)| *s.kind == NodeKind::Class).collect();
        if classes.is_empty() { Err(UnresolvedReason::ExternalModule.into()) } else { pick(&classes, caller.file) }
    }

    /// Everything called like the callee but the caller itself. A function that calls itself says so in a way that
    /// proves it.
    fn others_named(&self, r: &'a FileRefRecord) -> Vec<Symbol<'a>> {
        self.symbols.named(&r.target_name).iter().filter(|s| s.id != r.src_id).copied().collect()
    }

    /// `Cart.open()`, `cart.save()`, `store.save()` with a module `store`, or `cart.items.save()`.
    fn resolve_on_receiver(&self, r: &'a FileRefRecord, caller: Scope<'a>) -> Found<'a> {
        let (src_file, name) = (r.file_path.as_str(), r.target_name.as_str());
        let receiver = Receiver::of(r);

        // `assert.equal()` is not the project's own `equal`, not even one in the same file
        let origin = if receiver.is_value() { receiver.type_path.unwrap_or("") } else { receiver.root };
        let origin = origin.trim_start_matches('*').split("::").next().unwrap_or("");
        if self.is_library(caller, origin) {
            return Err(UnresolvedReason::ExternalModule.into());
        }
        if !receiver.is_local && receiver.type_path.is_none() {
            let in_module = self.in_module(caller, &r.extra, name);
            if !in_module.is_empty() {
                return pick_called(&in_module, name, src_file);
            }
        }
        // Outside of a type it stands for the module or the main object
        let is_this = matches!(receiver.root, "this" | "Self") && receiver.fields.is_empty();
        if is_this && self.symbols.enclosing_type(caller).is_none() {
            return self.resolve_plain(r, caller);
        }
        let types = self.types_of(&receiver, caller);
        let members = self.members_on(&receiver, &types, name, family_of(src_file));
        if members.is_empty() { self.resolve_without_member(r, &receiver, &types) } else { pick(&members, src_file) }
    }

    /// The methods `name` of the types that a receiver can have.
    fn members_on(&self, receiver: &Receiver<'a>, types: &Owners<'a>, name: &str, family: Option<Language>) -> Candidates<'a> {
        // `Cart.save()` and `this.save()` can mean a static method too
        let is_instance = receiver.type_path.is_some() || !receiver.fields.is_empty();
        // Without fixed types, a variable may hold a list later, and an `Arc` can be cloned itself
        let is_pointer = receiver.type_path.is_some_and(|path| path.starts_with('*') || path.ends_with("()"));
        let is_doubtful = is_builtin_method(name) && (is_pointer || (receiver.is_local && has_dynamic_types(family)));
        let members = types.iter().flat_map(|(owner, is_certain)| through(*is_certain && !is_doubtful, self.members(*owner, name, is_instance)));
        only_certain(members.collect())
    }

    /// A call of something that none of the receiver's known `types` has.
    fn resolve_without_member(&self, r: &'a FileRefRecord, receiver: &Receiver<'a>, types: &Owners<'a>) -> Found<'a> {
        let family = family_of(&r.file_path);
        let mut named = self.others_named(r);
        if named.is_empty() {
            return Err(UnresolvedReason::ExternalModule.into());
        }
        if receiver.root == "super" && !receiver.is_path && receiver.fields.is_empty() {
            return Err(if types.is_empty() { UnresolvedReason::ExternalModule } else { UnresolvedReason::OtherSymbol }.into());
        }
        // Neither a module nor a type
        if receiver.is_value() {
            named.retain(|s| !self.symbols.is_static(s) && (objects_hold_functions(family) || !s.is_importable()));
            if named.is_empty() {
                return Err(UnresolvedReason::OtherSymbol.into());
            }
        }
        if types.iter().any(|(_, is_certain)| *is_certain) {
            return self.resolve_below(r, types, &named);
        }
        // A type that the project doesn't have says less than the name of the variable
        let type_name = receiver.type_path.filter(|_| receiver.fields.is_empty()).map(last_step);
        let type_name = type_name.filter(|name| self.symbols.types(name, family).next().is_some());
        let receiver_name = type_name.unwrap_or_else(|| receiver.last_name());
        if let Some(found) = self.resolve_on_unknown(r, receiver_name, &named) {
            return found;
        }
        // `x.save()` is more likely to mean a method than a function
        if named.iter().any(Symbol::is_member) {
            named.retain(Symbol::is_member);
        }
        Ok(Link::guess(guess(r, Some(receiver_name), &named)?))
    }

    /// A method that the type of the receiver does not have itself: its subtypes can, and every value of the type
    /// can be one of those.
    fn resolve_below(&self, r: &'a FileRefRecord, types: &Owners<'a>, named: &[Symbol<'a>]) -> Found<'a> {
        let is_below = |s: &Symbol<'a>| {
            let mut above = vec![s.scope];
            for _ in 0..MAX_ANCESTORS {
                above = above.into_iter().flat_map(|scope| self.parents_of(scope)).map(|(parent, _)| parent).collect();
                if above.iter().any(|parent| types.iter().any(|(owner, _)| owner == parent)) {
                    return true;
                }
            }
            false
        };
        let below: Candidates = named.iter().filter(|s| s.is_member() && is_below(s)).map(|s| (*s, false)).collect();
        if !below.is_empty() {
            return pick(&below, &r.file_path);
        }
        // Go's types don't say which interfaces they implement, and extensions name the type that they extend
        let name = types.first().map_or("", |(owner, _)| owner.last());
        if is_builtin_method(&r.target_name) {
            return Err(UnresolvedReason::BuiltinMethod.into());
        }
        let is_similar =
            |s: &&Symbol<'a>| s.is_member() && is_named_like(s, name) && (s.scope.last() != name || s.refusal(&r.file_path).is_some());
        let similar: Vec<Symbol<'a>> = named.iter().filter(is_similar).copied().collect();
        if similar.is_empty() {
            return Err(UnresolvedReason::OtherSymbol.into());
        }
        Ok(Link::guess(guess(r, Some(name), &similar)?))
    }

    /// A method of an object whose type the source doesn't tell. The types that the file knows come first. `None`
    /// if none of them has the method.
    fn resolve_on_unknown(&self, r: &'a FileRefRecord, receiver: &str, named: &[Symbol<'a>]) -> Option<Found<'a>> {
        let (src_file, name) = (r.file_path.as_str(), r.target_name.as_str());
        let known_files = self.known_files.get(src_file);
        let is_known = |file: &str| file == src_file || known_files.is_some_and(|files| files.contains(file));
        let mut candidates: Vec<&Symbol<'a>> = named.iter().filter(|s| s.is_member() && is_known(s.file)).collect();
        let fits = |s: &Symbol| belongs_to(s, receiver) || is_named_like(s, receiver);
        if candidates.iter().any(|s| fits(s)) {
            candidates.retain(|s| fits(s));
        } else if names_a_type(family_of(src_file), receiver) || named.iter().any(|s| belongs_to(s, receiver)) {
            // `Cart::open()` and `cart.open()` are not the `open` of an imported `Shop`, if there is a `Cart`
            return None;
        }
        let first = candidates.first()?;
        // `items.push()` is rarely the project's own `push`, even next to it
        if is_builtin_method(name) && !belongs_to(first, receiver) {
            return Some(Err(UnresolvedReason::BuiltinMethod.into()));
        }
        let candidates: Candidates = candidates.into_iter().map(|s| (*s, false)).collect();
        Some(pick(&candidates, src_file))
    }
}

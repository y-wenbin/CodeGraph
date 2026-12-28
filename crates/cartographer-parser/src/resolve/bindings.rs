//! What the imports of a file bring in, and under which names. Which files an import means is decided in
//! [`crate::imports`] and [`crate::rust_modules`].

use super::language::is_language_global;
use super::link::{only_certain, through, Candidates, Owners, CERTAIN_IN_FILE};
use super::Resolver;
use crate::guess::WEAK_EVIDENCE;
use crate::imports::Matches;
use crate::lang::{family_of, Language};
use crate::parsed::file_node_id;
use crate::symbols::{parent_folder, strip_ext, Scope, Symbol};
use cartographer_store::{Edge, EdgeKind, FileRefRecord, Provenance};

/// How many files a name can be passed on through: `pub use`, `export ... from`, `__init__.py`
const MAX_REEXPORTS: usize = 4;

/// What a file calls something that it imports.
#[derive(Clone, Copy)]
pub(super) struct Binding<'a> {
    /// The name in `module`, `default`, or `*` for the module as a whole
    name: &'a str,
    module: Scope<'a>,
    is_certain: bool,
}

impl<'a> Resolver<'a> {
    pub(super) fn link_imports(&mut self, imports: impl Iterator<Item = &'a FileRefRecord>) -> Vec<Edge> {
        let mut edges = Vec::new();
        for r in imports {
            let src_file = r.file_path.as_str();
            let family = family_of(src_file);
            let here = Scope::of_id(&r.src_id, src_file);
            let names: Vec<(&str, &str)> = r
                .extra
                .split(',')
                .filter(|name| !name.is_empty())
                .map(|name| name.split_once('=').unwrap_or((name, name)))
                .collect();
            let is_library = self.files.is_library(src_file, r, |name| !self.symbols.named(name).is_empty());
            let matched = match family {
                Some(Language::Rust) => self.import_rust_path(here, &r.target_name, &names),
                _ if is_library => Matches::new(),
                _ => self.import_files(here, &r.target_name, &names),
            };
            if matched.is_empty() && is_library {
                // `import os.path` is used as `os.path.join()`
                self.library_names.extend(names.iter().map(|(local, _)| (here, local.split('.').next().unwrap_or(local))));
            } else if matched.is_empty() {
                let renamed = names.iter().filter(|(local, name)| local != name && !matches!(*name, "*" | "default"));
                self.names_without_file.extend(renamed.map(|(local, name)| ((here, *local), *name)));
            }
            for (&file, &is_certain) in matched.iter().filter(|(file, _)| **file != src_file) {
                let (provenance, confidence) =
                    if is_certain { (Provenance::AstExtracted, CERTAIN_IN_FILE) } else { (Provenance::Inferred, WEAK_EVIDENCE) };
                edges.push(Edge::new(file_node_id(src_file), file_node_id(file), EdgeKind::Imports, provenance, confidence, r.line));
                self.known_files.entry(src_file).or_default().insert(file);
            }
            if family == Some(Language::C) {
                self.expect_definitions_beside(src_file, &matched);
            }
        }
        self.know_declaring_files();
        edges
    }

    /// `use crate::price;` means the module `price`, and `use crate::price::total;` something in it.
    fn import_rust_path(&mut self, here: Scope<'a>, path: &'a str, names: &[(&'a str, &'a str)]) -> Matches<'a> {
        let Some((module, rest)) = self.rust_modules.find(self.module_around(here), path) else { return Matches::new() };
        for &(local, name) in names {
            match rest.as_slice() {
                [] if local == "*" => self.open(here, module, true),
                [] => self.bind(here, local, Binding { name: "*", module, is_certain: true }),
                [item] if name != "*" => self.bind(here, local, Binding { name: item, module, is_certain: true }),
                // The variants of an enum
                _ => {}
            }
        }
        Matches::from([(module.file, true)])
    }

    fn import_files(&mut self, here: Scope<'a>, spec: &'a str, names: &[(&'a str, &'a str)]) -> Matches<'a> {
        let family = family_of(here.file);
        let mut matched = self.files.find(here.file, spec);
        // `using static Shop.Util` names a class in a namespace
        if let Some((namespace, class)) = spec.rsplit_once('.').filter(|_| matched.is_empty() && family == Some(Language::CSharp)) {
            matched = self.files.find(here.file, namespace);
            matched.retain(|file, _| self.symbols.types_in_file(file, class).next().is_some());
        }
        for &(local, name) in names {
            // The class that a member is imported from: `a.Util` for `tally`, which Kotlin writes as `a.Util.tally`
            let class = spec.strip_suffix(name).and_then(|class| class.strip_suffix('.')).unwrap_or(spec);
            let class = class.rsplit('.').next().filter(|_| matches!(family, Some(Language::Java | Language::CSharp)));
            for (&file, &is_certain) in &matched {
                // A namespace that has a body is a scope of its own
                let namespace = if family == Some(Language::Php) { spec.rsplit_once('/').map_or("", |(path, _)| path) } else { spec };
                let own_scope = Scope { file, path: namespace };
                let has_body = matches!(family, Some(Language::CSharp | Language::Php)) && self.symbols.is_module(own_scope);
                let classes = class.into_iter().flat_map(|class| self.symbols.types_in_file(file, class)).map(|s| s.as_scope());
                let modules: Vec<Scope> = [Scope::of_file(file)].into_iter().chain(has_body.then_some(own_scope)).chain(classes).collect();
                for module in modules {
                    if local == "*" {
                        self.open(here, module, is_certain);
                    } else {
                        self.bind(here, local, Binding { name, module, is_certain });
                    }
                }
            }
        }
        // `from pkg import cart` can mean the file `pkg/cart.py`
        if family == Some(Language::Python) {
            for &(local, name) in names.iter().filter(|(_, name)| *name != "*") {
                let separator = if spec.ends_with('.') { "" } else { "." };
                let submodule = self.files.find(here.file, &format!("{spec}{separator}{name}"));
                for (file, _) in submodule.into_iter().filter(|(_, is_certain)| *is_certain) {
                    self.bind(here, local, Binding { name: "*", module: Scope::of_file(file), is_certain: true });
                    matched.insert(file, true);
                }
            }
        }
        matched
    }

    fn bind(&mut self, here: Scope<'a>, local: &'a str, binding: Binding<'a>) {
        self.bindings.entry((here, local)).or_default().push(binding);
    }

    fn open(&mut self, here: Scope<'a>, module: Scope<'a>, is_certain: bool) {
        if module != here {
            *self.open_imports.entry(here).or_default().entry(module).or_default() |= is_certain;
        }
    }

    /// Who imports `GraphStore` from `lib.rs` also knows `store.rs`, where it is declared.
    fn know_declaring_files(&mut self) {
        let mut found: Vec<(&'a str, &'a str)> = Vec::new();
        for ((here, _), bindings) in &self.bindings {
            for binding in bindings.iter().filter(|b| b.name != "*") {
                let declared = self.exported(binding.module, binding.name, MAX_REEXPORTS);
                found.extend(declared.iter().map(|(s, _)| (here.file, s.file)));
            }
        }
        for (src_file, file) in found.into_iter().filter(|(src_file, file)| src_file != file) {
            self.known_files.entry(src_file).or_default().insert(file);
        }
    }

    /// A C or C++ header only declares. What it declares is probably defined in the source file of the
    /// same name.
    fn expect_definitions_beside(&mut self, src_file: &'a str, headers: &Matches<'a>) {
        let is_beside = |path: &&str| headers.keys().any(|header| file_stem(header) == file_stem(path));
        let sources: Vec<&str> =
            self.files.paths().filter(|path| family_of(path) == Some(Language::C) && *path != src_file).filter(is_beside).collect();
        for source in sources {
            self.open(Scope::of_file(src_file), Scope::of_file(source), false);
            self.known_files.entry(src_file).or_default().insert(source);
        }
    }

    /// What the imports in `scope` itself bring in as `name`. `is_free` tells whether a name that comes with a whole
    /// module is not taken by something nearer.
    pub(super) fn imported(&self, scope: Scope<'a>, caller: Scope<'a>, name: &'a str, is_free: impl Fn(&Symbol<'a>) -> bool) -> Candidates<'a> {
        let is_python = family_of(scope.file) == Some(Language::Python);
        let named = self.bindings.get(&(scope, name)).map(|bindings| self.bound(bindings, name, MAX_REEXPORTS)).unwrap_or_default();
        // Python's `import *` leaves out names with an underscore, and replaces what was imported before
        if (!named.is_empty() && !is_python) || (is_python && name.starts_with('_')) {
            return named;
        }
        let opened = self.opened(scope, name, MAX_REEXPORTS).into_iter().filter(|(s, _)| is_free(s));
        let found = named.into_iter().chain(opened);
        // Without `using namespace`, a function of another namespace needs its path
        let is_visible = |s: &Symbol<'a>| {
            family_of(s.file) != Some(Language::C) || caller.enclosing().any(|around| around.path == s.scope.path)
        };
        only_certain(found.map(|(s, certain)| (s, certain && is_visible(&s))).collect())
    }

    /// What `scope` gets as `name` from modules that it imports as a whole
    fn opened(&self, scope: Scope<'a>, name: &str, depth: usize) -> Candidates<'a> {
        let opened = self.open_imports.get(&scope).into_iter().flatten();
        opened.flat_map(|(module, is_certain)| through(*is_certain, self.exported(*module, name, depth))).collect()
    }

    /// Whether the package of `src_file` has something of its own with the name of `imported`.
    pub(super) fn is_in_own_package(&self, src_file: &str, name: &str, imported: &Symbol<'a>) -> bool {
        let mut others = self.symbols.named(name).iter().filter(|s| s.id != imported.id && s.is_importable());
        !self.is_in_package(src_file, imported) && others.any(|s| self.is_in_package(src_file, s))
    }

    /// Whether a type is in the package of `src_file` and needs no import, as far as folders and namespaces tell.
    pub(super) fn is_in_package(&self, src_file: &str, symbol: &Symbol<'a>) -> bool {
        match family_of(src_file) {
            family if family_of(symbol.file) != family => false,
            Some(Language::Java | Language::Go | Language::Php) => parent_folder(symbol.file) == parent_folder(src_file),
            Some(Language::CSharp) => self.files.share_namespace(src_file, symbol.file),
            Some(Language::Swift) => true,
            _ => false,
        }
    }

    fn bound(&self, bindings: &[Binding<'a>], local: &str, depth: usize) -> Candidates<'a> {
        let found = bindings.iter().flat_map(|b| {
            let (name, is_known) = match b.name {
                "default" | "*" => match self.default_exports.get(b.module.file) {
                    Some(real) => (*real, true),
                    // Without a name for the default export, one of that name is as good a guess as any
                    None => (if b.name == "*" { "" } else { local }, false),
                },
                other => (other, true),
            };
            through(b.is_certain && is_known, self.exported(b.module, name, depth))
        });
        only_certain(found.collect())
    }

    /// What a module offers to others as `name`: its own, or from a module that it passes on. A class offers its
    /// members.
    fn exported(&self, module: Scope<'a>, name: &str, depth: usize) -> Candidates<'a> {
        if self.symbols.is_type_scope(module) {
            return self.members(module, name, false);
        }
        let family = || family_of(module.file);
        // The path of a file says nothing about the namespaces in it
        let is_whole_file = || module.path.is_empty() && !matches!(family(), Some(Language::Rust | Language::TypeScript | Language::CSharp));
        let own = self.symbols.in_file(module.file, name).iter().filter(|s| s.is_importable() && (s.scope == module || is_whole_file()));
        let own: Candidates = own.map(|s| (*s, true)).collect();
        if !own.is_empty() || depth == 0 {
            return own;
        }
        if let Some(((_, name), bindings)) = self.bindings.get_key_value(&(module, name)) {
            return self.bound(bindings, name, depth - 1);
        }
        // `using` and Java's imports are not passed on
        if matches!(family(), Some(Language::CSharp | Language::Java | Language::Go | Language::Swift)) {
            return Vec::new();
        }
        self.opened(module, name, depth - 1)
    }

    /// `name` in the module that `path` means: an imported one, or a Rust path such as `crate::price::`.
    pub(super) fn in_module(&self, caller: Scope<'a>, path: &str, name: &str) -> Candidates<'a> {
        let is_rust = family_of(caller.file) == Some(Language::Rust);
        let path = path.trim_end_matches("::");
        // `import shop.util` is used as `shop.util.tally()`
        let local = if is_rust { path.to_string() } else { path.replace("::", ".") };
        let mut modules: Owners = Vec::new();
        for scope in caller.enclosing() {
            let bindings = self.bindings.get(&(scope, local.as_str())).into_iter().flatten();
            modules.extend(bindings.filter(|b| b.name == "*").map(|b| (b.module, b.is_certain)));
            if !modules.is_empty() || (is_rust && self.symbols.is_module(scope)) {
                break;
            }
        }
        if modules.is_empty() && is_rust {
            modules.extend(self.rust_module(caller, path).map(|module| (module, true)));
        }
        let found = modules.into_iter().flat_map(|(module, is_certain)| through(is_certain, self.exported(module, name, MAX_REEXPORTS)));
        only_certain(found.collect())
    }

    /// The module of a path that can start with an imported one: `price::tax::` after `use crate::price;`
    fn rust_module(&self, caller: Scope<'a>, path: &str) -> Option<Scope<'a>> {
        let here = self.module_around(caller);
        let (first, rest) = path.split_once("::").unwrap_or((path, ""));
        let bound = caller.enclosing().take_while(|scope| scope.path.len() >= here.path.len()).find_map(|scope| {
            self.bindings.get(&(scope, first))?.iter().find(|b| b.name == "*").map(|b| b.module)
        });
        let from_import = format!("self::{rest}");
        let (from, path) = bound.map_or((here, path), |module| (module, from_import.as_str()));
        self.rust_modules.find(from, path).filter(|(_, rest)| rest.is_empty()).map(|(module, _)| module)
    }

    fn module_around(&self, scope: Scope<'a>) -> Scope<'a> {
        scope.enclosing().find(|scope| self.symbols.is_module(*scope)).unwrap_or(Scope::of_file(scope.file))
    }

    /// Whether `name` comes from a library or from the language itself at `scope`.
    pub(super) fn is_library(&self, scope: Scope<'a>, name: &str) -> bool {
        let is_imported = scope.enclosing().any(|around| self.library_names.contains(&(around, name)));
        is_imported || (is_language_global(family_of(scope.file), name) && self.symbols.named(name).is_empty())
    }
}

/// `cart` for `src/cart.rs`
fn file_stem(path: &str) -> &str {
    let name = strip_ext(path);
    name.rsplit('/').next().unwrap_or(name)
}

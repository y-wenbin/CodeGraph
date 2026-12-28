//! Reads one file into its symbols and what they refer to. Links to other files are left to [`crate::resolve`].

use crate::callee::{bare_ruby_call, callee, calls_in_macro, Callee};
use crate::declarations::{
    declared_name, declared_type_kind, function_name, function_value, has_test_attribute, is_function, is_method, type_keyword, type_name,
};
use crate::deep_stack::on_deep_stack;
use crate::exports::default_export_of;
use crate::heritage::{collect_types, parents_of, Parent, Relation};
use crate::import_syntax::{imports_of, imports_of_call, renamed_exports, Import};
use crate::lang::{is_test_file, is_test_symbol_name, Language};
use crate::rattle::without_proofs;
use crate::scope::{
    declare_after, declare_before, fields_of, is_type_parameter_list, returned_type_path, this_inside, type_parameters, type_path,
    variables_hide_functions, Local, Locals,
};
use crate::symbol_text::{docstring, signature, MAX_DOCSTRING_CHARS};
use crate::symbols::{is_type, strip_ext};
use crate::tree::{children, line_of, named_children, parse};
use crate::visibility::{collect_shared_names, visibility, Visibility};
use anyhow::{anyhow, Result};
use cartographer_store::{Edge, EdgeKind, FileRecord, Node, NodeKind, Provenance, UnreadCause, UnreadLines};
use std::collections::{BTreeSet, HashMap, HashSet};
use tree_sitter::Node as TsNode;

pub use crate::parsed::{
    file_node_id, FactKind, ParsedFile, PrivateSymbol, RawCall, RawFact, RawField, RawHeritage, RawImport, RawMember,
};
use crate::parsed::symbol_node_id;

/// Generated code can nest deeper than any stack allows: every `+` in `'a' + 'b' + ...` is one level.
const MAX_DEPTH: usize = 5_000;

pub fn parse_source_file(rel_path: &str, lang: Language, source: &str, mtime_ns: i64) -> Result<ParsedFile> {
    on_deep_stack(|| read_source_file(rel_path, lang, source, mtime_ns))
}

fn read_source_file(rel_path: &str, lang: Language, source: &str, mtime_ns: i64) -> Result<ParsedFile> {
    let (rust, contracts) = if lang == Language::Rattle { without_proofs(source) } else { Default::default() };
    let parsed_source = if lang == Language::Rattle { &rust } else { source };
    let tree = parse(lang, parsed_source).ok_or_else(|| anyhow!("tree-sitter failed to parse {rel_path}"))?;

    let content_hash = blake3::hash(source.as_bytes()).to_hex().to_string();
    let loc = source.lines().count() as i64;
    let file_id = file_node_id(rel_path);
    let name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    let mut file_node = Node::new(file_id.clone(), NodeKind::File, name, rel_path, rel_path, 1, loc.max(1));
    file_node.content_hash = content_hash.clone();
    let mut extractor = Extractor {
        rel_path,
        lang,
        source: parsed_source,
        contracts,
        out: ParsedFile {
            file: FileRecord {
                path: rel_path.to_string(),
                lang: lang.canonical_name().to_string(),
                content_hash,
                mtime_ns,
                loc,
                git_churn: 0,
                last_modified_ts: 0,
            },
            nodes: vec![file_node],
            local_edges: Vec::new(),
            imports: Vec::new(),
            calls: Vec::new(),
            heritage: Vec::new(),
            members: Vec::new(),
            facts: Vec::new(),
            fields: Vec::new(),
            private_symbols: Vec::new(),
            default_export: None,
            unread: None,
        },
        seen_ids: HashSet::from([file_id.clone()]),
        locals: Locals::default(),
        typed_calls: Vec::new(),
        has_known_this: true,
        unless_exported: Vec::new(),
        shared_names: HashSet::new(),
        is_js_module: false,
        scope_names: Vec::new(),
        owner_stack: vec![file_id],
        caller_stack: Vec::new(),
        in_test_scope: is_test_file(rel_path),
        type_parameters: Vec::new(),
        depth: 0,
        too_deep: BTreeSet::new(),
    };
    extractor.walk(tree.root_node());
    Ok(extractor.finish(tree.root_node()))
}

/// The lines that the grammar could not read, where symbols and calls can be missing.
fn lines_with_errors(root: TsNode) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    let mut to_visit = vec![root];
    while let Some(node) = to_visit.pop() {
        if node.is_error() || node.is_missing() {
            lines.extend(node.start_position().row..=node.end_position().row);
        } else if node.has_error() {
            to_visit.extend(children(node));
        }
    }
    lines
}

struct Extractor<'a> {
    rel_path: &'a str,
    lang: Language,
    source: &'a str,
    /// Rattle's, by line
    contracts: HashMap<i64, Vec<String>>,
    out: ParsedFile,
    seen_ids: HashSet<String>,
    locals: Locals<'a>,
    /// Calls on a variable whose type is known so far, with the index of the variable
    typed_calls: Vec<(usize, usize)>,
    /// `this` is an object of the innermost type that is a symbol
    has_known_this: bool,
    /// JavaScript and TypeScript symbols that are private if their names are not in `shared_names`
    unless_exported: Vec<PrivateSymbol>,
    shared_names: HashSet<&'a str>,
    /// Scripts without imports and exports share their names with each other
    is_js_module: bool,
    /// The names of the symbols around the current node
    scope_names: Vec<String>,
    /// The ids of the file and of those symbols, without a type that is only extended here
    owner_stack: Vec<String>,
    /// The functions among them, and whether each is a test
    caller_stack: Vec<(String, bool)>,
    /// The file is one of tests, or the current node is in a module of tests
    in_test_scope: bool,
    /// Of the types and functions around the current node
    type_parameters: Vec<&'a str>,
    depth: usize,
    /// The rows of what is nested deeper than [`MAX_DEPTH`]
    too_deep: BTreeSet<usize>,
}

impl<'a> Extractor<'a> {
    fn text(&self, node: TsNode<'a>) -> &'a str {
        &self.source[node.byte_range()]
    }

    /// Settles what only the whole file tells.
    fn finish(mut self, root: TsNode<'a>) -> ParsedFile {
        let mut unread = std::mem::take(&mut self.too_deep);
        let cause = if unread.is_empty() { UnreadCause::SyntaxErrors } else { UnreadCause::TooDeep };
        unread.extend(lines_with_errors(root));
        if let Some(first) = unread.first() {
            let unread = UnreadLines { first_line: first + 1, lines: unread.len(), cause };
            self.out.nodes[0].metrics_json = serde_json::json!({ "syntax_errors": unread }).to_string();
            self.out.unread = Some(unread);
        }
        self.settle_js_exports(root);
        self.settle_replaced_functions();
        self.out
    }

    /// Exports can come after what they export.
    fn settle_js_exports(&mut self, root: TsNode<'a>) {
        if self.is_js_module {
            let default = default_export_of(root, self.source).filter(|export| !export.local.is_empty());
            self.out.default_export = default.map(|export| (export.local, export.line)).or(self.out.default_export.take());
            self.unless_exported.retain(|s| !self.shared_names.contains(s.name.as_str()));
            self.out.private_symbols.append(&mut self.unless_exported);
        }
    }

    /// A function whose name gets another value is like a property: nobody can tell what a call runs.
    fn settle_replaced_functions(&mut self) {
        for name in std::mem::take(&mut self.locals.replaced) {
            let id = symbol_node_id(self.rel_path, &[], name, &NodeKind::Function);
            if self.seen_ids.contains(&id) {
                self.add_fact(&id, FactKind::Property, 1);
            }
        }
    }

    fn walk(&mut self, node: TsNode<'a>) {
        if self.lang.family() == Language::TypeScript {
            self.read_js_module_syntax(node);
        }
        if let Some(imports) = imports_of(self.lang, node, self.source) {
            self.is_js_module |= self.lang.family() == Language::TypeScript;
            self.add_imports(imports, line_of(node));
            return;
        }
        let is_symbol = self.read_module(node) || self.read_extension(node) || self.read_type(node) || self.read_function(node);
        if !is_symbol {
            self.read_call(node);
            self.walk_children(node);
        }
    }

    fn read_js_module_syntax(&mut self, node: TsNode<'a>) {
        collect_shared_names(node, self.source, &mut self.shared_names);
        match node.kind() {
            "export_statement" => {
                self.is_js_module = true;
                let own_name = self.rel_path.rsplit('/').next().unwrap_or(self.rel_path);
                self.add_imports(renamed_exports(node, self.source, own_name), line_of(node));
            }
            "assignment_expression" => {
                let target = node.child_by_field_name("left").map_or("", |left| self.text(left));
                if let Some(value) = node.child_by_field_name("right").filter(|v| target == "module.exports" && v.kind() == "identifier") {
                    self.out.default_export = Some((self.text(value).to_string(), line_of(value)));
                }
                self.is_js_module |= target.starts_with("module.exports") || target.starts_with("exports.");
            }
            _ => {}
        }
    }

    // Each of these returns whether it has read `node` with all that is in it.

    /// `mod cart { ... }`, `namespace Shop;`, and Ruby's `module Shop`
    fn read_module(&mut self, node: TsNode<'a>) -> bool {
        let name = match node.kind() {
            "mod_item" => node.child_by_field_name("name").map(|n| self.text(n).to_string()),
            "namespace_definition" | "internal_module" | "namespace_declaration" | "file_scoped_namespace_declaration" | "module" => {
                declared_name(node, self.source)
            }
            _ => None,
        };
        let Some(name) = name else { return false };
        let outer_test_scope = self.in_test_scope;
        if node.kind() == "mod_item" {
            self.in_test_scope |= name == "tests" || has_test_attribute(node, self.source);
            // `mod cart;` stands for a file
            if node.child_by_field_name("body").is_none() && !name.is_empty() {
                self.add_imports([Import::of_submodule(&name)], line_of(node));
            }
        }
        let id = self.add_symbol(NodeKind::Module, name.clone(), node);
        self.walk_body(id, name, node);
        self.in_test_scope = outer_test_scope;
        true
    }

    /// `impl Cart`, `impl Store for Cart`, and Swift's `extension Cart: Store`. What stands directly in one belongs
    /// to the type, which can be in another file.
    fn read_extension(&mut self, node: TsNode<'a>) -> bool {
        let (name, own_path, kind, parents) = match node.kind() {
            "impl_item" => {
                let named = node.child_by_field_name("type").map_or("", |n| self.text(n));
                // `Vec<T>` is the type `Vec`
                let own_path = named.split('<').next().unwrap_or(named).trim();
                let parent = node.child_by_field_name("trait").and_then(|n| type_path(self.text(n)));
                let parents = parent.into_iter().map(|type_path| Parent { type_path, relation: Relation::Implements }).collect();
                (type_name(named).to_string(), own_path.to_string(), NodeKind::Struct, parents)
            }
            "class_declaration" if self.lang == Language::Swift && type_keyword(node, self.source) == Some("extension") => {
                let name = declared_name(node, self.source).unwrap_or_default();
                (name.clone(), name, NodeKind::Class, parents_of(self.lang, node, self.source))
            }
            _ => return false,
        };
        if name.is_empty() {
            return false;
        }
        if !parents.is_empty() {
            let child_id = self.extended_type(&own_path, kind);
            self.add_parents(&child_id, parents, line_of(node));
        }
        let start = self.out.local_edges.len();
        self.scope_names.push(name);
        self.walk_children(node);
        self.scope_names.pop();
        let owner = self.owner_stack.last();
        let inside = self.out.local_edges[start..].iter().filter(|e| e.kind == EdgeKind::Contains && Some(&e.src_id) == owner);
        self.out.members.extend(inside.map(|e| RawMember { id: e.dst_id.clone(), type_path: own_path.clone(), line: e.line }));
        true
    }

    /// The type that an `impl` or an extension names. If that is in another file, an id with its path, which
    /// no symbol has.
    fn extended_type(&self, type_path: &str, kind: NodeKind) -> String {
        let declared = self.out.nodes.iter().find(|n| n.name == type_path && is_type(&n.kind));
        declared.map_or_else(|| symbol_node_id(self.rel_path, &[], type_path, &kind), |n| n.id.clone())
    }

    /// A type, or the traits that a PHP class uses
    fn read_type(&mut self, node: TsNode<'a>) -> bool {
        match node.kind() {
            // `use Auditable;` in a PHP class
            "use_declaration" if self.lang == Language::Php => {
                let mut traits = Vec::new();
                collect_types(node, self.source, Relation::UsesTrait, &mut traits);
                self.add_parents(&self.scope_id(), traits, line_of(node));
                return true;
            }
            // `typedef struct { ... } Vec2;`
            "type_definition" if self.lang.family() == Language::C => {
                let name = node.child_by_field_name("declarator").map_or("", |n| type_name(self.text(n)));
                if !name.is_empty() {
                    self.add_symbol(NodeKind::Struct, name.to_string(), node);
                }
                return !name.is_empty();
            }
            _ => {}
        }
        let Some(kind) = declared_type_kind(self.lang, node, self.source) else { return false };
        let Some(name) = declared_name(node, self.source) else { return false };
        let id = self.add_symbol(kind, name.clone(), node);
        self.add_parents(&id, parents_of(self.lang, node, self.source), line_of(node));
        self.walk_body(id, name, node);
        true
    }

    fn read_function(&mut self, node: TsNode<'a>) -> bool {
        if let Some(value) = function_value(self.lang, node, self.source, !self.caller_stack.is_empty()) {
            let is_test = is_test_symbol_name(value.name, self.in_test_scope, false);
            let id = self.add_function(value.name, is_test, value.is_property, node);
            if value.is_property {
                self.add_fact(&id, FactKind::Property, line_of(node));
            }
            self.walk_function(id, value.name.to_string(), is_test, value.function);
            return true;
        }
        if !is_function(node.kind()) {
            return false;
        }
        let Some((name, type_path)) = function_name(self.lang, node, self.source) else { return false };
        let is_test = is_test_symbol_name(&name, self.in_test_scope, has_test_attribute(node, self.source));
        self.scope_names.extend(type_path.clone());
        let id = self.add_function(&name, is_test, is_method(node.kind()) || !self.scope_names.is_empty(), node);
        self.add_facts(&id, node);
        self.walk_function(id.clone(), name, is_test, node);
        if let Some(type_path) = type_path {
            self.scope_names.pop();
            self.out.members.push(RawMember { id, type_path, line: line_of(node) });
        }
        true
    }

    fn add_function(&mut self, name: &str, is_test: bool, is_method: bool, node: TsNode<'a>) -> String {
        let kind = match is_method {
            _ if is_test => NodeKind::Test,
            true => NodeKind::Method,
            false => NodeKind::Function,
        };
        self.add_symbol(kind, name.to_string(), node)
    }

    fn read_call(&mut self, node: TsNode<'a>) {
        if let Some(imports) = imports_of_call(self.lang, node, self.source) {
            self.add_imports(imports, line_of(node));
            return;
        }
        match node.kind() {
            "macro_invocation" => calls_in_macro(node, self.source).into_iter().for_each(|call| self.add_call(call)),
            "identifier" if self.lang == Language::Ruby => {
                let call = bare_ruby_call(node, self.source).filter(|call| self.locals.find(call.name).is_none());
                call.into_iter().for_each(|call| self.add_call(call));
            }
            "call" if self.lang == Language::Ruby && self.is_mixin(node) => {
                let mut mixed_in = Vec::new();
                if let Some(modules) = node.child_by_field_name("arguments") {
                    collect_types(modules, self.source, Relation::Implements, &mut mixed_in);
                }
                self.add_parents(&self.scope_id(), mixed_in, line_of(node));
            }
            _ => callee(self.lang, node, self.source).into_iter().for_each(|call| self.add_call(call)),
        }
    }

    /// Ruby's `include Auditable`
    fn is_mixin(&self, call: TsNode<'a>) -> bool {
        let method = call.child_by_field_name("method").map_or("", |n| self.text(n));
        call.child_by_field_name("receiver").is_none() && matches!(method, "include" | "extend" | "prepend")
    }

    /// What is in the body of a type or module.
    fn walk_body(&mut self, id: String, name: String, body: TsNode<'a>) {
        self.owner_stack.push(id);
        self.scope_names.push(name);
        self.walk_children(body);
        self.scope_names.pop();
        self.owner_stack.pop();
    }

    fn walk_function(&mut self, id: String, name: String, is_test: bool, function: TsNode<'a>) {
        self.caller_stack.push((id.clone(), is_test));
        self.walk_body(id, name, function);
        self.caller_stack.pop();
    }

    fn walk_children(&mut self, node: TsNode<'a>) {
        if node.child_count() == 0 {
            return;
        }
        if self.depth == MAX_DEPTH {
            self.too_deep.extend(node.start_position().row..=node.end_position().row);
            return;
        }
        self.depth += 1;
        let outer = self.locals.enter(self.lang, node);
        let outer_this = self.has_known_this;
        self.has_known_this = this_inside(self.lang, node).unwrap_or(outer_this);
        declare_before(node, self.source, &mut self.locals);
        let mut cursor = node.walk();
        let outer_parameters = self.type_parameters.len();
        for child in node.named_children(&mut cursor) {
            if is_type_parameter_list(child) {
                self.type_parameters.extend(type_parameters(child, self.source));
            }
            self.walk(child);
        }
        self.has_known_this = outer_this;
        self.add_fields(node);
        declare_after(self.lang, node, self.source, &mut self.locals);
        self.forget_changed_types();
        let visible = self.locals.leave(self.lang, node, &outer);
        self.typed_calls.retain(|(_, local)| *local < visible);
        self.type_parameters.truncate(outer_parameters);
        self.depth -= 1;
    }

    /// `Item` in `save<Item>(item: Item)` can be any type, also where a class has that name.
    fn is_type_parameter(&self, type_path: &str) -> bool {
        let name = type_path.trim_start_matches('*').split("::").next();
        self.type_parameters.iter().any(|parameter| Some(*parameter) == name)
    }

    fn add_fields(&mut self, node: TsNode<'a>) {
        let is_through_this = matches!(node.kind(), "assignment" | "assignment_expression");
        if is_through_this && !self.has_known_this {
            return;
        }
        for field in fields_of(self.lang, node, self.source) {
            self.out.fields.push(RawField {
                owner_id: self.scope_id(),
                name: field.name.to_string(),
                type_path: field.type_path.filter(|path| !self.is_type_parameter(path)),
                is_declared: field.is_declared,
                line: line_of(node),
            });
        }
    }

    /// The calls before the second assignment went by a type that the variable does not always have.
    fn forget_changed_types(&mut self) {
        for changed in std::mem::take(&mut self.locals.changed) {
            for (call, _) in self.typed_calls.iter().filter(|(_, local)| *local == changed) {
                if let Some(receiver) = &mut self.out.calls[*call].receiver {
                    let root_end = receiver.find('.').unwrap_or(receiver.len());
                    let name_end = receiver.find(':').unwrap_or(root_end);
                    receiver.replace_range(name_end..root_end, "");
                }
            }
        }
    }

    /// The innermost symbol around the current node, or the file
    fn scope_id(&self) -> String {
        self.owner_stack.last().cloned().unwrap_or_else(|| file_node_id(self.rel_path))
    }

    fn add_symbol(&mut self, kind: NodeKind, name: String, node: TsNode<'a>) -> String {
        let (start_line, end_line) = (line_of(node), node.end_position().row as i64 + 1);
        let mut id = symbol_node_id(self.rel_path, &self.scope_names, &name, &kind);
        if !self.seen_ids.insert(id.clone()) {
            id = format!("{id}@L{start_line}");
            self.seen_ids.insert(id.clone());
        }
        let scope: String = self.scope_names.iter().map(|name| format!("{name}::")).collect();
        let qualified_name = format!("{}::{scope}{name}", strip_ext(self.rel_path));

        let mut symbol = Node::new(id.clone(), kind, name, qualified_name, self.rel_path, start_line, end_line);
        symbol.signature = signature(node, &symbol.kind, self.source);
        symbol.docstring = docstring(self.lang, node, self.source);
        let contracts: Vec<&str> =
            (start_line..=end_line).filter_map(|line| self.contracts.get(&line)).flatten().map(String::as_str).collect();
        if !contracts.is_empty() {
            let separator = if symbol.docstring.is_empty() { "" } else { " | " };
            let text = format!("{}{separator}[contracts] {}", symbol.docstring, contracts.join("; "));
            symbol.docstring = text.chars().take(MAX_DOCSTRING_CHARS).collect();
        }
        symbol.content_hash = blake3::hash(self.text(node).as_bytes()).to_hex().to_string();

        self.out.local_edges.push(Edge::new(self.scope_id(), id.clone(), EdgeKind::Contains, Provenance::AstExtracted, 1.0, start_line));
        let private = |within| PrivateSymbol { id: id.clone(), name: symbol.name.clone(), line: start_line, within };
        match visibility(self.lang, node, self.rel_path, !self.caller_stack.is_empty()) {
            Visibility::Open => {}
            Visibility::Private { within } => self.out.private_symbols.push(private(within)),
            Visibility::UnlessExported => self.unless_exported.push(private(String::new())),
        }
        self.out.nodes.push(symbol);
        id
    }

    fn add_imports(&mut self, imports: impl IntoIterator<Item = Import>, line: i64) {
        // The other languages load whole files, wherever that is written
        let is_scoped = matches!(self.lang.family(), Language::TypeScript | Language::Python | Language::Rust);
        let scope_id = if is_scoped { self.scope_id() } else { file_node_id(self.rel_path) };
        let imports = imports.into_iter().filter(|import| !import.specifier.is_empty());
        self.out.imports.extend(imports.map(|Import { specifier, bindings }| RawImport { scope_id: scope_id.clone(), specifier, bindings, line }));
    }

    fn add_parents(&mut self, child_id: &str, parents: Vec<Parent>, line: i64) {
        self.out.heritage.extend(parents.into_iter().map(|parent| RawHeritage {
            child_id: child_id.to_string(),
            parent_name: parent.type_path,
            relation: parent.relation,
            line,
        }));
    }

    fn add_fact(&mut self, id: &str, kind: FactKind, line: i64) {
        self.out.facts.push(RawFact { id: id.to_string(), kind, type_path: String::new(), line });
    }

    /// What a method's declaration says about how to call it and what that gives.
    fn add_facts(&mut self, id: &str, node: TsNode<'a>) {
        if node.kind() == "method_definition" {
            // An object literal and a class without a name are values like any other
            let owner = node.parent().and_then(|body| if body.kind() == "class_body" { body.parent() } else { Some(body) });
            if owner.is_some_and(|owner| owner.child_by_field_name("name").is_none()) {
                self.add_fact(id, FactKind::Property, line_of(node));
            }
            if children(node).any(|word| word.kind() == "static") {
                self.add_fact(id, FactKind::Static, line_of(node));
            }
        }
        if self.lang.family() == Language::Rust && !self.scope_names.is_empty() {
            let mut parameters = node.child_by_field_name("parameters").into_iter().flat_map(named_children);
            if !parameters.any(|parameter| named_children(parameter).any(|n| n.kind() == "self")) {
                self.add_fact(id, FactKind::Static, line_of(node));
            }
            let returned = node.child_by_field_name("return_type").and_then(|n| returned_type_path(self.text(n)));
            if let Some(type_path) = returned {
                self.out.facts.push(RawFact { id: id.to_string(), kind: FactKind::Returns, type_path, line: line_of(node) });
            }
        }
    }

    fn add_call(&mut self, callee: Callee<'a>) {
        let receiver = callee.receiver.map(|path| match path.split('.').next() {
            Some(root @ ("this" | "super")) if !self.has_known_this => format!("){}", &path[root.len()..]),
            _ => path,
        });
        let root = receiver.as_deref().map(|path| path.split('.').next().unwrap_or(path));
        let local = match root {
            Some(root) => self.locals.find(root),
            None => self.locals.find(callee.name).filter(|_| variables_hide_functions(self.lang)),
        };
        let is_local = local.is_some() || callee.is_variable;
        let receiver = match (receiver, local) {
            (Some(path), Some((variable, Local { name, type_path: Some(type_path), .. }))) if !self.is_type_parameter(type_path) => {
                self.typed_calls.push((self.out.calls.len(), variable));
                Some(format!("{name}:{type_path}{}", &path[name.len()..]))
            }
            (receiver, _) => receiver,
        };
        let function = self.caller_stack.last();
        let is_from_test = self.in_test_scope || function.is_some_and(|(_, is_test)| *is_test);
        let caller_id = function.map_or_else(|| self.scope_id(), |(id, _)| id.clone());
        self.out.calls.push(RawCall {
            caller_id,
            callee_name: callee.name.to_string(),
            receiver,
            is_local,
            line: callee.line,
            is_from_test,
        });
    }
}

use crate::lang::{is_test_file, is_test_symbol_name, Language};
use anyhow::{anyhow, Result};
use codegraph_store::{Edge, EdgeKind, FileRecord, Node, NodeKind, Provenance};
use std::collections::{HashMap, HashSet};
use tree_sitter::{Node as TsNode, Parser};

#[derive(Debug, Clone)]
pub struct RawImport {
    pub from_file: String,
    pub specifier: String,
    pub imported_names: Vec<String>,
    pub line: i64,
}

#[derive(Debug, Clone)]
pub struct RawCall {
    pub caller_id: String,
    pub caller_file: String,
    pub callee_name: String,
    pub receiver_hint: Option<String>,
    pub line: i64,
    pub is_from_test: bool,
}

#[derive(Debug, Clone)]
pub struct RawHeritage {
    pub child_id: String,
    pub child_file: String,
    pub parent_name: String,
    pub is_implements: bool,
    pub line: i64,
}

#[derive(Debug, Clone)]
pub struct ParsedFile {
    pub file: FileRecord,
    pub nodes: Vec<Node>,
    pub local_edges: Vec<Edge>,
    pub imports: Vec<RawImport>,
    pub calls: Vec<RawCall>,
    pub heritage: Vec<RawHeritage>,
}

pub fn file_node_id(rel_path: &str) -> String {
    format!("file::{rel_path}")
}

pub fn symbol_node_id(rel_path: &str, scope: &[String], name: &str, kind: &NodeKind) -> String {
    if scope.is_empty() {
        format!("{}::{rel_path}::{name}", kind.as_str())
    } else {
        format!("{}::{rel_path}::{}::{name}", kind.as_str(), scope.join("::"))
    }
}

pub fn parse_source_file(
    rel_path: &str,
    lang: Language,
    source: &str,
    mtime_ns: i64,
) -> Result<ParsedFile> {
    let mut parser = Parser::new();
    parser
        .set_language(&lang.ts_language())
        .map_err(|e| anyhow!("tree-sitter set_language failed for {:?}: {e}", lang))?;

    let (parse_buf, rattle_contracts) = if lang == Language::Rattle {
        let (norm, contracts) = normalize_rattle_source(source);
        (Some(norm), contracts)
    } else {
        (None, HashMap::new())
    };
    let effective_source = parse_buf.as_deref().unwrap_or(source);

    let tree = parser
        .parse(effective_source, None)
        .ok_or_else(|| anyhow!("tree-sitter failed to parse {rel_path}"))?;

    let content_hash = blake3::hash(source.as_bytes()).to_hex().to_string();
    let loc = source.lines().count() as i64;
    let file_record = FileRecord {
        path: rel_path.to_string(),
        lang: lang.canonical_name().to_string(),
        content_hash: content_hash.clone(),
        mtime_ns,
        loc,
        git_churn: 0,
        last_modified_ts: 0,
    };

    let f_id = file_node_id(rel_path);
    let fname = rel_path.rsplit('/').next().unwrap_or(rel_path);
    let mut file_node = Node::new(
        f_id.clone(),
        NodeKind::File,
        fname,
        rel_path,
        rel_path,
        1,
        loc.max(1),
    );
    file_node.content_hash = content_hash;

    let mut ctx = ExtractCtx {
        rel_path: rel_path.to_string(),
        lang,
        source: effective_source,
        rattle_contracts,
        in_test_file: is_test_file(rel_path),
        nodes: vec![file_node],
        seen_ids: HashSet::from([f_id.clone()]),
        local_edges: Vec::new(),
        imports: Vec::new(),
        calls: Vec::new(),
        heritage: Vec::new(),
        scope_names: Vec::new(),
        owner_stack: vec![f_id],
        caller_stack: Vec::new(),
        in_test_scope: is_test_file(rel_path),
    };

    ctx.walk(tree.root_node());

    Ok(ParsedFile {
        file: file_record,
        nodes: ctx.nodes,
        local_edges: ctx.local_edges,
        imports: ctx.imports,
        calls: ctx.calls,
        heritage: ctx.heritage,
    })
}

struct ExtractCtx<'a> {
    rel_path: String,
    lang: Language,
    source: &'a str,
    rattle_contracts: HashMap<i64, Vec<String>>,
    in_test_file: bool,
    nodes: Vec<Node>,
    seen_ids: HashSet<String>,
    local_edges: Vec<Edge>,
    imports: Vec<RawImport>,
    calls: Vec<RawCall>,
    heritage: Vec<RawHeritage>,
    scope_names: Vec<String>,
    owner_stack: Vec<String>,
    caller_stack: Vec<(String, bool)>,
    in_test_scope: bool,
}

impl<'a> ExtractCtx<'a> {
    fn text(&self, node: TsNode<'a>) -> &'a str {
        node.utf8_text(self.source.as_bytes()).unwrap_or("")
    }

    fn first_line(&self, node: TsNode<'a>) -> String {
        let raw = self.text(node);
        let line = raw.lines().next().unwrap_or("").trim();
        let trimmed: String = line.chars().take(160).collect();
        trimmed
    }

    fn extract_docstring(&self, node: TsNode<'a>) -> String {
        // Check preceding comment siblings
        let mut comments = Vec::new();
        let mut prev = node.prev_sibling();
        while let Some(p) = prev {
            let k = p.kind();
            if k.contains("comment") {
                let txt = self.text(p).trim();
                let cleaned = txt
                    .trim_start_matches("///")
                    .trim_start_matches("//!")
                    .trim_start_matches("//")
                    .trim_start_matches("/**")
                    .trim_start_matches("/*")
                    .trim_end_matches("*/")
                    .trim_start_matches('#')
                    .trim_start_matches('%')
                    .trim();
                if !cleaned.is_empty() {
                    comments.push(cleaned.to_string());
                }
                prev = p.prev_sibling();
            } else if k == "attribute_item" || k == "decorator" || k == "attribute_list" {
                prev = p.prev_sibling();
            } else {
                break;
            }
        }
        if !comments.is_empty() {
            comments.reverse();
            return comments.join(" ").chars().take(300).collect();
        }

        // Python docstring inside function/class body
        if self.lang == Language::Python {
            if let Some(body) = node.child_by_field_name("body") {
                if let Some(first) = body.named_child(0) {
                    if first.kind() == "expression_statement" {
                        if let Some(str_node) = first.named_child(0) {
                            if str_node.kind() == "string" {
                                let raw = self.text(str_node).trim();
                                let stripped = raw
                                    .trim_matches('"')
                                    .trim_matches('\'')
                                    .trim();
                                return stripped.chars().take(300).collect();
                            }
                        }
                    }
                }
            }
        }
        String::new()
    }

    fn has_preceding_test_attribute(&self, node: TsNode<'a>) -> bool {
        let mut prev = node.prev_sibling();
        while let Some(p) = prev {
            let k = p.kind();
            if k == "attribute_item" || k == "decorator" || k == "attribute_list" || k == "marker_annotation" {
                let txt = self.text(p).to_ascii_lowercase();
                if txt.contains("test") || txt.contains("fact") || txt.contains("theory") {
                    return true;
                }
                prev = p.prev_sibling();
            } else {
                break;
            }
        }
        // Check Java/C#/Swift/Kotlin/PHP modifiers or attributes for @Test / [Fact] / [Test]
        let mut cur = node.walk();
        for ch in node.children(&mut cur) {
            if matches!(
                ch.kind(),
                "modifiers" | "attribute_list" | "attribute_group" | "annotation" | "attribute"
            ) {
                let txt = self.text(ch).to_ascii_lowercase();
                if txt.contains("@test")
                    || txt.contains("[fact")
                    || txt.contains("[test")
                    || txt.contains("#[test")
                {
                    return true;
                }
            }
        }
        false
    }

    fn add_symbol(
        &mut self,
        kind: NodeKind,
        name: String,
        ts_node: TsNode<'a>,
    ) -> String {
        let start_line = ts_node.start_position().row as i64 + 1;
        let end_line = ts_node.end_position().row as i64 + 1;
        let base_id = symbol_node_id(&self.rel_path, &self.scope_names, &name, &kind);
        let mut id = base_id.clone();
        if !self.seen_ids.insert(id.clone()) {
            id = format!("{base_id}@L{start_line}");
            self.seen_ids.insert(id.clone());
        }

        let qualified = if self.scope_names.is_empty() {
            format!("{}::{}", strip_ext(&self.rel_path), name)
        } else {
            format!("{}::{}::{}", strip_ext(&self.rel_path), self.scope_names.join("::"), name)
        };

        let mut node = Node::new(
            id.clone(),
            kind,
            name,
            qualified,
            self.rel_path.clone(),
            start_line,
            end_line,
        );
        node.signature = self.first_line(ts_node);
        node.docstring = self.extract_docstring(ts_node);
        if self.lang == Language::Rattle {
            let mut contracts = Vec::new();
            for l in start_line..=end_line {
                if let Some(items) = self.rattle_contracts.get(&l) {
                    contracts.extend(items.iter().cloned());
                }
            }
            if !contracts.is_empty() {
                let contract_str = contracts.join("; ");
                if node.docstring.is_empty() {
                    node.docstring = format!("[contracts] {contract_str}").chars().take(300).collect();
                } else {
                    node.docstring = format!("{} | [contracts] {contract_str}", node.docstring)
                        .chars()
                        .take(300)
                        .collect();
                }
            }
        }
        node.content_hash = blake3::hash(self.text(ts_node).as_bytes())
            .to_hex()
            .to_string();

        if let Some(parent_id) = self.owner_stack.last() {
            self.local_edges.push(Edge::new(
                parent_id.clone(),
                id.clone(),
                EdgeKind::Contains,
                Provenance::AstExtracted,
                1.0,
                start_line,
            ));
        }
        self.nodes.push(node);
        id
    }

    fn current_caller(&self) -> (String, bool) {
        if let Some((cid, is_t)) = self.caller_stack.last() {
            (cid.clone(), *is_t || self.in_test_scope)
        } else {
            (
                self.owner_stack
                    .last()
                    .cloned()
                    .unwrap_or_else(|| file_node_id(&self.rel_path)),
                self.in_test_scope,
            )
        }
    }

    fn walk(&mut self, node: TsNode<'a>) {
        let kind = node.kind();

        // Handle imports first
        if self.try_extract_import(node) {
            return;
        }

        // Language-aware R function assignment: `foo <- function(...) { ... }`
        if self.lang == Language::R && kind == "binary_operator" {
            if let (Some(lhs), Some(rhs)) = (node.child_by_field_name("lhs"), node.child_by_field_name("rhs")) {
                if rhs.kind() == "function_definition" {
                    let name = self.text(lhs).trim().to_string();
                    if !name.is_empty() {
                        let is_t = is_test_symbol_name(&name, self.in_test_file, false);
                        let nk = if is_t { NodeKind::Test } else { NodeKind::Function };
                        let id = self.add_symbol(nk, name.clone(), node);
                        self.owner_stack.push(id.clone());
                        self.caller_stack.push((id, is_t));
                        self.scope_names.push(name);
                        self.walk_children(rhs);
                        self.scope_names.pop();
                        self.caller_stack.pop();
                        self.owner_stack.pop();
                        return;
                    }
                }
            }
        }

        // Rust & Rattle `#[cfg(test)] mod tests { ... }` and `mod foo;`
        if matches!(self.lang, Language::Rust | Language::Rattle) && kind == "mod_item" {
            let prev_test = self.in_test_scope;
            if self.has_preceding_test_attribute(node)
                || node
                    .child_by_field_name("name")
                    .map(|n| self.text(n) == "tests")
                    .unwrap_or(false)
            {
                self.in_test_scope = true;
            }
            if let Some(name_n) = node.child_by_field_name("name") {
                let name = self.text(name_n).to_string();
                let line = node.start_position().row as i64 + 1;
                // External `mod foo;` acts as a file import
                let has_body = node.child_by_field_name("body").is_some();
                if !has_body && !name.is_empty() {
                    self.imports.push(RawImport {
                        from_file: self.rel_path.clone(),
                        specifier: name.clone(),
                        imported_names: vec![name.clone()],
                        line,
                    });
                }
                let id = self.add_symbol(NodeKind::Module, name.clone(), node);
                self.owner_stack.push(id);
                self.scope_names.push(name);
                self.walk_children(node);
                self.scope_names.pop();
                self.owner_stack.pop();
                self.in_test_scope = prev_test;
                return;
            }
            self.walk_children(node);
            self.in_test_scope = prev_test;
            return;
        }

        // Rust & Rattle `impl Trait for Type` or `impl Type`
        if matches!(self.lang, Language::Rust | Language::Rattle) && kind == "impl_item" {
            let type_name = node
                .child_by_field_name("type")
                .map(|n| clean_type_ident(self.text(n)))
                .unwrap_or_default();
            let trait_name = node
                .child_by_field_name("trait")
                .map(|n| clean_type_ident(self.text(n)));

            if let Some(tr) = trait_name {
                if !type_name.is_empty() && !tr.is_empty() {
                    let line = node.start_position().row as i64 + 1;
                    // Attach to struct/enum ID if defined in this file, else synthetic lookup hint
                    let child_id = self
                        .nodes
                        .iter()
                        .find(|n| n.name == type_name && matches!(n.kind, NodeKind::Struct | NodeKind::Enum))
                        .map(|n| n.id.clone())
                        .unwrap_or_else(|| format!("struct::{}::{type_name}", self.rel_path));
                    self.heritage.push(RawHeritage {
                        child_id,
                        child_file: self.rel_path.clone(),
                        parent_name: tr,
                        is_implements: true,
                        line,
                    });
                }
            }
            if !type_name.is_empty() {
                self.scope_names.push(type_name);
                self.walk_children(node);
                self.scope_names.pop();
                return;
            }
        }

        // Namespace / package / Ruby module container scoping (C++, C#, PHP, Ruby)
        if matches!(
            kind,
            "namespace_definition"
                | "namespace_declaration"
                | "file_scoped_namespace_declaration"
                | "module"
        ) {
            if let Some(name) = extract_name(node, self.source) {
                let id = self.add_symbol(NodeKind::Module, name.clone(), node);
                self.owner_stack.push(id);
                self.scope_names.push(name);
                self.walk_children(node);
                self.scope_names.pop();
                self.owner_stack.pop();
                return;
            }
        }

        // Swift `class_declaration` covers class, struct, enum, actor, and extension
        if self.lang == Language::Swift && kind == "class_declaration" {
            let decl_kw = first_keyword_child(node, self.source).unwrap_or_default();
            if let Some(name) = extract_name(node, self.source) {
                if decl_kw == "extension" {
                    let existing_id = self
                        .nodes
                        .iter()
                        .find(|n| n.name == name)
                        .map(|n| n.id.clone())
                        .unwrap_or_else(|| format!("class::{}::{name}", self.rel_path));
                    self.extract_heritage(node, &existing_id);
                    self.scope_names.push(name);
                    self.walk_children(node);
                    self.scope_names.pop();
                    return;
                }
                let nk = match decl_kw.as_str() {
                    "struct" => NodeKind::Struct,
                    "enum" => NodeKind::Enum,
                    _ => NodeKind::Class,
                };
                let id = self.add_symbol(nk, name.clone(), node);
                self.extract_heritage(node, &id);
                self.owner_stack.push(id);
                self.scope_names.push(name);
                self.walk_children(node);
                self.scope_names.pop();
                self.owner_stack.pop();
                return;
            }
        }

        // Kotlin `class_declaration` covers class, interface, and enum class
        if self.lang == Language::Kotlin && kind == "class_declaration" {
            if let Some(name) = extract_name(node, self.source) {
                let head = self.first_line(node);
                let nk = if head.contains("interface ") {
                    NodeKind::Interface
                } else if head.contains("enum class ") {
                    NodeKind::Enum
                } else {
                    NodeKind::Class
                };
                let id = self.add_symbol(nk, name.clone(), node);
                self.extract_heritage(node, &id);
                self.owner_stack.push(id);
                self.scope_names.push(name);
                self.walk_children(node);
                self.scope_names.pop();
                self.owner_stack.pop();
                return;
            }
        }

        // Go type_spec: `type Cache interface` / `type MemoryCache struct`
        if self.lang == Language::Go && kind == "type_spec" {
            if let (Some(name_n), Some(type_n)) = (node.child_by_field_name("name"), node.child_by_field_name("type")) {
                let name = self.text(name_n).to_string();
                let nk = match type_n.kind() {
                    "interface_type" => NodeKind::Interface,
                    "struct_type" => NodeKind::Struct,
                    _ => NodeKind::Class,
                };
                let id = self.add_symbol(nk, name.clone(), node);
                self.owner_stack.push(id);
                self.scope_names.push(name);
                self.walk_children(node);
                self.scope_names.pop();
                self.owner_stack.pop();
                return;
            }
        }

        // C typedef struct { ... } Vec2;
        if matches!(self.lang, Language::C | Language::Cpp) && kind == "type_definition" {
            if let Some(decl) = node.child_by_field_name("declarator") {
                let name = clean_type_ident(self.text(decl));
                if !name.is_empty() {
                    self.add_symbol(NodeKind::Struct, name, node);
                    return;
                }
            }
        }

        // Type declarations: Class / Interface / Struct / Trait / Enum
        if let Some(nk) = match_type_decl_kind(kind) {
            if let Some(name) = extract_name(node, self.source) {
                let id = self.add_symbol(nk, name.clone(), node);
                self.extract_heritage(node, &id);
                self.owner_stack.push(id);
                self.scope_names.push(name);
                self.walk_children(node);
                self.scope_names.pop();
                self.owner_stack.pop();
                return;
            }
        }

        // TS/JS arrow functions and React useCallback/useMemo handlers: `const foo = (...) => ...`
        if matches!(self.lang, Language::TypeScript | Language::Tsx | Language::JavaScript)
            && kind == "variable_declarator"
        {
            if let (Some(name_n), Some(val_n)) = (
                node.child_by_field_name("name"),
                node.child_by_field_name("value"),
            ) {
                let vk = val_n.kind();
                let is_hook_fn = vk == "call_expression"
                    && val_n
                        .child_by_field_name("function")
                        .map(|f| matches!(self.text(f).trim(), "useCallback" | "React.useCallback"))
                        .unwrap_or(false);
                if vk == "arrow_function" || vk == "function_expression" || is_hook_fn {
                    let name = self.text(name_n).trim().to_string();
                    if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                        let is_t = is_test_symbol_name(&name, self.in_test_file, false);
                        let nk = if is_t { NodeKind::Test } else { NodeKind::Function };
                        let id = self.add_symbol(nk, name.clone(), node);
                        self.owner_stack.push(id.clone());
                        self.caller_stack.push((id, is_t));
                        self.scope_names.push(name);
                        self.walk_children(val_n);
                        self.scope_names.pop();
                        self.caller_stack.pop();
                        self.owner_stack.pop();
                        return;
                    }
                }
            }
        }

        // Function & Method declarations
        if is_function_like(kind, self.lang) {
            if let Some((name, extra_scope)) = self.extract_function_name(node) {
                let has_attr = self.has_preceding_test_attribute(node);
                let is_t = is_test_symbol_name(&name, self.in_test_file || self.in_test_scope, has_attr);
                let is_method = matches!(
                    kind,
                    "method_definition"
                        | "method_declaration"
                        | "constructor_declaration"
                        | "method"
                        | "singleton_method"
                        | "init_declaration"
                        | "secondary_constructor"
                ) || !self.scope_names.is_empty()
                    || extra_scope.is_some();

                let nk = if is_t {
                    NodeKind::Test
                } else if is_method {
                    NodeKind::Method
                } else {
                    NodeKind::Function
                };

                if let Some(ref sc) = extra_scope {
                    self.scope_names.push(sc.clone());
                }
                let id = self.add_symbol(nk, name.clone(), node);
                self.owner_stack.push(id.clone());
                self.caller_stack.push((id, is_t));
                self.scope_names.push(name);
                self.walk_children(node);
                self.scope_names.pop();
                self.caller_stack.pop();
                self.owner_stack.pop();
                if extra_scope.is_some() {
                    self.scope_names.pop();
                }
                return;
            }
        }

        // Extract call expressions across supported languages
        self.try_extract_call(node);

        self.walk_children(node);
    }

    fn walk_children(&mut self, node: TsNode<'a>) {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            self.walk(child);
        }
    }

    fn try_extract_import(&mut self, node: TsNode<'a>) -> bool {
        let kind = node.kind();
        let line = node.start_position().row as i64 + 1;
        match (self.lang, kind) {
            (Language::TypeScript | Language::Tsx | Language::JavaScript, "import_statement") => {
                let spec = node
                    .child_by_field_name("source")
                    .map(|n| unquote(self.text(n)))
                    .unwrap_or_default();
                let mut names = Vec::new();
                collect_identifiers_in_kinds(node, self.source, &["import_specifier", "identifier"], &mut names);
                if !spec.is_empty() {
                    self.imports.push(RawImport {
                        from_file: self.rel_path.clone(),
                        specifier: spec,
                        imported_names: names,
                        line,
                    });
                }
                true
            }
            (Language::Python, "import_from_statement") => {
                let spec = node
                    .child_by_field_name("module_name")
                    .map(|n| self.text(n).trim().to_string())
                    .unwrap_or_default();
                let mut names = Vec::new();
                let mut cur = node.walk();
                for ch in node.children(&mut cur) {
                    if ch.kind() == "dotted_name" && Some(ch) != node.child_by_field_name("module_name") {
                        names.push(self.text(ch).trim().to_string());
                    } else if ch.kind() == "aliased_import" {
                        if let Some(n) = ch.child_by_field_name("name") {
                            names.push(self.text(n).trim().to_string());
                        }
                    }
                }
                if !spec.is_empty() {
                    self.imports.push(RawImport {
                        from_file: self.rel_path.clone(),
                        specifier: spec,
                        imported_names: names,
                        line,
                    });
                }
                true
            }
            (Language::Python, "import_statement") => {
                let raw = self.text(node).trim().trim_start_matches("import").trim();
                for part in raw.split(',') {
                    let spec = part.split(" as ").next().unwrap_or("").trim().to_string();
                    if !spec.is_empty() {
                        self.imports.push(RawImport {
                            from_file: self.rel_path.clone(),
                            specifier: spec,
                            imported_names: Vec::new(),
                            line,
                        });
                    }
                }
                true
            }
            (Language::Java, "import_declaration") => {
                let raw = self
                    .text(node)
                    .trim()
                    .trim_start_matches("import")
                    .trim_start_matches("static")
                    .trim()
                    .trim_end_matches(';')
                    .trim()
                    .to_string();
                let last = raw.rsplit('.').next().unwrap_or("").to_string();
                if !raw.is_empty() {
                    self.imports.push(RawImport {
                        from_file: self.rel_path.clone(),
                        specifier: raw,
                        imported_names: if last.is_empty() || last == "*" { vec![] } else { vec![last] },
                        line,
                    });
                }
                true
            }
            (Language::Go, "import_spec") => {
                if let Some(path_n) = node.child_by_field_name("path") {
                    let spec = unquote(self.text(path_n));
                    let pkg = spec.rsplit('/').next().unwrap_or(&spec).to_string();
                    self.imports.push(RawImport {
                        from_file: self.rel_path.clone(),
                        specifier: spec,
                        imported_names: vec![pkg],
                        line,
                    });
                }
                true
            }
            (Language::Rust | Language::Rattle, "use_declaration") => {
                let raw = self
                    .text(node)
                    .trim()
                    .trim_start_matches("pub ")
                    .trim_start_matches("use ")
                    .trim_end_matches(';')
                    .trim()
                    .to_string();
                let mut names = Vec::new();
                collect_leaf_identifiers(node, self.source, &mut names);
                self.imports.push(RawImport {
                    from_file: self.rel_path.clone(),
                    specifier: raw,
                    imported_names: names,
                    line,
                });
                true
            }
            (Language::Swift, "import_declaration") => {
                let raw = self
                    .text(node)
                    .trim()
                    .trim_start_matches("@testable ")
                    .trim_start_matches("import ")
                    .trim()
                    .to_string();
                let last = raw.rsplit('.').next().unwrap_or(&raw).trim().to_string();
                if !raw.is_empty() {
                    self.imports.push(RawImport {
                        from_file: self.rel_path.clone(),
                        specifier: raw,
                        imported_names: if last.is_empty() { vec![] } else { vec![last] },
                        line,
                    });
                }
                true
            }
            (Language::Kotlin, "import" | "import_header") => {
                let raw = self
                    .text(node)
                    .trim()
                    .trim_start_matches("import ")
                    .trim_end_matches(';')
                    .trim()
                    .to_string();
                let spec = raw.split(" as ").next().unwrap_or(&raw).trim().to_string();
                let last = spec.rsplit('.').next().unwrap_or("").to_string();
                if !spec.is_empty() {
                    self.imports.push(RawImport {
                        from_file: self.rel_path.clone(),
                        specifier: spec,
                        imported_names: if last.is_empty() || last == "*" { vec![] } else { vec![last] },
                        line,
                    });
                }
                true
            }
            (Language::Php, "namespace_use_declaration") => {
                let raw = self
                    .text(node)
                    .trim()
                    .trim_start_matches("use ")
                    .trim_start_matches("function ")
                    .trim_start_matches("const ")
                    .trim_end_matches(';')
                    .trim();
                for part in raw.split(',') {
                    let clean = part.split(" as ").next().unwrap_or(part).trim();
                    let norm = clean.trim_start_matches('\\').replace('\\', "/");
                    let last = norm.rsplit('/').next().unwrap_or("").to_string();
                    if !norm.is_empty() {
                        self.imports.push(RawImport {
                            from_file: self.rel_path.clone(),
                            specifier: norm,
                            imported_names: if last.is_empty() { vec![] } else { vec![last] },
                            line,
                        });
                    }
                }
                true
            }
            (
                Language::Php,
                "require_expression"
                    | "require_once_expression"
                    | "include_expression"
                    | "include_once_expression",
            ) => {
                let raw = self.text(node);
                if let Some(quoted) = extract_first_quoted_string(raw) {
                    let cleaned = quoted.trim_start_matches('/').to_string();
                    if !cleaned.is_empty() {
                        self.imports.push(RawImport {
                            from_file: self.rel_path.clone(),
                            specifier: cleaned,
                            imported_names: Vec::new(),
                            line,
                        });
                    }
                }
                true
            }
            (Language::Matlab, "command") => {
                let raw = self.text(node).trim();
                if let Some(rest) = raw.strip_prefix("import ") {
                    let spec = rest.trim().trim_end_matches(';').trim().to_string();
                    let last = spec.rsplit('.').next().unwrap_or("").to_string();
                    if !spec.is_empty() {
                        self.imports.push(RawImport {
                            from_file: self.rel_path.clone(),
                            specifier: spec,
                            imported_names: if last.is_empty() || last == "*" { vec![] } else { vec![last] },
                            line,
                        });
                    }
                    return true;
                }
                false
            }
            (Language::C | Language::Cpp, "preproc_include") => {
                if let Some(path_n) = node.child_by_field_name("path") {
                    let spec = unquote(self.text(path_n))
                        .trim_matches(|c| c == '<' || c == '>')
                        .to_string();
                    if !spec.is_empty() {
                        self.imports.push(RawImport {
                            from_file: self.rel_path.clone(),
                            specifier: spec,
                            imported_names: Vec::new(),
                            line,
                        });
                    }
                }
                true
            }
            (Language::CSharp, "using_directive") => {
                let raw = self
                    .text(node)
                    .trim()
                    .trim_start_matches("global ")
                    .trim_start_matches("using ")
                    .trim_start_matches("static ")
                    .trim_end_matches(';')
                    .trim()
                    .to_string();
                if !raw.is_empty() {
                    self.imports.push(RawImport {
                        from_file: self.rel_path.clone(),
                        specifier: raw,
                        imported_names: Vec::new(),
                        line,
                    });
                }
                true
            }
            _ => false,
        }
    }

    fn extract_heritage(&mut self, node: TsNode<'a>, child_id: &str) {
        let line = node.start_position().row as i64 + 1;
        let mut cursor = node.walk();
        for ch in node.children(&mut cursor) {
            let ck = ch.kind();
            match self.lang {
                Language::TypeScript | Language::Tsx | Language::JavaScript => {
                    if ck == "class_heritage" || ck == "extends_clause" || ck == "implements_clause" {
                        self.collect_ts_heritage(ch, child_id, ck == "implements_clause", line);
                    }
                }
                Language::Python => {
                    if ck == "argument_list" {
                        let mut c2 = ch.walk();
                        for arg in ch.named_children(&mut c2) {
                            let pname = clean_type_ident(self.text(arg));
                            if !pname.is_empty() && pname != "object" {
                                self.heritage.push(RawHeritage {
                                    child_id: child_id.to_string(),
                                    child_file: self.rel_path.clone(),
                                    parent_name: pname,
                                    is_implements: false,
                                    line,
                                });
                            }
                        }
                    }
                }
                Language::Java => {
                    if ck == "superclass" || ck == "super_interfaces" || ck == "extends_interfaces" {
                        let is_impl = ck == "super_interfaces";
                        let mut idents = Vec::new();
                        collect_type_identifiers(ch, self.source, &mut idents);
                        for pname in idents {
                            self.heritage.push(RawHeritage {
                                child_id: child_id.to_string(),
                                child_file: self.rel_path.clone(),
                                parent_name: pname,
                                is_implements: is_impl,
                                line,
                            });
                        }
                    }
                }
                Language::Cpp => {
                    if ck == "base_class_clause" {
                        let mut idents = Vec::new();
                        collect_type_identifiers(ch, self.source, &mut idents);
                        for pname in idents {
                            self.heritage.push(RawHeritage {
                                child_id: child_id.to_string(),
                                child_file: self.rel_path.clone(),
                                parent_name: pname,
                                is_implements: false,
                                line,
                            });
                        }
                    }
                }
                Language::CSharp => {
                    if ck == "base_list" {
                        let mut idents = Vec::new();
                        collect_type_identifiers(ch, self.source, &mut idents);
                        for pname in idents {
                            let is_impl = pname.starts_with('I')
                                && pname.chars().nth(1).map(|c| c.is_uppercase()).unwrap_or(false);
                            self.heritage.push(RawHeritage {
                                child_id: child_id.to_string(),
                                child_file: self.rel_path.clone(),
                                parent_name: pname,
                                is_implements: is_impl,
                                line,
                            });
                        }
                    }
                }
                Language::Swift => {
                    if ck == "inheritance_specifier" {
                        let pname = clean_type_ident(self.text(ch));
                        if !pname.is_empty() {
                            self.heritage.push(RawHeritage {
                                child_id: child_id.to_string(),
                                child_file: self.rel_path.clone(),
                                parent_name: pname,
                                is_implements: true,
                                line,
                            });
                        }
                    }
                }
                Language::Kotlin => {
                    if ck == "delegation_specifiers" || ck == "delegation_specifier" {
                        let mut idents = Vec::new();
                        collect_type_identifiers(ch, self.source, &mut idents);
                        for pname in idents {
                            let raw_ch = self.text(ch);
                            let is_impl = !raw_ch.contains(&format!("{pname}("));
                            self.heritage.push(RawHeritage {
                                child_id: child_id.to_string(),
                                child_file: self.rel_path.clone(),
                                parent_name: pname,
                                is_implements: is_impl,
                                line,
                            });
                        }
                    }
                }
                Language::Php => {
                    if ck == "base_clause" || ck == "class_interface_clause" {
                        let is_impl = ck == "class_interface_clause";
                        let mut idents = Vec::new();
                        collect_type_identifiers(ch, self.source, &mut idents);
                        for pname in idents {
                            self.heritage.push(RawHeritage {
                                child_id: child_id.to_string(),
                                child_file: self.rel_path.clone(),
                                parent_name: pname,
                                is_implements: is_impl,
                                line,
                            });
                        }
                    }
                }
                Language::Ruby if ck == "superclass" => {
                    let mut idents = Vec::new();
                    collect_type_identifiers(ch, self.source, &mut idents);
                    for pname in idents {
                        self.heritage.push(RawHeritage {
                            child_id: child_id.to_string(),
                            child_file: self.rel_path.clone(),
                            parent_name: pname,
                            is_implements: false,
                            line,
                        });
                    }
                }
                Language::Matlab if ck == "superclasses" => {
                    let mut idents = Vec::new();
                    collect_type_identifiers(ch, self.source, &mut idents);
                    for pname in idents {
                        self.heritage.push(RawHeritage {
                            child_id: child_id.to_string(),
                            child_file: self.rel_path.clone(),
                            parent_name: pname,
                            is_implements: false,
                            line,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    fn collect_ts_heritage(&mut self, node: TsNode<'a>, child_id: &str, is_impl: bool, line: i64) {
        let mut cursor = node.walk();
        for ch in node.children(&mut cursor) {
            match ch.kind() {
                "extends_clause" => self.collect_ts_heritage(ch, child_id, false, line),
                "implements_clause" => self.collect_ts_heritage(ch, child_id, true, line),
                "identifier" | "type_identifier" => {
                    let pname = clean_type_ident(self.text(ch));
                    if !pname.is_empty() {
                        self.heritage.push(RawHeritage {
                            child_id: child_id.to_string(),
                            child_file: self.rel_path.clone(),
                            parent_name: pname,
                            is_implements: is_impl,
                            line,
                        });
                    }
                }
                _ => self.collect_ts_heritage(ch, child_id, is_impl, line),
            }
        }
    }

    fn extract_function_name(&self, node: TsNode<'a>) -> Option<(String, Option<String>)> {
        let kind = node.kind();
        match self.lang {
            Language::Go if kind == "method_declaration" => {
                let name = node.child_by_field_name("name").map(|n| self.text(n).to_string())?;
                let recv = node
                    .child_by_field_name("receiver")
                    .and_then(|r| {
                        let mut idents = Vec::new();
                        collect_type_identifiers(r, self.source, &mut idents);
                        idents.into_iter().last()
                    });
                Some((name, recv))
            }
            Language::C | Language::Cpp if kind == "function_definition" => {
                let decl = node.child_by_field_name("declarator")?;
                let raw = extract_c_func_name(decl, self.source)?;
                if let Some((scope, fname)) = raw.rsplit_once("::") {
                    Some((fname.to_string(), Some(scope.to_string())))
                } else {
                    Some((raw, None))
                }
            }
            _ => extract_name(node, self.source).map(|n| (n, None)),
        }
    }

    fn try_extract_call(&mut self, node: TsNode<'a>) {
        let kind = node.kind();
        let line = node.start_position().row as i64 + 1;

        // R `source("file.R")` or `library(pkg)` as imports + calls
        if self.lang == Language::R && kind == "call" {
            if let Some(fn_n) = node.child_by_field_name("function") {
                let fname = self.text(fn_n).trim().to_string();
                if fname == "source" || fname == "library" || fname == "require" {
                    if let Some(args) = node.child_by_field_name("arguments") {
                        let mut cur = args.walk();
                        for ch in args.named_children(&mut cur) {
                            let val = unquote(self.text(ch));
                            if !val.is_empty() {
                                self.imports.push(RawImport {
                                    from_file: self.rel_path.clone(),
                                    specifier: val,
                                    imported_names: Vec::new(),
                                    line,
                                });
                                break;
                            }
                        }
                    }
                    return;
                }
                if !fname.is_empty() {
                    let (caller_id, is_t) = self.current_caller();
                    self.calls.push(RawCall {
                        caller_id,
                        caller_file: self.rel_path.clone(),
                        callee_name: fname,
                        receiver_hint: None,
                        line,
                        is_from_test: is_t,
                    });
                }
            }
            return;
        }

        // Rust & Rattle macro invocations (e.g. `assert!(evaluate_rank("x") > 0.0)`) wrap inner calls in a token_tree
        if matches!(self.lang, Language::Rust | Language::Rattle) && kind == "macro_invocation" {
            let mut cur = node.walk();
            let tt_opt = node.children(&mut cur).find(|c| c.kind() == "token_tree");
            if let Some(tt) = tt_opt {
                let mut cur = tt.walk();
                let children: Vec<TsNode<'a>> = tt.children(&mut cur).collect();
                for pair in children.windows(2) {
                    if pair[0].kind() == "identifier" && pair[1].kind() == "token_tree" {
                        let callee = self.text(pair[0]).trim().to_string();
                        if !callee.is_empty() && !is_builtin_noise(&callee) {
                            let (caller_id, is_t) = self.current_caller();
                            self.calls.push(RawCall {
                                caller_id,
                                caller_file: self.rel_path.clone(),
                                callee_name: callee,
                                receiver_hint: None,
                                line,
                                is_from_test: is_t,
                            });
                        }
                    }
                }
            }
            return;
        }

        // Ruby `require`, `require_relative`, `include`, `extend`, and regular method calls
        if self.lang == Language::Ruby && kind == "call" {
            let method_name = node
                .child_by_field_name("method")
                .map(|n| self.text(n).trim().to_string())
                .unwrap_or_default();
            if matches!(method_name.as_str(), "require" | "require_relative" | "load") {
                if let Some(quoted) = extract_first_quoted_string(self.text(node)) {
                    let spec = if method_name == "require_relative" && !quoted.starts_with('.') {
                        format!("./{quoted}")
                    } else {
                        quoted
                    };
                    if !spec.is_empty() {
                        self.imports.push(RawImport {
                            from_file: self.rel_path.clone(),
                            specifier: spec,
                            imported_names: Vec::new(),
                            line,
                        });
                    }
                }
                return;
            }
            if matches!(method_name.as_str(), "include" | "extend" | "prepend") {
                if let Some(args) = node.child_by_field_name("arguments") {
                    let mut idents = Vec::new();
                    collect_type_identifiers(args, self.source, &mut idents);
                    if let Some(parent_owner) = self.owner_stack.last().cloned() {
                        for pname in idents {
                            self.heritage.push(RawHeritage {
                                child_id: parent_owner.clone(),
                                child_file: self.rel_path.clone(),
                                parent_name: pname,
                                is_implements: true,
                                line,
                            });
                        }
                    }
                }
                return;
            }
            if !method_name.is_empty() && !is_builtin_noise(&method_name) {
                let recv = node
                    .child_by_field_name("receiver")
                    .map(|n| clean_type_ident(self.text(n)))
                    .filter(|s| !s.is_empty());
                let (caller_id, is_t) = self.current_caller();
                self.calls.push(RawCall {
                    caller_id,
                    caller_file: self.rel_path.clone(),
                    callee_name: method_name,
                    receiver_hint: recv,
                    line,
                    is_from_test: is_t,
                });
            }
            return;
        }

        // MATLAB `import('pkg.Cls')` / `addpath(...)` and normal `function_call`
        if self.lang == Language::Matlab && kind == "function_call" {
            let raw_name = node
                .child_by_field_name("name")
                .map(|n| self.text(n).trim().to_string())
                .unwrap_or_default();
            if raw_name == "import" || raw_name == "addpath" {
                if let Some(quoted) = extract_first_quoted_string(self.text(node)) {
                    if !quoted.is_empty() {
                        self.imports.push(RawImport {
                            from_file: self.rel_path.clone(),
                            specifier: quoted,
                            imported_names: Vec::new(),
                            line,
                        });
                    }
                }
                return;
            }
            if let Some((callee_name, receiver_hint)) = split_call_target(&raw_name) {
                if !callee_name.is_empty() && !is_builtin_noise(&callee_name) {
                    let (caller_id, is_t) = self.current_caller();
                    self.calls.push(RawCall {
                        caller_id,
                        caller_file: self.rel_path.clone(),
                        callee_name,
                        receiver_hint,
                        line,
                        is_from_test: is_t,
                    });
                }
            }
            return;
        }

        let extracted: Option<(String, Option<String>)> = match kind {
            "call_expression" | "call" => {
                let target = node
                    .child_by_field_name("function")
                    .or_else(|| node.named_child(0));
                target.and_then(|t| split_call_target(self.text(t)))
            }
            "function_call_expression" => {
                let target = node
                    .child_by_field_name("function")
                    .or_else(|| node.named_child(0));
                target.and_then(|t| split_call_target(self.text(t)))
            }
            "member_call_expression" => {
                let name = node.child_by_field_name("name").map(|n| clean_type_ident(self.text(n)));
                let recv = node.child_by_field_name("object").map(|n| clean_type_ident(self.text(n)));
                name.map(|n| (n, recv.filter(|s| !s.is_empty())))
            }
            "scoped_call_expression" => {
                let name = node.child_by_field_name("name").map(|n| clean_type_ident(self.text(n)));
                let recv = node.child_by_field_name("scope").map(|n| clean_type_ident(self.text(n)));
                name.map(|n| (n, recv.filter(|s| !s.is_empty())))
            }
            "method_invocation" => {
                let name = node.child_by_field_name("name").map(|n| self.text(n).trim().to_string());
                let recv = node.child_by_field_name("object").map(|n| self.text(n).trim().to_string());
                name.map(|n| (n, recv))
            }
            "invocation_expression" => {
                let target = node
                    .child_by_field_name("function")
                    .or_else(|| node.named_child(0));
                target.and_then(|t| split_call_target(self.text(t)))
            }
            "new_expression" => {
                let ctor = node.child_by_field_name("constructor");
                ctor.map(|c| (clean_type_ident(self.text(c)), None))
            }
            "object_creation_expression" => {
                let ty = node
                    .child_by_field_name("type")
                    .or_else(|| node.named_child(0));
                ty.map(|t| (clean_type_ident(self.text(t)), None))
            }
            _ => None,
        };

        if let Some((callee_name, receiver_hint)) = extracted {
            if !callee_name.is_empty() && !is_builtin_noise(&callee_name) {
                let (caller_id, is_t) = self.current_caller();
                self.calls.push(RawCall {
                    caller_id,
                    caller_file: self.rel_path.clone(),
                    callee_name,
                    receiver_hint,
                    line,
                    is_from_test: is_t,
                });
            }
        }
    }
}

fn match_type_decl_kind(kind: &str) -> Option<NodeKind> {
    match kind {
        "class_declaration" | "class_definition" | "class_specifier" | "class" | "object_declaration" => {
            Some(NodeKind::Class)
        }
        "interface_declaration" | "protocol_declaration" => Some(NodeKind::Interface),
        "struct_item" | "struct_specifier" | "struct_declaration" => Some(NodeKind::Struct),
        "trait_item" | "trait_declaration" => Some(NodeKind::Trait),
        "enum_declaration" | "enum_item" | "enum_specifier" => Some(NodeKind::Enum),
        _ => None,
    }
}

fn is_function_like(kind: &str, lang: Language) -> bool {
    match kind {
        "function_declaration"
        | "function_definition"
        | "function_item"
        | "method_definition"
        | "method_declaration"
        | "constructor_declaration"
        | "method"
        | "singleton_method"
        | "init_declaration"
        | "protocol_function_declaration"
        | "secondary_constructor" => true,
        _ if matches!(lang, Language::Rust | Language::Rattle) && kind == "function_signature_item" => true,
        _ => false,
    }
}

fn extract_name(node: TsNode<'_>, source: &str) -> Option<String> {
    if let Some(n) = node.child_by_field_name("name") {
        let s = n.utf8_text(source.as_bytes()).ok()?.trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        if matches!(
            ch.kind(),
            "identifier"
                | "type_identifier"
                | "simple_identifier"
                | "property_identifier"
                | "qualified_name"
                | "name"
                | "constant"
                | "namespace_name"
                | "user_type"
        ) {
            let s = ch.utf8_text(source.as_bytes()).ok()?.trim().to_string();
            let cleaned = clean_type_ident(&s);
            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
    }
    None
}

fn extract_c_func_name(node: TsNode<'_>, source: &str) -> Option<String> {
    match node.kind() {
        "identifier" | "field_identifier" | "qualified_identifier" => {
            let s = node.utf8_text(source.as_bytes()).ok()?.trim().to_string();
            if !s.is_empty() {
                return Some(s);
            }
            None
        }
        _ => {
            if let Some(d) = node.child_by_field_name("declarator") {
                if let Some(found) = extract_c_func_name(d, source) {
                    return Some(found);
                }
            }
            let mut cur = node.walk();
            for ch in node.children(&mut cur) {
                if let Some(found) = extract_c_func_name(ch, source) {
                    return Some(found);
                }
            }
            None
        }
    }
}

fn collect_type_identifiers(node: TsNode<'_>, source: &str, out: &mut Vec<String>) {
    if matches!(
        node.kind(),
        "type_identifier"
            | "identifier"
            | "simple_type"
            | "simple_identifier"
            | "constant"
            | "name"
            | "qualified_name"
    ) {
        if let Ok(t) = node.utf8_text(source.as_bytes()) {
            let cleaned = clean_type_ident(t);
            if !cleaned.is_empty()
                && !matches!(
                    cleaned.as_str(),
                    "public" | "private" | "protected" | "virtual" | "const" | "extends" | "implements"
                )
            {
                out.push(cleaned);
            }
        }
        return;
    }
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        collect_type_identifiers(ch, source, out);
    }
}

fn collect_leaf_identifiers(node: TsNode<'_>, source: &str, out: &mut Vec<String>) {
    if node.kind() == "identifier" {
        if let Ok(t) = node.utf8_text(source.as_bytes()) {
            let s = t.trim().to_string();
            if !s.is_empty() && s != "crate" && s != "super" && s != "self" {
                out.push(s);
            }
        }
        return;
    }
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        collect_leaf_identifiers(ch, source, out);
    }
}

fn collect_identifiers_in_kinds(
    node: TsNode<'_>,
    source: &str,
    target_kinds: &[&str],
    out: &mut Vec<String>,
) {
    if target_kinds.contains(&node.kind()) && node.child_count() == 0 {
        if let Ok(t) = node.utf8_text(source.as_bytes()) {
            let s = t.trim().to_string();
            if !s.is_empty() {
                out.push(s);
            }
        }
        return;
    }
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        collect_identifiers_in_kinds(ch, source, target_kinds, out);
    }
}

fn split_call_target(raw: &str) -> Option<(String, Option<String>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((lhs, rhs)) = trimmed.rsplit_once('.') {
        let name = clean_type_ident(rhs);
        let recv = lhs.rsplit(['.', '(', ' ']).next().map(clean_type_ident);
        return Some((name, recv.filter(|s| !s.is_empty())));
    }
    if let Some((lhs, rhs)) = trimmed.rsplit_once("->") {
        return Some((clean_type_ident(rhs), Some(clean_type_ident(lhs))));
    }
    if let Some((lhs, rhs)) = trimmed.rsplit_once("::") {
        return Some((clean_type_ident(rhs), Some(clean_type_ident(lhs))));
    }
    Some((clean_type_ident(trimmed), None))
}

fn clean_type_ident(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('&')
        .trim_start_matches('*')
        .trim_start_matches('\\')
        .trim_start_matches('$')
        .split('<')
        .next()
        .unwrap_or("")
        .split('(')
        .next()
        .unwrap_or("")
        .rsplit("::")
        .next()
        .unwrap_or("")
        .rsplit('\\')
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

fn first_keyword_child(node: TsNode<'_>, source: &str) -> Option<String> {
    let mut cur = node.walk();
    for ch in node.children(&mut cur) {
        let txt = ch.utf8_text(source.as_bytes()).ok()?.trim();
        if matches!(txt, "class" | "struct" | "enum" | "actor" | "extension" | "protocol") {
            return Some(txt.to_string());
        }
    }
    None
}

fn extract_first_quoted_string(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let q = bytes[i];
        if q == b'"' || q == b'\'' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() {
                if bytes[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if bytes[j] == q {
                    return Some(raw[start..j].to_string());
                }
                j += 1;
            }
        }
        i += 1;
    }
    None
}

/// Line-preserving normalizer for Anthropic's Rattle (`.rt`) dependently typed Rust-styled language:
/// strips formal-verification contract blocks (`requires { ... }`, `ensures { ... }`,
/// `decreases { ... }`, `invariant { ... }`) and `ghost ...` logical fields/blocks while preserving
/// exact 1-to-1 line numbers and recording the contract summaries for symbol docstrings.
fn normalize_rattle_source(source: &str) -> (String, HashMap<i64, Vec<String>>) {
    let bytes = source.as_bytes();
    let mut out = bytes.to_vec();
    let mut contracts: HashMap<i64, Vec<String>> = HashMap::new();
    let mut i = 0usize;
    let mut line = 1i64;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let mut in_string = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            in_line_comment = false;
            i += 1;
            continue;
        }
        if in_line_comment {
            i += 1;
            continue;
        }
        if in_block_comment {
            if b == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                in_block_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if in_string {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'/' {
                in_line_comment = true;
                i += 2;
                continue;
            }
            if bytes[i + 1] == b'*' {
                in_block_comment = true;
                i += 2;
                continue;
            }
        }
        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }

        let prev_is_ident = i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if !prev_is_ident {
            // 1. Contract clauses: `requires { ... }`, `ensures { ... }`, `decreases { ... }`, `invariant { ... }`
            let matched_kw = ["requires", "ensures", "decreases", "invariant"]
                .iter()
                .copied()
                .find(|kw| {
                    bytes[i..].starts_with(kw.as_bytes())
                        && bytes
                            .get(i + kw.len())
                            .map(|c| !(c.is_ascii_alphanumeric() || *c == b'_'))
                            .unwrap_or(true)
                });
            if let Some(kw) = matched_kw {
                let mut j = i + kw.len();
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'{' {
                    if let Some(end_brace) = find_matching_brace(bytes, j) {
                        let snippet: String = source[i..=end_brace]
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .chars()
                            .take(140)
                            .collect();
                        contracts.entry(line).or_default().push(snippet);
                        let mut k = i;
                        while k <= end_brace {
                            if bytes[k] == b'\n' {
                                line += 1;
                            } else {
                                out[k] = b' ';
                            }
                            k += 1;
                        }
                        i = end_brace + 1;
                        continue;
                    }
                }
            }

            // 2. `ghost` blocks (`ghost { ... }`) or struct ghost fields (`ghost room: { ... },`)
            if bytes[i..].starts_with(b"ghost")
                && bytes
                    .get(i + 5)
                    .map(|c| c.is_ascii_whitespace())
                    .unwrap_or(false)
            {
                let mut j = i + 5;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                let end_pos = if j < bytes.len() && bytes[j] == b'{' {
                    find_matching_brace(bytes, j)
                } else {
                    // Struct ghost field: blank up to trailing comma/semicolon (respecting `{ ... }`)
                    let mut p = j;
                    let mut depth = 0i32;
                    let mut found = None;
                    while p < bytes.len() {
                        match bytes[p] {
                            b'{' => depth += 1,
                            b'}' => {
                                if depth == 0 {
                                    found = Some(p.saturating_sub(1));
                                    break;
                                }
                                depth -= 1;
                            }
                            b',' | b';' if depth == 0 => {
                                found = Some(p);
                                break;
                            }
                            _ => {}
                        }
                        p += 1;
                    }
                    found
                };
                if let Some(end_p) = end_pos {
                    let mut k = i;
                    while k <= end_p {
                        if bytes[k] == b'\n' {
                            line += 1;
                        } else {
                            out[k] = b' ';
                        }
                        k += 1;
                    }
                    i = end_p + 1;
                    continue;
                }
            }
        }

        i += 1;
    }

    let normalized = String::from_utf8(out).unwrap_or_else(|_| source.to_string());
    (normalized, contracts)
}

fn find_matching_brace(bytes: &[u8], open_idx: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut i = open_idx;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn unquote(raw: &str) -> String {
    raw.trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim_matches('`')
        .to_string()
}

fn strip_ext(path: &str) -> &str {
    path.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(path)
}

fn is_builtin_noise(name: &str) -> bool {
    matches!(
        name,
        "len" | "str" | "int" | "float" | "bool" | "dict" | "list" | "set" | "tuple"
            | "print" | "println" | "format" | "Some" | "None" | "Ok" | "Err"
            | "c" | "sum" | "mean" | "stopifnot" | "return" | "super"
            | "require" | "sizeof" | "assert" | "assert_eq"
    )
}

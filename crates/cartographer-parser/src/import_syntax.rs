//! What the imports of a file say, read from the syntax tree. Which files they mean is decided in
//! [`crate::imports`].

use crate::lang::Language;
use crate::symbols::last_step;
use crate::tree::named_children;
use tree_sitter::Node as TsNode;

/// Binds everything in a module, or the module itself after `n=`
const ALL: &str = "*";

#[derive(Debug)]
pub(crate) struct Import {
    /// What is imported, as the source writes it
    pub specifier: String,
    /// See [`crate::parsed::RawImport`]
    pub bindings: Vec<String>,
}

impl Import {
    fn new(specifier: &str, bindings: impl IntoIterator<Item = String>) -> Self {
        Self { specifier: specifier.to_string(), bindings: bindings.into_iter().collect() }
    }

    /// The file that Rust's `mod cart;` stands for
    pub fn of_submodule(name: &str) -> Self {
        Self::new(&format!("self::{name}"), [whole(name)])
    }

    fn all_of(specifier: &str) -> Self {
        Self::new(specifier, [ALL.to_string()])
    }

    /// `import a.b.Cart`, which calls it `Cart`, or something else with an alias
    fn last_of(specifier: &str, separator: &str, alias: Option<&str>) -> Self {
        let last = specifier.rsplit(separator).next().filter(|last| !last.is_empty());
        Self::new(specifier, last.map(|last| binding(alias.unwrap_or(last), last)))
    }
}

/// The imports that `node` consists of. `None` if it is something else.
pub(crate) fn imports_of(lang: Language, node: TsNode<'_>, source: &str) -> Option<Vec<Import>> {
    let text = |node: TsNode<'_>| source[node.byte_range()].trim();
    let one = |import: Import| Some(vec![import]);
    match (lang.family(), node.kind()) {
        (Language::TypeScript, "import_statement") => {
            // `import x = require('y')` has it one level down
            let module = std::iter::once(node).chain(named_children(node)).find_map(|n| n.child_by_field_name("source"));
            one(Import::new(module.map_or("", |n| unquote(text(n))), js_bindings(node, source)))
        }
        // `export { save } from './a'` and `export * from './a'`
        (Language::TypeScript, "export_statement") => {
            let module = unquote(text(node.child_by_field_name("source")?));
            let bindings = js_bindings(node, source);
            one(if bindings.is_empty() { Import::all_of(module) } else { Import::new(module, bindings) })
        }
        (Language::TypeScript, "variable_declarator") => {
            let name = node.child_by_field_name("name")?;
            let (module, member) = required_module(node.child_by_field_name("value")?, source)?;
            let bindings = if name.kind() == "identifier" { vec![binding(text(name), member)] } else { js_bindings(name, source) };
            one(Import::new(module, bindings))
        }
        (Language::Python, "import_from_statement") => {
            let module = node.child_by_field_name("module_name");
            let names = named_children(node).filter(|n| Some(*n) != module).filter_map(|n| match n.kind() {
                "dotted_name" => Some(text(n).to_string()),
                "aliased_import" => Some(binding(text(n.child_by_field_name("alias")?), text(n.child_by_field_name("name")?))),
                "wildcard_import" => Some(ALL.to_string()),
                _ => None,
            });
            one(Import::new(module.map_or("", text), names))
        }
        (Language::Python, "import_statement") => {
            let modules = text(node).trim_start_matches("import").split(',').map(|part| {
                let (module, alias) = split_alias(part);
                // `import a.b` is used as `a.b.save()`
                Import::new(module, [whole(alias.unwrap_or(module))])
            });
            Some(modules.collect())
        }
        // Kotlin has `import` and `import_header`
        (Language::Java, "import_declaration" | "import" | "import_header") => {
            let (path, alias) = split_alias(text(node).trim_start_matches("import").trim_end_matches(';'));
            // `import static a.Util.tally` brings in one member of a class, and `a.Util.*` all of them
            let member = path.strip_prefix("static ").and_then(|path| path.trim().rsplit_once('.'));
            one(match member {
                Some((class, member)) => Import::new(class, [member.to_string()]),
                None => Import::last_of(path, ".", alias),
            })
        }
        (Language::Go, "import_spec") => {
            let path = unquote(text(node.child_by_field_name("path")?));
            let is_version = |s: &&str| s.strip_prefix('v').is_some_and(|n| n.parse::<u32>().is_ok());
            let package = match node.child_by_field_name("name") {
                Some(alias) => text(alias),
                None => path.rsplit('/').find(|part| !is_version(part)).unwrap_or(path),
            };
            // `import . "x"` puts everything into the file
            one(if package == "." { Import::all_of(path) } else { Import::new(path, [whole(package)]) })
        }
        (Language::Rust, "use_declaration") => {
            let mut uses = Vec::new();
            collect_uses(node, "", source, &mut uses);
            Some(uses)
        }
        (Language::Swift, "import_declaration") => {
            let module = text(node).trim_start_matches("@testable ").trim_start_matches("import ").trim();
            let last = module.rsplit('.').next().unwrap_or(module).trim();
            one(Import::new(module, [whole(last), ALL.to_string()]))
        }
        (Language::Php, "namespace_use_declaration") => {
            let paths = text(node).trim_start_matches("use ").trim_start_matches("function ").trim_start_matches("const ");
            let paths = paths.trim_end_matches(';').split(',').map(|part| {
                let (path, alias) = split_alias(part);
                Import::last_of(&path.trim_start_matches('\\').replace('\\', "/"), "/", alias)
            });
            Some(paths.collect())
        }
        (Language::Php, "require_expression" | "require_once_expression" | "include_expression" | "include_once_expression") => {
            Some(first_quoted(text(node)).map(|path| Import::all_of(path.trim_start_matches('/'))).into_iter().collect())
        }
        (Language::Matlab, "command") => {
            let path = text(node).strip_prefix("import ")?.trim().trim_end_matches(';').trim();
            one(Import::last_of(path, ".", None))
        }
        // `<time.h>` keeps its brackets, because it is looked for elsewhere
        (Language::C, "preproc_include") => one(Import::all_of(unquote(text(node.child_by_field_name("path")?)))),
        (Language::CSharp, "using_directive") => {
            let namespace = text(node).trim_start_matches("global ").trim_start_matches("using ").trim_start_matches("static ");
            one(Import::all_of(namespace.trim_end_matches(';').trim()))
        }
        _ => None,
    }
}

/// What a call loads where that is no statement of its own: `source("a.R")`, `require 'cart'`, `addpath('lib')`.
/// `None` for all other calls.
pub(crate) fn imports_of_call(lang: Language, node: TsNode<'_>, source: &str) -> Option<Vec<Import>> {
    let text = |node: TsNode<'_>| source[node.byte_range()].trim();
    let is = |field, names: &[&str]| node.child_by_field_name(field).is_some_and(|name| names.contains(&text(name)));
    let import = match (lang, node.kind()) {
        (Language::R, "call") if is("function", &["source", "library", "require"]) => {
            let arguments = node.child_by_field_name("arguments").into_iter().flat_map(named_children);
            arguments.map(|argument| unquote(text(argument))).find(|path| !path.is_empty()).map(Import::all_of)
        }
        (Language::Ruby, "call") if node.child_by_field_name("receiver").is_none() && is("method", &["require", "require_relative", "load"]) => {
            let is_beside = is("method", &["require_relative"]);
            first_quoted(text(node)).map(|path| match path {
                path if is_beside && !path.starts_with('.') => Import::all_of(&format!("./{path}")),
                path => Import::all_of(path),
            })
        }
        (Language::Matlab, "function_call") if is("name", &["import", "addpath"]) => first_quoted(text(node)).map(Import::all_of),
        _ => return None,
    };
    Some(import.into_iter().collect())
}

/// `export { save as tally }` is an import of the module itself, under another name.
pub(crate) fn renamed_exports(node: TsNode<'_>, source: &str, own_name: &str) -> Option<Import> {
    if node.child_by_field_name("source").is_some() {
        return None;
    }
    let clause = node.named_child(0).filter(|n| n.kind() == "export_clause")?;
    let mut names = js_bindings(clause, source);
    names.retain(|name| name.contains('='));
    (!names.is_empty()).then(|| Import::new(&format!("./{own_name}"), names))
}

/// `name` as the file calls it, see [`crate::parsed::RawImport`]
fn binding(local: &str, name: &str) -> String {
    let (local, name) = (local.trim(), name.trim());
    if local == name { name.to_string() } else { format!("{local}={name}") }
}

fn whole(local: &str) -> String {
    format!("{local}={ALL}")
}

/// `a.b` and `c` for `a.b as c`
fn split_alias(import: &str) -> (&str, Option<&str>) {
    let (path, alias) = import.split_once(" as ").unwrap_or((import, ""));
    (path.trim(), Some(alias.trim()).filter(|alias| !alias.is_empty()))
}

/// Every path in a Rust `use`, one by one: `a::{b, c as d}` is `a::b` and `a::c`.
fn collect_uses(node: TsNode<'_>, prefix: &str, source: &str, out: &mut Vec<Import>) {
    let text = |node: TsNode<'_>| source[node.byte_range()].split_whitespace().collect::<String>();
    let join = |path: String| if prefix.is_empty() { path } else { format!("{prefix}::{path}") };
    match node.kind() {
        // `use std::io::{self}`
        "self" => out.push(Import::new(prefix, [last_step(prefix).to_string()])),
        "identifier" | "scoped_identifier" => {
            let path = join(text(node));
            out.push(Import::new(&path, [last_step(&path).to_string()]));
        }
        "use_as_clause" => {
            if let (Some(path), Some(alias)) = (node.child_by_field_name("path"), node.child_by_field_name("alias")) {
                let path = if path.kind() == "self" { prefix.to_string() } else { join(text(path)) };
                out.push(Import::new(&path, [binding(&text(alias), last_step(&path))]));
            }
        }
        "use_wildcard" => {
            let path = node.named_child(0).map_or_else(|| prefix.to_string(), |path| join(text(path)));
            out.push(Import::new(&path, [ALL.to_string()]));
        }
        "scoped_use_list" => {
            let prefix = node.child_by_field_name("path").map_or_else(|| prefix.to_string(), |path| join(text(path)));
            if let Some(list) = node.child_by_field_name("list") {
                collect_uses(list, &prefix, source, out);
            }
        }
        "use_declaration" | "use_list" => named_children(node).for_each(|child| collect_uses(child, prefix, source, out)),
        _ => {}
    }
}

fn js_bindings(node: TsNode<'_>, source: &str) -> Vec<String> {
    let mut bindings = Vec::new();
    collect_js_bindings(node, source, &mut bindings);
    bindings
}

/// The names in an `import` or `export ... from`, or on the left side of `const { a, b: c } = require(...)`.
fn collect_js_bindings(node: TsNode<'_>, source: &str, out: &mut Vec<String>) {
    let text = |node: TsNode<'_>| source[node.byte_range()].trim_matches(['"', '\'']).to_string();
    match node.kind() {
        // `import Cart from './cart'`
        "identifier" => out.push(binding(&text(node), "default")),
        "shorthand_property_identifier_pattern" => out.push(text(node)),
        "import_specifier" | "export_specifier" | "pair_pattern" => {
            let field = |name| node.child_by_field_name(name).map(text);
            if let Some(name) = field("name").or_else(|| field("key")) {
                let local = field("alias").or_else(|| field("value")).unwrap_or_else(|| name.clone());
                out.push(binding(&local, &name));
            }
        }
        "namespace_import" | "namespace_export" | "import_require_clause" => {
            if let Some(name) = node.named_child(0) {
                out.push(whole(&text(name)));
            }
        }
        _ => named_children(node).for_each(|child| collect_js_bindings(child, source, out)),
    }
}

/// The module that `require('x')` and `require('x').y` load, and what they take from it: `*` or `y`.
fn required_module<'a>(value: TsNode<'_>, source: &'a str) -> Option<(&'a str, &'a str)> {
    match value.kind() {
        "member_expression" => {
            let (module, _) = required_module(value.child_by_field_name("object")?, source)?;
            Some((module, &source[value.child_by_field_name("property")?.byte_range()]))
        }
        "call_expression" if &source[value.child_by_field_name("function")?.byte_range()] == "require" => {
            let module = value.child_by_field_name("arguments")?.named_child(0)?;
            (module.kind() == "string").then(|| (unquote(&source[module.byte_range()]), ALL))
        }
        _ => None,
    }
}

/// The text in the first quotes, also with other text around them
fn first_quoted(raw: &str) -> Option<&str> {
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
                    return Some(&raw[start..j]);
                }
                j += 1;
            }
        }
        i += 1;
    }
    None
}

fn unquote(raw: &str) -> &str {
    raw.trim().trim_matches('"').trim_matches('\'').trim_matches('`')
}

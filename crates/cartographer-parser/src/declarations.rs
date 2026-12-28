//! Which nodes declare a symbol, and what it is called.

use crate::lang::Language;
use crate::scope::type_path;
use crate::symbol_text::first_line;
use crate::tree::children;
use cartographer_store::NodeKind;
use tree_sitter::Node as TsNode;

/// A function without a declaration of its own, which gets its name from what holds it.
pub(crate) struct NamedValue<'a> {
    pub name: &'a str,
    pub function: TsNode<'a>,
    /// Of a class, an object or `exports`
    pub is_property: bool,
}

/// R's `save <- function() {}`, and in JavaScript and TypeScript `const save = () => {}`, `save = () => {}` in a
/// class, `exports.save = function () {}`, and `save: () => {}` in an object that is no local value of a function.
pub(crate) fn function_value<'a>(lang: Language, node: TsNode<'a>, source: &'a str, is_in_function: bool) -> Option<NamedValue<'a>> {
    match lang.family() {
        Language::R if node.kind() == "binary_operator" => {
            let function = node.child_by_field_name("rhs").filter(|value| value.kind() == "function_definition")?;
            let name = source[node.child_by_field_name("lhs")?.byte_range()].trim();
            (!name.is_empty()).then_some(NamedValue { name, function, is_property: false })
        }
        Language::TypeScript => js_function_value(node, source, is_in_function),
        _ => None,
    }
}

fn js_function_value<'a>(node: TsNode<'a>, source: &'a str, is_in_function: bool) -> Option<NamedValue<'a>> {
    let field = |name| node.child_by_field_name(name);
    let (name, value, is_property) = match node.kind() {
        "variable_declarator" => (field("name")?, field("value")?, false),
        "public_field_definition" | "field_definition" => (field("name").or_else(|| field("property"))?, field("value")?, true),
        "pair" if !is_in_function && is_in_declared_object(node) => (field("key")?, field("value")?, true),
        "assignment_expression" => {
            let target = field("left").filter(|left| left.kind() == "member_expression")?;
            let is_whole_module = &source[target.child_by_field_name("object")?.byte_range()] == "module";
            (target.child_by_field_name("property").filter(|_| !is_whole_module)?, field("right")?, true)
        }
        _ => return None,
    };
    // React's `useCallback(() => {})` gives the function back
    let is_callback = value.kind() == "call_expression"
        && value.child_by_field_name("function").is_some_and(|f| matches!(&source[f.byte_range()], "useCallback" | "React.useCallback"));
    let is_function = is_callback || matches!(value.kind(), "arrow_function" | "function_expression" | "generator_function");
    let is_name = matches!(name.kind(), "identifier" | "property_identifier" | "private_property_identifier");
    (is_function && is_name).then(|| NamedValue { name: &source[name.byte_range()], function: value, is_property })
}

/// `{ save: () => {} }` in `const api = { ... }` or `export default { ... }`, but not in `configure({ ... })`.
fn is_in_declared_object(pair: TsNode<'_>) -> bool {
    let holder = pair.parent().and_then(|object| object.parent());
    holder.is_some_and(|holder| match holder.kind() {
        "pair" => is_in_declared_object(holder),
        kind => matches!(kind, "variable_declarator" | "export_statement" | "assignment_expression" | "as_expression" | "satisfies_expression"),
    })
}

/// What kind of type `node` declares, if it does. Swift, Kotlin and Go have one node for several.
pub(crate) fn declared_type_kind(lang: Language, node: TsNode<'_>, source: &str) -> Option<NodeKind> {
    match node.kind() {
        "class_declaration" if lang == Language::Swift => Some(match type_keyword(node, source) {
            Some("struct") => NodeKind::Struct,
            Some("enum") => NodeKind::Enum,
            _ => NodeKind::Class,
        }),
        "class_declaration" if lang == Language::Kotlin => Some(match first_line(node, source) {
            head if head.contains("interface ") => NodeKind::Interface,
            head if head.contains("enum class ") => NodeKind::Enum,
            _ => NodeKind::Class,
        }),
        "type_spec" if lang == Language::Go => Some(match node.child_by_field_name("type")?.kind() {
            "interface_type" => NodeKind::Interface,
            "struct_type" => NodeKind::Struct,
            _ => NodeKind::Class,
        }),
        "class_declaration" | "abstract_class_declaration" | "class_definition" | "class_specifier" | "class" | "object_declaration"
        | "record_declaration" => Some(NodeKind::Class),
        "interface_declaration" | "protocol_declaration" => Some(NodeKind::Interface),
        "struct_item" | "struct_specifier" | "struct_declaration" | "record_struct_declaration" => Some(NodeKind::Struct),
        "trait_item" | "trait_declaration" => Some(NodeKind::Trait),
        "enum_declaration" | "enum_item" | "enum_specifier" => Some(NodeKind::Enum),
        _ => None,
    }
}

pub(crate) fn is_function(kind: &str) -> bool {
    is_method(kind)
        || matches!(
            kind,
            "function_declaration" | "function_definition" | "function_item" | "function_signature_item"
                | "protocol_function_declaration" | "generator_function_declaration" | "local_function_statement"
        )
}

/// Nodes that only stand in types
pub(crate) fn is_method(kind: &str) -> bool {
    matches!(
        kind,
        "method_definition" | "method_declaration" | "constructor_declaration" | "method" | "singleton_method"
            | "init_declaration" | "secondary_constructor"
    )
}

/// The name of a function, and the type that it names as its own: `Cart` for Go's `func (c *Cart) Save()` and for
/// `void Cart::save()`.
pub(crate) fn function_name(lang: Language, node: TsNode<'_>, source: &str) -> Option<(String, Option<String>)> {
    match lang {
        Language::Go if node.kind() == "method_declaration" => {
            let name = source[node.child_by_field_name("name")?.byte_range()].to_string();
            let receiver = node.child_by_field_name("receiver").and_then(|r| r.named_child(0)?.child_by_field_name("type"));
            Some((name, receiver.and_then(|named| type_path(&source[named.byte_range()]))))
        }
        Language::C | Language::Cpp if node.kind() == "function_definition" => {
            let path = c_function_path(node.child_by_field_name("declarator")?, source)?;
            Some(match path.rsplit_once("::") {
                Some((owner, name)) => (name.to_string(), Some(owner.to_string())),
                None => (path.to_string(), None),
            })
        }
        _ => declared_name(node, source).map(|name| (name, None)),
    }
}

/// The name of a type, a module or a function, from its own field or else from the first child that is a name.
pub(crate) fn declared_name(node: TsNode<'_>, source: &str) -> Option<String> {
    if let Some(n) = node.child_by_field_name("name") {
        let name = source[n.byte_range()].trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    let names = children(node).filter(|child| {
        matches!(
            child.kind(),
            "identifier" | "type_identifier" | "simple_identifier" | "property_identifier" | "qualified_name" | "name"
                | "constant" | "namespace_name" | "user_type"
        )
    });
    names.map(|name| type_name(&source[name.byte_range()])).find(|name| !name.is_empty()).map(str::to_string)
}

/// `Cart::save` in `int *Cart::save(int count)`
fn c_function_path<'a>(declarator: TsNode<'_>, source: &'a str) -> Option<&'a str> {
    let mut to_visit = vec![declarator];
    while let Some(node) = to_visit.pop() {
        if matches!(node.kind(), "identifier" | "field_identifier" | "qualified_identifier") {
            let name = source[node.byte_range()].trim();
            if !name.is_empty() {
                return Some(name);
            }
            continue;
        }
        to_visit.extend(children(node).rev());
        to_visit.extend(node.child_by_field_name("declarator"));
    }
    None
}

/// `Cart` for `&shop::Cart<T>`, `\Shop\Cart` and `Cart(int id)`
pub(crate) fn type_name(raw: &str) -> &str {
    let path = raw.trim().trim_start_matches('&').trim_start_matches('*').trim_start_matches('\\').trim_start_matches('$');
    let path = path.split(['<', '(']).next().unwrap_or("");
    path.rsplit("::").next().and_then(|name| name.rsplit('\\').next()).unwrap_or("").trim()
}

/// The word that a Swift type or extension starts with, after its modifiers
pub(crate) fn type_keyword<'a>(node: TsNode<'_>, source: &'a str) -> Option<&'a str> {
    let mut words = children(node).map(|child| source[child.byte_range()].trim());
    words.find(|word| matches!(*word, "class" | "struct" | "enum" | "actor" | "extension" | "protocol"))
}

/// `#[test]`, `@Test`, `[Fact]` and the like, before the declaration or in it
pub(crate) fn has_test_attribute(node: TsNode<'_>, source: &str) -> bool {
    let text = |node: TsNode<'_>| source[node.byte_range()].to_ascii_lowercase();
    let mut before = std::iter::successors(node.prev_sibling(), |at| at.prev_sibling())
        .take_while(|at| matches!(at.kind(), "attribute_item" | "decorator" | "attribute_list" | "marker_annotation"));
    before.any(|attribute| ["test", "fact", "theory"].iter().any(|word| text(attribute).contains(word)))
        || children(node)
            .filter(|child| matches!(child.kind(), "modifiers" | "attribute_list" | "attribute_group" | "annotation" | "attribute"))
            .any(|attribute| ["@test", "[fact", "[test"].iter().any(|word| text(attribute).contains(word)))
}

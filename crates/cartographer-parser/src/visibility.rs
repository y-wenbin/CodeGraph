//! Which symbols other files can't use, as far as the text of the declaring file proves it.

use crate::lang::Language;
use crate::symbols::strip_ext;
use crate::tree::children;
use std::collections::HashSet;
use tree_sitter::Node as TsNode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Visibility {
    /// Usable from other files, or not known to be private
    Open,
    /// Usable only below this folder. Empty for the declaring file alone.
    Private { within: String },
    /// A JavaScript or TypeScript binding, which is private unless the module hands it out
    UnlessExported,
}

const FILE_ONLY: Visibility = Visibility::Private { within: String::new() };

/// Reads a declaration's visibility. Go is missing here because the name alone decides there. Ruby,
/// Python, R and MATLAB have no rule that the text proves.
pub(crate) fn visibility(lang: Language, node: TsNode<'_>, rel_path: &str, is_in_function: bool) -> Visibility {
    match lang.family() {
        Language::TypeScript => js_visibility(node, rel_path, is_in_function),
        Language::Rust => rust_visibility(node, rel_path),
        Language::C => {
            let is_header = !matches!(rel_path.rsplit('.').next(), Some("c" | "cc" | "cpp" | "cxx"));
            // On a class member `static` has another meaning
            let is_member = node.parent().is_some_and(|p| p.kind() == "field_declaration_list");
            if !is_header && !is_member && has_modifier(node, &["static"]) { FILE_ONLY } else { Visibility::Open }
        }
        Language::Java | Language::CSharp | Language::Swift | Language::Php => {
            // C# `private protected` lets subclasses in. Partial classes and traits share their private
            // members between files.
            let is_private = has_modifier(node, &["private", "fileprivate"])
                && !has_modifier(node, &["protected"])
                && !ancestors(node).any(|a| a.kind() == "trait_declaration" || has_modifier(a, &["partial"]));
            if is_private { FILE_ONLY } else { Visibility::Open }
        }
        _ => Visibility::Open,
    }
}

fn js_visibility(node: TsNode<'_>, rel_path: &str, is_in_function: bool) -> Visibility {
    // Whoever has the object has them too
    if matches!(node.kind(), "pair" | "assignment_expression") {
        return Visibility::Open;
    }
    if matches!(node.kind(), "method_definition" | "public_field_definition" | "field_definition") {
        let is_hash_name = children(node).any(|n| n.kind() == "private_property_identifier");
        return if is_hash_name || has_modifier(node, &["private"]) { FILE_ONLY } else { Visibility::Open };
    }
    // Declaration files export everything
    if rel_path.contains(".d.") {
        return Visibility::Open;
    }
    let statement = if node.kind() == "variable_declarator" { node.parent() } else { Some(node) };
    match statement.and_then(|s| s.parent()).map(|p| p.kind()) {
        Some("export_statement") => Visibility::Open,
        Some("program") => Visibility::UnlessExported,
        _ if is_in_function => Visibility::UnlessExported,
        _ => Visibility::Open,
    }
}

/// Without `pub`, an item is usable in its own module and the modules below it.
fn rust_visibility(node: TsNode<'_>, rel_path: &str) -> Visibility {
    let is_trait_item = node.parent().and_then(|list| list.parent()).is_some_and(|owner| {
        owner.kind() == "trait_item" || owner.child_by_field_name("trait").is_some()
    });
    let is_module = node.kind() == "mod_item";
    if is_trait_item || is_module || children(node).any(|c| c.kind() == "visibility_modifier") {
        return Visibility::Open;
    }
    let (folder, file) = rel_path.rsplit_once('/').unwrap_or(("", rel_path));
    let stem = strip_ext(file);
    let within = match (stem, folder) {
        ("mod" | "lib" | "main", "") => return Visibility::Open,
        ("mod" | "lib" | "main", _) => folder.to_string(),
        (_, "") => stem.to_string(),
        _ => format!("{folder}/{stem}"),
    };
    Visibility::Private { within }
}

/// Collects the names that a JavaScript or TypeScript module hands out as values: exported, returned,
/// assigned or put in an object or array. Whoever gets such a value can call it from another file.
pub(crate) fn collect_shared_names<'a>(node: TsNode<'_>, source: &'a str, shared: &mut HashSet<&'a str>) {
    let value = match node.kind() {
        "shorthand_property_identifier" => Some(node),
        "pair" | "export_statement" | "field_definition" | "public_field_definition" => {
            node.child_by_field_name("value")
        }
        "export_specifier" => node.child_by_field_name("name"),
        "assignment_expression" => node.child_by_field_name("right"),
        "arrow_function" => node.child_by_field_name("body"),
        "return_statement" => node.named_child(0),
        "array" => {
            children(node).for_each(|item| collect_value_names(item, source, shared));
            None
        }
        _ => None,
    };
    if let Some(value) = value {
        collect_value_names(value, source, shared);
    }
}

/// `save` for `save`, `memo(save)`, `ready ? save : null` and `save as Handler`.
fn collect_value_names<'a>(value: TsNode<'_>, source: &'a str, shared: &mut HashSet<&'a str>) {
    // A long `a + b + c` nests deeper than a stack allows
    let mut to_visit = vec![value];
    while let Some(value) = to_visit.pop() {
        match value.kind() {
            "identifier" | "shorthand_property_identifier" => {
                shared.insert(&source[value.byte_range()]);
            }
            "call_expression" => to_visit.extend(value.child_by_field_name("arguments").into_iter().flat_map(children)),
            "parenthesized_expression" | "ternary_expression" | "binary_expression" | "as_expression"
            | "satisfies_expression" => to_visit.extend(children(value)),
            _ => {}
        }
    }
}

fn has_modifier(node: TsNode<'_>, words: &[&str]) -> bool {
    children(node).any(|c| {
        words.contains(&c.kind())
            || ((c.kind().contains("modifier") || c.kind() == "storage_class_specifier") && has_modifier(c, words))
    })
}

fn ancestors(node: TsNode<'_>) -> impl Iterator<Item = TsNode<'_>> {
    std::iter::successors(node.parent(), |n| n.parent())
}

//! The parent types that a declaration names.

use crate::lang::Language;
use crate::scope::type_path;
use crate::symbols::last_step;
use crate::tree::named_children;
use tree_sitter::Node as TsNode;

/// What a type has to do with its parent
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Extends,
    Implements,
    /// PHP copies the methods of a trait, but `instanceof` doesn't know it
    UsesTrait,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Parent {
    /// `shop::Base` for `shop.Base<Cart>`
    pub type_path: String,
    pub relation: Relation,
}

/// What `node` extends or implements. Only the types themselves: `Cart` is no parent in `extends Repo<Cart>`.
pub(crate) fn parents_of(lang: Language, node: TsNode<'_>, source: &str) -> Vec<Parent> {
    let mut parents = Vec::new();
    for clause in named_children(node) {
        let relation = match clause.kind() {
            "class_heritage" | "extends_type_clause" | "superclass" | "extends_interfaces" | "base_class_clause" | "base_list"
            | "delegation_specifiers" | "base_clause" | "superclasses" => Relation::Extends,
            // A call has one too
            "argument_list" if node.kind() == "class_definition" => Relation::Extends,
            "super_interfaces" | "inheritance_specifier" | "class_interface_clause" => Relation::Implements,
            _ => continue,
        };
        collect_types(clause, source, relation, &mut parents);
    }
    if lang == Language::CSharp {
        // Nothing but the name tells an interface from a class there
        for parent in &mut parents {
            let mut name = last_step(&parent.type_path).chars();
            if name.next() == Some('I') && name.next().is_some_and(char::is_uppercase) {
                parent.relation = Relation::Implements;
            }
        }
    }
    // Python's base of everything
    parents.retain(|parent| !(lang == Language::Python && parent.type_path == "object"));
    parents
}

/// The types that stand directly in `node`, without their own arguments.
pub(crate) fn collect_types(node: TsNode<'_>, source: &str, relation: Relation, out: &mut Vec<Parent>) {
    for child in named_children(node) {
        match child.kind() {
            "implements_clause" => collect_types(child, source, Relation::Implements, out),
            // Only a class has a constructor to call
            "delegation_specifier" => {
                let calls_constructor = named_children(child).any(|n| n.kind() == "constructor_invocation");
                let relation = if calls_constructor { Relation::Extends } else { Relation::Implements };
                collect_types(child, source, relation, out);
            }
            "extends_clause" | "type_list" | "constructor_invocation" | "explicit_delegation" | "primary_constructor_base_type" => {
                collect_types(child, source, relation, out);
            }
            "identifier" | "type_identifier" | "constant" | "name" | "qualified_name" | "generic_type" | "generic_name"
            | "template_type" | "qualified_identifier" | "nested_type_identifier" | "scoped_type_identifier" | "member_expression"
            | "attribute" | "subscript" | "user_type" | "scope_resolution" | "property_name" => {
                let type_path = type_path(&source[child.byte_range()]);
                out.extend(type_path.map(|type_path| Parent { type_path, relation }));
            }
            _ => {}
        }
    }
}

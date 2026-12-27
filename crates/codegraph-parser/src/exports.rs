use crate::lang::Language;
use tree_sitter::{Node as TsNode, Parser};

/// A name that a JavaScript or TypeScript module exports.
#[derive(Debug, PartialEq, Eq)]
pub struct Export {
    pub name: String,
    /// The name inside this module: `list` for `export { list as GET }`
    pub local: String,
    /// 1-based
    pub line: i64,
}

/// Every named export with a value: a function, a wrapped handler (`export const GET = withAuth(...)`),
/// or another module's export. Types are left out.
pub fn named_exports(lang: Language, source: &str) -> Vec<Export> {
    let mut parser = Parser::new();
    if parser.set_language(&lang.ts_language()).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(source, None) else {
        return Vec::new();
    };
    let text = |node: TsNode<'_>| source[node.byte_range()].to_string();
    let mut exports = Vec::new();
    let mut add = |name: TsNode<'_>, local: TsNode<'_>| {
        exports.push(Export {
            name: text(name),
            local: text(local),
            line: name.start_position().row as i64 + 1,
        });
    };

    let root = tree.root_node();
    for statement in named_children(root).filter(|n| n.kind() == "export_statement" && !is_type_only(*n)) {
        if let Some(declaration) = statement.child_by_field_name("declaration") {
            let is_type = matches!(
                declaration.kind(),
                "type_alias_declaration" | "interface_declaration" | "internal_module" | "module"
            );
            if let Some(name) = declaration.child_by_field_name("name").filter(|_| !is_type) {
                add(name, name);
            }
            for declarator in named_children(declaration).filter(|n| n.kind() == "variable_declarator") {
                let Some(name) = declarator.child_by_field_name("name") else {
                    continue;
                };
                match name.kind() {
                    "identifier" => add(name, name),
                    // `export const { GET, POST: PUT, PATCH = other } = handlers`
                    "object_pattern" => {
                        for part in named_children(name) {
                            let bound = part.child_by_field_name("value").unwrap_or(part);
                            let bound = bound.child_by_field_name("left").unwrap_or(bound);
                            add(bound, bound);
                        }
                    }
                    _ => {}
                }
            }
        }
        for clause in named_children(statement).filter(|n| n.kind() == "export_clause") {
            for specifier in named_children(clause).filter(|n| n.kind() == "export_specifier" && !is_type_only(*n)) {
                if let Some(local) = specifier.child_by_field_name("name") {
                    add(specifier.child_by_field_name("alias").unwrap_or(local), local);
                }
            }
        }
    }
    exports
}

/// The value a JavaScript or TypeScript module exports by default. `local` is empty when it has no name.
pub fn default_export(lang: Language, source: &str) -> Option<Export> {
    let mut parser = Parser::new();
    parser.set_language(&lang.ts_language()).ok()?;
    let tree = parser.parse(source, None)?;
    let export = |at: TsNode<'_>, local: Option<TsNode<'_>>| Export {
        name: "default".into(),
        local: local.map(|n| source[n.byte_range()].to_string()).unwrap_or_default(),
        line: at.start_position().row as i64 + 1,
    };
    let statements = named_children(tree.root_node()).filter(|n| n.kind() == "export_statement" && !is_type_only(*n));
    for statement in statements {
        if (0..statement.child_count()).filter_map(|i| statement.child(i)).any(|c| c.kind() == "default") {
            if let Some(declaration) = statement.child_by_field_name("declaration") {
                if declaration.kind() == "interface_declaration" {
                    continue;
                }
                return Some(export(statement, declaration.child_by_field_name("name")));
            }
            let value = statement.child_by_field_name("value")?;
            return Some(export(statement, innermost_name(value)));
        }
        let specifiers = named_children(statement)
            .filter(|n| n.kind() == "export_clause")
            .flat_map(named_children)
            .filter(|n| n.kind() == "export_specifier" && !is_type_only(*n));
        for specifier in specifiers {
            let local = specifier.child_by_field_name("name")?;
            let name = specifier.child_by_field_name("alias").unwrap_or(local);
            if &source[name.byte_range()] == "default" {
                return Some(export(specifier, Some(local)));
            }
        }
    }
    None
}

/// `handler` for `handler`, `withAuth(handler)`, `withAuth(async function handler() {})` and
/// `handler satisfies NextApiHandler`.
fn innermost_name(value: TsNode<'_>) -> Option<TsNode<'_>> {
    match value.kind() {
        "identifier" => Some(value),
        "function_expression" => value.child_by_field_name("name"),
        "call_expression" => {
            named_children(value.child_by_field_name("arguments")?).find_map(innermost_name)
        }
        "parenthesized_expression" | "as_expression" | "satisfies_expression" => innermost_name(value.named_child(0)?),
        _ => None,
    }
}

/// `export type { A }` and `export { type A }`.
fn is_type_only(node: TsNode<'_>) -> bool {
    (0..node.child_count()).filter_map(|i| node.child(i)).any(|child| child.kind() == "type")
}

fn named_children(node: TsNode<'_>) -> impl Iterator<Item = TsNode<'_>> {
    (0..node.named_child_count()).filter_map(move |i| node.named_child(i))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_form_of_named_export_is_found() {
        let source = "export async function GET() {}\n\
            export const POST = withAuth(async () => 1), PUT = h;\n\
            export const { PATCH, DELETE } = handlers;\n\
            export { list as HEAD, other };\n\
            export { OPTIONS } from './shared';\n\
            function hidden() {}\n\
            export default function page() {}\n\
            export const { TRACE = a, X: LINK = b } = h;\n";
        for lang in [Language::TypeScript, Language::Tsx, Language::JavaScript] {
            let found: Vec<_> = named_exports(lang, source)
                .into_iter()
                .map(|e| format!("{}={}:{}", e.name, e.local, e.line))
                .collect();
            assert_eq!(
                found,
                [
                    "GET=GET:1", "POST=POST:2", "PUT=PUT:2", "PATCH=PATCH:3", "DELETE=DELETE:3",
                    "HEAD=list:4", "other=other:4", "OPTIONS=OPTIONS:5", "page=page:7",
                    "TRACE=TRACE:8", "LINK=LINK:8",
                ]
            );
        }
    }

    #[test]
    fn the_default_export_is_found_through_wrappers() {
        for (source, local) in [
            ("export default async function page() {}", Some("page")),
            ("function h() {}\nexport default h;", Some("h")),
            ("export default withAuth(withLog(h), { x: 1 });", Some("h")),
            ("export default withAuth(async function h() {});", Some("h")),
            ("export default h satisfies NextApiHandler;", Some("h")),
            ("export { h as default };", Some("h")),
            ("export { default } from './other';", Some("default")),
            ("export default async (req, res) => {};", Some("")),
            ("export default interface A {}", None),
            ("export const a = 1;", None),
        ] {
            let found = default_export(Language::TypeScript, source);
            assert_eq!(found.as_ref().map(|e| e.local.as_str()), local, "{source}");
        }
    }

    #[test]
    fn types_are_not_exports() {
        let source = "export type GET = string;\nexport interface POST {}\nexport namespace PUT {}\n\
            export type { PATCH } from './a';\nexport { type DELETE } from './a';\n";
        assert_eq!(named_exports(Language::TypeScript, source), []);
    }
}

//! How a symbol is declared and what the comments above it say, for search and for readers.

use crate::lang::Language;
use crate::tree::named_children;
use cartographer_store::NodeKind;
use tree_sitter::Node as TsNode;

const MAX_SIGNATURE_CHARS: usize = 160;
pub(crate) const MAX_DOCSTRING_CHARS: usize = 300;

/// The declaration in one line and without its body, so that a search for a name finds what is called that and not
/// what uses it. Data types keep the first line, because their body declares too.
pub(crate) fn signature(node: TsNode<'_>, kind: &NodeKind, source: &str) -> String {
    let body = match kind {
        NodeKind::Struct | NodeKind::Enum | NodeKind::Interface => None,
        _ => body_of(node),
    };
    let Some(body) = body else { return first_line(node, source).to_string() };
    let head = source[node.start_byte()..body.start_byte()].split_whitespace().collect::<Vec<_>>().join(" ");
    head.trim_end_matches(['{', ' ']).trim_end_matches("=>").trim_end().chars().take(MAX_SIGNATURE_CHARS).collect()
}

pub(crate) fn first_line<'a>(node: TsNode<'_>, source: &'a str) -> &'a str {
    let line = source[node.byte_range()].lines().next().unwrap_or("").trim();
    line.char_indices().nth(MAX_SIGNATURE_CHARS).map_or(line, |(end, _)| &line[..end])
}

/// The body of a function, a class, or the function that a variable holds.
fn body_of(node: TsNode<'_>) -> Option<TsNode<'_>> {
    let direct = node.child_by_field_name("body").or_else(|| {
        named_children(node).rev().find(|child| matches!(child.kind(), "function_body" | "class_body" | "block"))
    });
    direct.or_else(|| {
        let value = ["value", "rhs", "arguments"].iter().find_map(|field| node.child_by_field_name(field))?;
        body_of(if value.kind() == "arguments" { value.named_child(0)? } else { value })
    })
}

pub(crate) fn docstring(lang: Language, node: TsNode<'_>, source: &str) -> String {
    let mut comments = Vec::new();
    let mut before = before_declaration(node);
    while let Some(at) = before {
        if at.kind().contains("comment") {
            // At the end of a line, it is about that line
            if at.prev_sibling().is_some_and(|code| !code.kind().contains("comment") && code.end_position().row == at.start_position().row) {
                break;
            }
            let text = without_comment_marks(&source[at.byte_range()]);
            if !text.is_empty() {
                comments.push(text);
            }
        } else if !is_part_of_declaration(at) {
            break;
        }
        before = before_declaration(at);
    }
    comments.reverse();
    let text = match comments.is_empty() {
        true if lang == Language::Python => python_docstring(node, source).unwrap_or_default().to_string(),
        _ => comments.join(" "),
    };
    text.chars().take(MAX_DOCSTRING_CHARS).collect()
}

fn without_comment_marks(comment: &str) -> &str {
    comment
        .trim()
        .trim_start_matches("///")
        .trim_start_matches("//!")
        .trim_start_matches("//")
        .trim_start_matches("/**")
        .trim_start_matches("/*")
        .trim_end_matches("*/")
        .trim_start_matches('#')
        .trim_start_matches('%')
        .trim()
}

/// The string that a Python body starts with
fn python_docstring<'a>(node: TsNode<'_>, source: &'a str) -> Option<&'a str> {
    let first = node.child_by_field_name("body")?.named_child(0).filter(|n| n.kind() == "expression_statement")?;
    let text = first.named_child(0).filter(|n| n.kind() == "string")?;
    Some(source[text.byte_range()].trim().trim_matches('"').trim_matches('\'').trim())
}

/// What comes before `node`, or before what it stands in when it only is the declaring part of that, as in
/// `export class Cart`. A comment before the first member of a Python or Ruby class is outside of the body.
fn before_declaration(node: TsNode<'_>) -> Option<TsNode<'_>> {
    node.prev_sibling().or_else(|| {
        let around = node.parent().filter(|parent| {
            matches!(
                parent.kind(),
                "export_statement"
                    | "lexical_declaration"
                    | "variable_declaration"
                    | "decorated_definition"
                    | "type_declaration"
                    | "template_declaration"
                    | "block"
                    | "body_statement"
            )
        });
        before_declaration(around?)
    })
}

/// Whether it can stand between a declaration and its comment: `export default`, `const`, `@Injectable()`,
/// `#[derive(Debug)]`, `template <class T>`.
fn is_part_of_declaration(node: TsNode<'_>) -> bool {
    let is_keyword = !node.is_named() && node.kind().chars().all(|c| c.is_ascii_alphabetic());
    is_keyword || matches!(node.kind(), "attribute_item" | "attribute_list" | "decorator" | "template_parameter_list")
}

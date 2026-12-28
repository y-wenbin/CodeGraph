//! Steps through a syntax tree that all of its readers need.

use crate::lang::Language;
use tree_sitter::{Node as TsNode, Parser, Tree};

/// `None` if the grammar can't be loaded.
pub(crate) fn parse(lang: Language, source: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(&lang.ts_language()).ok()?;
    parser.parse(source, None)
}

/// The 1-based line that `node` starts in
pub(crate) fn line_of(node: TsNode<'_>) -> i64 {
    node.start_position().row as i64 + 1
}

pub(crate) fn children(node: TsNode<'_>) -> impl DoubleEndedIterator<Item = TsNode<'_>> {
    (0..node.child_count()).filter_map(move |i| node.child(i))
}

/// Without punctuation and keywords
pub(crate) fn named_children(node: TsNode<'_>) -> impl DoubleEndedIterator<Item = TsNode<'_>> {
    (0..node.named_child_count()).filter_map(move |i| node.named_child(i))
}

pub(crate) fn last_named_child(node: TsNode<'_>) -> Option<TsNode<'_>> {
    node.named_child(node.named_child_count().checked_sub(1)?)
}

/// The first of `fields` that `node` has
pub(crate) fn first_field<'a>(node: TsNode<'a>, fields: &[&str]) -> Option<TsNode<'a>> {
    fields.iter().find_map(|field| node.child_by_field_name(field))
}

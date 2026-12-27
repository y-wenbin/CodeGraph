use crate::lang::{is_test_file, Language};
use std::cell::OnceCell;
use std::path::Path;
use tree_sitter::{Node as TsNode, Parser};

/// Byte ranges of string literals and comments in one source file.
///
/// The enrichment passes scan raw lines for patterns such as `app.get("/x")`. A test fixture, code
/// sample or docstring that merely *quotes* such a line is text, not an endpoint. This lets a pass
/// ask whether a match is real code. The file is only parsed once a pattern has matched.
pub struct SourceText<'a> {
    source: &'a str,
    lang: Option<Language>,
    in_test_file: bool,
    ranges: OnceCell<Option<Ranges>>,
}

/// Takes the place of a value that is only known at run time in a [`JoinedString`].
pub const RUNTIME_VALUE: char = '\0';

/// The text of a string literal, or of several that the code joins: `"SELECT id " + "FROM orders"`.
///
/// `text` is as long as the source it comes from, so positions in one are positions in the other. The
/// delimiters are blank, and interpolations and joined variables start with [`RUNTIME_VALUE`].
#[derive(Debug, PartialEq, Eq)]
pub struct JoinedString {
    pub text: String,
    pub offset: usize,
}

#[derive(Default)]
struct Ranges {
    /// Literals without their interpolations
    strings: Vec<(usize, usize)>,
    comments: Vec<(usize, usize)>,
    literals: Vec<Literal>,
}

struct Literal {
    start: usize,
    end: usize,
    interpolations: Vec<(usize, usize)>,
}

impl<'a> SourceText<'a> {
    pub fn new(rel_path: &str, source: &'a str) -> Self {
        Self {
            source,
            lang: Language::from_path_and_content(Path::new(rel_path), source),
            in_test_file: is_test_file(rel_path),
            ranges: OnceCell::new(),
        }
    }

    /// Every line with its 1-based number and the byte offset of its first character.
    pub fn lines(&self) -> impl Iterator<Item = (i64, usize, &'a str)> {
        let mut offset = 0usize;
        self.source
            .split_inclusive('\n')
            .enumerate()
            .map(move |(idx, raw)| {
                let start = offset;
                offset += raw.len();
                let line = raw.strip_suffix('\n').unwrap_or(raw);
                (idx as i64 + 1, start, line.strip_suffix('\r').unwrap_or(line))
            })
    }

    /// `offset` is executable code: neither quoted in a string literal nor commented out.
    pub fn is_code(&self, offset: usize) -> bool {
        self.ranges()
            .map(|r| find(&r.strings, offset).is_none() && find(&r.comments, offset).is_none())
            .unwrap_or(true)
    }

    /// `offset` is inside a string literal of a test file, i.e. fixture data.
    pub fn is_test_fixture(&self, offset: usize) -> bool {
        self.in_test_file && self.in_string(offset)
    }

    pub fn in_string(&self, offset: usize) -> bool {
        self.ranges()
            .map(|r| find(&r.strings, offset).is_some())
            .unwrap_or(false)
    }

    /// Where the string literal or comment around `offset` ends.
    pub fn end_of_text(&self, offset: usize) -> Option<usize> {
        let ranges = self.ranges()?;
        find(&ranges.strings, offset).or_else(|| find(&ranges.comments, offset)).map(|(_, end)| end)
    }

    /// The string literals of the file. Docstrings are left out.
    pub fn joined_strings(&self) -> Vec<JoinedString> {
        let Some(ranges) = self.ranges() else {
            return Vec::new();
        };
        let mut joined: Vec<JoinedString> = Vec::new();
        let mut last: Option<usize> = None;
        for literal in &ranges.literals {
            let text = self.literal_text(literal);
            let end_of_last = last.map(|i| joined[i].offset + joined[i].text.len());
            if end_of_last.is_some_and(|end| literal.start < end) {
                // Inside an interpolation of the last literal
                joined.push(JoinedString { text, offset: literal.start });
                continue;
            }
            let gap = end_of_last.and_then(|end| self.blank_join(ranges, end, literal.start));
            match (last, gap) {
                (Some(i), Some(gap)) => {
                    joined[i].text.push_str(&gap);
                    joined[i].text.push_str(&text);
                }
                _ => {
                    last = Some(joined.len());
                    joined.push(JoinedString { text, offset: literal.start });
                }
            }
        }
        joined
    }

    fn literal_text(&self, literal: &Literal) -> String {
        let source = &self.source[literal.start..literal.end];
        let (open, close) = delimiter_lengths(source, self.lang);
        let close_start = source.len() - close;
        let mut text = " ".repeat(open);
        let mut at = open;
        for (start, end) in &literal.interpolations {
            let (start, end) = (start - literal.start, end - literal.start);
            if start < at || end > close_start {
                continue;
            }
            text.push_str(&source[at..start]);
            push_runtime_value(&mut text, end - start);
            at = end;
        }
        text.push_str(&source[at..close_start]);
        text.push_str(&" ".repeat(close));
        // These languages also take `$name`, which their grammars leave in the text
        let has_short_form = matches!(self.lang, Some(Language::Kotlin | Language::Php));
        if has_short_form && !source.starts_with('\'') {
            blank_short_interpolations(&mut text);
        }
        text
    }

    /// The space between two joined literals, or `None` when the code does not join them.
    fn blank_join(&self, ranges: &Ranges, start: usize, end: usize) -> Option<String> {
        let mut code = String::with_capacity(end - start);
        let mut at = start;
        let first = ranges.comments.partition_point(|(_, comment_end)| *comment_end <= start);
        for (from, to) in ranges.comments[first..].iter().take_while(|(from, _)| *from < end) {
            code.push_str(&self.source[at..*from]);
            code.push_str(&" ".repeat(to - from));
            at = *to;
        }
        code.push_str(self.source.get(at..end)?);
        blank_operators(&code)
    }

    fn ranges(&self) -> Option<&Ranges> {
        self.ranges
            .get_or_init(|| {
                let mut parser = Parser::new();
                parser.set_language(&self.lang?.ts_language()).ok()?;
                let tree = parser.parse(self.source, None)?;
                let mut out = Ranges::default();
                collect(tree.root_node(), &mut out);
                // Strings inside an interpolation are visited after the text around them
                out.strings.sort_unstable();
                out.comments.sort_unstable();
                out.literals.sort_unstable_by_key(|l| l.start);
                Some(out)
            })
            .as_ref()
    }
}

/// Ranges are sorted and never overlap.
fn find(ranges: &[(usize, usize)], offset: usize) -> Option<(usize, usize)> {
    let i = ranges.partition_point(|(start, _)| *start <= offset);
    let hit = *ranges.get(i.checked_sub(1)?)?;
    (offset < hit.1).then_some(hit)
}

fn collect(root: TsNode<'_>, out: &mut Ranges) {
    // Explicit stack: deeply nested sources must not overflow the call stack. It holds the kind of each
    // parent, because `Node::parent` searches from the root.
    let mut stack = vec![(root, "")];
    while let Some((node, parent_kind)) = stack.pop() {
        let kind = node.kind();
        if node.is_named() && kind.contains("comment") {
            out.comments.push((node.start_byte(), node.end_byte()));
            continue;
        }
        if node.is_named() && is_string_literal(kind) {
            // A bare string statement is a docstring: documentation, like a comment.
            let is_docstring = parent_kind == "expression_statement";
            let list = if is_docstring { &mut out.comments } else { &mut out.strings };
            let interpolations = push_without_interpolations(node, list, &mut stack);
            if !is_docstring {
                out.literals.push(Literal {
                    start: node.start_byte(),
                    end: node.end_byte(),
                    interpolations,
                });
            }
            continue;
        }
        push_children(node, &mut stack);
    }
}

type NodeStack<'t> = Vec<(TsNode<'t>, &'static str)>;

fn push_children<'t>(node: TsNode<'t>, stack: &mut NodeStack<'t>) {
    let mut cursor = node.walk();
    let children: Vec<_> = node.children(&mut cursor).collect();
    stack.extend(children.into_iter().rev().map(|child| (child, node.kind())));
}

/// `${fetch("/api")}` inside a template string is code again, so it is left out of the literal.
fn push_without_interpolations<'t>(
    node: TsNode<'t>,
    out: &mut Vec<(usize, usize)>,
    stack: &mut NodeStack<'t>,
) -> Vec<(usize, usize)> {
    let mut start = node.start_byte();
    let mut holes = Vec::new();
    let mut pending = vec![(node, "")];
    while let Some((n, _)) = pending.pop() {
        if is_interpolation(n.kind()) {
            holes.push(n);
        } else {
            push_children(n, &mut pending);
        }
    }
    for hole in &holes {
        if hole.start_byte() > start {
            out.push((start, hole.start_byte()));
        }
        start = hole.end_byte();
    }
    if node.end_byte() > start {
        out.push((start, node.end_byte()));
    }
    let interpolations = holes.iter().map(|h| (h.start_byte(), h.end_byte())).collect();
    stack.extend(holes.into_iter().rev().map(|hole| (hole, node.kind())));
    interpolations
}

fn blank_operators(gap: &str) -> Option<String> {
    let code = gap.trim();
    let is_operator = |c: char| matches!(c, '+' | '.' | '\\') || c.is_whitespace();
    if code.chars().all(is_operator) {
        return Some(" ".repeat(gap.len()));
    }
    let joins_value = ['+', '.'].iter().any(|op| code.len() > 1 && code.starts_with(*op) && code.ends_with(*op));
    if !joins_value {
        return None;
    }
    // `'a' + f(x, y) + 'b'` is one text, `'a' + x, y + 'b'` is two
    let mut depth = 0i32;
    for c in code.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' if depth == 0 => return None,
            ')' | ']' => depth -= 1,
            ',' if depth == 0 => return None,
            ';' | '{' | '}' => return None,
            _ => {}
        }
    }
    let mut text = String::with_capacity(gap.len());
    push_runtime_value(&mut text, gap.len());
    Some(text)
}

/// Replaces `$name` by a runtime value of the same length.
fn blank_short_interpolations(text: &mut String) {
    let mut blanked = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some((before, after)) = rest.split_once('$') {
        blanked.push_str(before);
        let is_name = |c: char| c.is_alphanumeric() || c == '_';
        let len = after.find(|c| !is_name(c)).unwrap_or(after.len());
        if after.starts_with(|c: char| c.is_alphabetic() || c == '_') {
            push_runtime_value(&mut blanked, len + 1);
            rest = &after[len..];
        } else {
            blanked.push('$');
            rest = after;
        }
    }
    blanked.push_str(rest);
    *text = blanked;
}

fn push_runtime_value(text: &mut String, len: usize) {
    if len > 0 {
        text.push(RUNTIME_VALUE);
        text.push_str(&" ".repeat(len - 1));
    }
}

/// How many bytes open and close a literal, such as `r#"` and `"#`. A literal that is still being typed
/// has nothing that closes it.
fn delimiter_lengths(literal: &str, lang: Option<Language>) -> (usize, usize) {
    if literal.starts_with("<<<") {
        return (literal.find('\n').map_or(literal.len(), |i| i + 1), 0);
    }
    let end_if = |open: usize, closer: &str| {
        let has_closer = literal[open..].ends_with(closer);
        (open, if has_closer { closer.len() } else { 0 })
    };
    // Ruby: `%q(...)`
    if let Some(after_percent) = literal.strip_prefix('%') {
        let open = after_percent.find(|c: char| !c.is_ascii_alphabetic()).map_or(1, |i| i + 1);
        let closer = match literal[open..].chars().next() {
            Some('(') => ")",
            Some('[') => "]",
            Some('{') => "}",
            Some('|') => "|",
            _ => return (0, 0),
        };
        return end_if(open + 1, closer);
    }
    let after_prefix =
        literal.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || matches!(c, '#' | '@' | '$'));
    let Some(quote) = after_prefix.chars().next().filter(|c| matches!(c, '"' | '\'' | '`')) else {
        return (0, 0);
    };
    let prefix = &literal[..literal.len() - after_prefix.len()];
    // C++ raw strings: `R"tag(...)tag"`
    if prefix.ends_with('R') && matches!(lang, Some(Language::C | Language::Cpp)) {
        if let Some((tag, _)) = after_prefix[1..].split_once('(') {
            return end_if(prefix.len() + tag.len() + 2, &format!("){tag}\""));
        }
    }
    let triple = quote.to_string().repeat(3);
    let quotes = if after_prefix.starts_with(&triple) { &triple } else { &triple[..1] };
    let hashes = "#".repeat(prefix.matches('#').count());
    end_if(prefix.len() + quotes.len(), &format!("{quotes}{hashes}"))
}

fn is_string_literal(kind: &str) -> bool {
    matches!(
        kind,
        "string"
            | "string_literal"
            | "raw_string_literal"
            | "interpreted_string_literal"
            | "verbatim_string_literal"
            | "interpolated_string_expression"
            | "line_string_literal"
            | "multi_line_string_literal"
            | "multiline_string_literal"
            | "template_string"
            | "encapsed_string"
            | "heredoc"
            | "heredoc_body"
            | "nowdoc"
    )
}

fn is_interpolation(kind: &str) -> bool {
    matches!(
        kind,
        "interpolation" | "template_substitution" | "interpolated_expression"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_literals_are_found_in_every_language() {
        for (path, src) in [
            ("a.ts", "f('NEEDLE')"),
            ("a.tsx", "f(`x\nNEEDLE`)"),
            ("a.js", "f(\"NEEDLE\")"),
            ("A.java", "class A { String s = \"NEEDLE\"; }"),
            ("a.py", "x = \"\"\"\nNEEDLE\"\"\""),
            ("a.go", "package a\nvar s = `\nNEEDLE`"),
            ("a.rs", "const S: &str = r#\"\nNEEDLE\"#;"),
            ("a.R", "x <- \"NEEDLE\""),
            ("a.cpp", "auto s = R\"(\nNEEDLE)\";"),
            ("a.c", "char *s = \"NEEDLE\";"),
            ("A.cs", "class A { string s = @\"NEEDLE\"; }"),
            ("a.swift", "let s = \"\"\"\nNEEDLE\n\"\"\""),
            ("a.m", "x = 'NEEDLE';"),
            ("a.rb", "x = <<~SQL\n  NEEDLE\nSQL\n"),
            ("a.kt", "val s = \"\"\"\nNEEDLE\"\"\""),
            ("a.php", "<?php $x = <<<EOT\nNEEDLE\nEOT;\n"),
            ("a.rt", "fn f() { g(\"NEEDLE\"); }"),
        ] {
            let text = SourceText::new(path, src);
            let at = src.find("NEEDLE").unwrap();
            assert!(text.in_string(at), "{path}: literal not recognised");
            assert!(!text.is_code(at), "{path}");
            assert!(
                text.joined_strings().iter().any(|s| {
                    s.text.contains("NEEDLE") && src[s.offset..].len() >= s.text.len()
                        && s.offset + s.text.find("NEEDLE").unwrap() == at
                }),
                "{path}: text must keep its position"
            );
        }
    }

    #[test]
    fn interpolations_are_code_and_comments_are_not() {
        let src = "const u = `a ${fetch('/x')} b`; /* fetch('/y') */";
        let text = SourceText::new("a.ts", src);
        assert!(text.is_code(src.find("fetch('/x')").unwrap()));
        assert!(!text.is_code(src.find("a $").unwrap()));
        assert!(!text.is_code(src.find(" b`").unwrap()));
        assert!(!text.is_code(src.find("fetch('/y')").unwrap()));
    }

    #[test]
    fn joined_literals_become_one_text() {
        let joined = |path: &str, src: &str| -> Vec<String> {
            let words = |s: JoinedString| {
                s.text.replace(RUNTIME_VALUE, "?").split_whitespace().collect::<Vec<_>>().join(" ")
            };
            SourceText::new(path, src).joined_strings().into_iter().map(words).collect()
        };
        assert_eq!(joined("a.ts", "f('a ' + 'b', `c ${x} d`)"), ["a b", "c ? d"]);
        assert_eq!(joined("a.ts", "f('a ' + g(x) + ' b')"), ["a ? b"]);
        assert_eq!(joined("a.ts", "f(`a ${g('b')} c`, 'd')"), ["a ? c", "b", "d"]);
        assert_eq!(joined("a.ts", "f('a' + x, y + 'b')"), ["a", "b"]);
        assert_eq!(joined("a.py", "x = ('é '\n  f'b {c}')"), ["é b ?"]);
        assert_eq!(joined("a.php", "<?php $a = 'a ' . $b . ' c';"), ["a ? c"]);
        assert_eq!(joined("a.rs", "fn f() { g(r##\"a \"b\" \"##, \"\"); }"), ["a \"b\"", ""]);
    }

    #[test]
    fn unusual_and_unfinished_literals_keep_their_positions() {
        for (path, src) in [
            ("a.py", "x = R\"(日)|本\"\ny = R\"x(y)中\""),
            ("a.R", "x <- \"é"),
            ("a.swift", "let s = \"a中"),
            ("a.swift", "let s = \"\"\"\n中"),
            ("a.cpp", "auto s = R\"tag(中"),
            ("a.rb", "x = %q(中"),
            ("a.php", "<?php $x = \"中$é $"),
            ("a.kt", "val s = \"$中 \""),
            ("a.py", "x = \""),
        ] {
            for s in SourceText::new(path, src).joined_strings() {
                assert!(src.get(s.offset..s.offset + s.text.len()).is_some(), "{path}: {src}: {s:?}");
            }
        }
    }
}

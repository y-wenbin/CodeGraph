//! Changes values in a YAML text and leaves the rest of it, with its comments and its order, as it is.
//!
//! Works on the lines of block lists and block mappings. A value written in another way, such as
//! `{ id: a }`, is replaced as a whole when it changes. The caller has to check the result, because not
//! all of YAML is known here.

use serde_yaml::{Mapping, Value};
use std::ops::Range;

/// How deep the edit goes into a list entry that changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Detail {
    /// Only the values that changed
    Values,
    /// The entry as a whole
    Entries,
}

/// `text` with the changes that lead from `before`, which is what it holds, to `after`. `None` when its
/// layout can't be followed.
pub(crate) fn edit(text: &str, before: &Value, after: &Value, detail: Detail) -> Option<String> {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if let Some(last) = lines.last_mut().filter(|line| !line.ends_with('\n')) {
        last.push_str(eol);
    }
    let start = lines.iter().position(|line| !is_filler(line) && !line.starts_with("---") && !line.starts_with('%'))?;
    let head = lines[..start].concat();
    let column = indent(&lines[start]);
    let body = Editor { eol, detail }.block(&lines[start..], column, before, after)?;
    Some(head + &body)
}

/// `value` as a new text that starts with the comments of the old one, for a layout that can't be followed.
pub(crate) fn rewrite(text: &str, value: &Value) -> String {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let editor = Editor { eol: "\n", detail: Detail::Entries };
    editor.comments(&lines, 0) + &editor.render(value, 0)
}

struct Editor {
    eol: &'static str,
    detail: Detail,
}

/// An entry of a list or a mapping: the comments above it, then its own lines.
struct Entry {
    comments: Range<usize>,
    own: Range<usize>,
}

impl Editor {
    fn block(&self, lines: &[String], column: usize, before: &Value, after: &Value) -> Option<String> {
        match (before, after) {
            (Value::Mapping(before), Value::Mapping(after)) => self.mapping(lines, column, before, after),
            (Value::Sequence(before), Value::Sequence(after)) => self.list(lines, column, before, after),
            _ => None,
        }
    }

    fn mapping(&self, lines: &[String], column: usize, before: &Mapping, after: &Mapping) -> Option<String> {
        // A list may start in the column of its key
        let (entries, tail) = entries(lines, column, |line| !is_item(line))?;
        let mut out = String::new();
        let mut written = Vec::new();
        for Entry { comments, own } in entries {
            let key = key_of(&lines[own.start][column..])?;
            let new = after.get(&key);
            // It was read under another name, which only a new text of the entry can have
            if new.is_none() && !before.contains_key(&key) && !is_empty(&lines[own.clone()].concat(), &key) {
                return None;
            }
            if new.is_some() || !before.contains_key(&key) {
                out += &lines[comments].concat();
                out += &match new {
                    Some(new) if before.get(&key) != Some(new) => {
                        self.value(&lines[own], column, &key, before.get(&key).unwrap_or(&Value::Null), new)
                    }
                    _ => lines[own].concat(),
                };
            }
            written.push(key);
        }
        for (key, new) in after.iter().filter(|(key, new)| !written.contains(key) && before.get(key) != Some(new)) {
            let new = without_known(before.get(key), new);
            out += &self.render(&Value::Mapping(Mapping::from_iter([(key.clone(), new)])), column);
        }
        Some(out + &lines[tail].concat())
    }

    /// A changed value, with its key and its comments.
    fn value(&self, lines: &[String], column: usize, key: &Value, before: &Value, after: &Value) -> String {
        let first = lines.iter().skip(1).position(|line| !is_filler(line)).map(|at| at + 1);
        let is_block = lines[0].split_once(':').is_some_and(|(_, rest)| is_filler(rest));
        if let Some(first) = first.filter(|_| is_block) {
            if let Some(body) = self.block(&lines[1..], indent(&lines[first]), before, after) {
                return lines[0].clone() + &body;
            }
        }
        let entry = Value::Mapping(Mapping::from_iter([(key.clone(), after.clone())]));
        self.comments(lines, column) + &self.render(&entry, column)
    }

    fn list(&self, lines: &[String], column: usize, before: &[Value], after: &[Value]) -> Option<String> {
        let (entries, tail) = entries(lines, column, is_item)?;
        // An empty list would become `null`
        if entries.len() != before.len() || after.is_empty() {
            return None;
        }
        let mut left: Vec<usize> = (0..before.len()).collect();
        let mut out = String::new();
        for new in after {
            let same = left
                .iter()
                .position(|&i| before[i] == *new)
                .or_else(|| left.iter().position(|&i| new.get("id").is_some_and(|id| before[i].get("id") == Some(id))));
            let Some(at) = same.map(|at| left.remove(at)) else {
                out += &self.render(&Value::Sequence(vec![new.clone()]), column);
                continue;
            };
            let Entry { comments, own } = &entries[at];
            out += &lines[comments.clone()].concat();
            out += &if before[at] == *new {
                lines[own.clone()].concat()
            } else {
                self.item(&lines[own.clone()], column, &before[at], new)
            };
        }
        Some(out + &lines[tail].concat())
    }

    fn item(&self, lines: &[String], column: usize, before: &Value, after: &Value) -> String {
        // With a space for the dash, the lines are those of a block of their own
        let mut block = lines.to_vec();
        block[0].replace_range(column..=column, " ");
        if self.detail == Detail::Values && !is_filler(&block[0]) {
            if let Some(mut out) = self.block(&block, indent(&block[0]), before, after) {
                out.replace_range(column..=column, "-");
                return out;
            }
        }
        self.comments(lines, column) + &self.render(&Value::Sequence(vec![after.clone()]), column)
    }

    fn render(&self, value: &Value, column: usize) -> String {
        let text = serde_yaml::to_string(value).unwrap_or_default();
        let indented = text.lines().map(|line| match line {
            "" => self.eol.to_string(),
            _ => format!("{:column$}{line}{}", "", self.eol),
        });
        indented.collect()
    }

    /// The comments in `lines`, each on a line of its own.
    fn comments(&self, lines: &[String], column: usize) -> String {
        comments_in(lines).into_iter().map(|text| format!("{:column$}{text}{}", "", self.eol)).collect()
    }
}

/// Splits a block into the entries that start in `column`, and what follows the last one. Comments belong to
/// the entry below them.
fn entries(lines: &[String], column: usize, starts: fn(&str) -> bool) -> Option<(Vec<Entry>, Range<usize>)> {
    // A comment that is further to the right belongs to the entry around it, or is no comment but text
    let is_between = |line: &String| is_filler(line) && indent(line) <= column;
    let without_fillers = |from: usize, to: usize| from + lines[from..to].iter().rposition(|l| !is_between(l)).map_or(0, |at| at + 1);
    let mut found: Vec<Entry> = Vec::new();
    for (i, line) in lines.iter().enumerate().filter(|(_, line)| !is_filler(line)) {
        match indent(line) {
            at if at == column && starts(&line[column..]) => {
                let comments = found.last_mut().map_or(0, |last| {
                    last.own.end = without_fillers(last.own.start, i);
                    last.own.end
                });
                found.push(Entry { comments: comments..i, own: i..lines.len() });
            }
            at if at < column || found.is_empty() => return None,
            // The items of a list in the column of its key
            at if at == column && !is_item(&line[column..]) => return None,
            _ => {}
        }
    }
    let last = found.last_mut()?;
    last.own.end = without_fillers(last.own.start, lines.len());
    let tail = last.own.end..lines.len();
    Some((found, tail))
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// Whether a line has nothing but a comment, if that.
fn is_filler(line: &str) -> bool {
    let text = line.trim();
    text.is_empty() || text.starts_with('#')
}

fn is_item(line: &str) -> bool {
    line.strip_prefix('-').is_some_and(|rest| rest.starts_with(char::is_whitespace))
}

fn key_of(line: &str) -> Option<Value> {
    let end = line.match_indices(':').map(|(at, _)| at).find(|at| line[at + 1..].starts_with(char::is_whitespace))?;
    let key: Value = serde_yaml::from_str(&line[..end]).ok()?;
    key.is_string().then_some(key)
}

/// Whether an entry says nothing, so that it's left out of what was read.
fn is_empty(entry: &str, key: &Value) -> bool {
    let value = serde_yaml::from_str::<Mapping>(entry).ok().and_then(|mut entry| entry.remove(key));
    match value.unwrap_or_default() {
        Value::Null => true,
        Value::String(text) => text.is_empty(),
        Value::Sequence(items) => items.is_empty(),
        Value::Mapping(entries) => entries.is_empty(),
        _ => false,
    }
}

/// `after` without the entries that the text doesn't mention, because they have their default.
fn without_known(before: Option<&Value>, after: &Value) -> Value {
    let (Some(Value::Mapping(before)), Value::Mapping(after)) = (before, after) else { return after.clone() };
    let changed = after.iter().filter(|(key, new)| before.get(key) != Some(new));
    Value::Mapping(changed.map(|(key, new)| (key.clone(), without_known(before.get(key), new))).collect())
}

fn comments_in(lines: &[String]) -> Vec<&str> {
    let mut found = Vec::new();
    let mut quote = None;
    let mut text_column = None;
    for line in lines {
        // The lines of a `|` text have no comments
        if text_column.is_some_and(|column| line.trim().is_empty() || indent(line) > column) {
            continue;
        }
        text_column = None;
        let mut before = ' ';
        let mut is_escaped = false;
        let mut code = line.trim_end();
        for (at, c) in code.char_indices() {
            match quote {
                Some(_) if is_escaped => is_escaped = false,
                Some(open) if c == open => quote = None,
                Some(open) => is_escaped = open == '"' && c == '\\',
                // `''` stands for a quote inside of quotes
                None if matches!(c, '"' | '\'') && (before.is_whitespace() || "[{,:'".contains(before)) => quote = Some(c),
                None if c == '#' && before.is_whitespace() => {
                    found.push(&code[at..]);
                    code = &code[..at];
                    break;
                }
                None => {}
            }
            before = c;
        }
        let header = code.trim_end().trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-'));
        if quote.is_none() && [": |", ": >", "- |", "- >"].iter().any(|end| header.ends_with(end)) {
            text_column = Some(indent(line));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "\
# Head
---
version: 1 # fixed
features:
  # About pay
  - id: pay   # do not rename
    name: \"Pay # 1\"
    text: |
      # no comment
      line
    # Deep
    tickets:
    - A-1 # first

  # About ship
  - { id: ship, name: 'It''s' } # flow
  # End of the list
# Tail
other: x
";

    fn edited(text: &str, change: impl Fn(&mut Value)) -> String {
        let before: Value = serde_yaml::from_str(text).unwrap();
        let mut after = before.clone();
        change(&mut after);
        let out = edit(text, &before, &after, Detail::Values).unwrap();
        assert_eq!(serde_yaml::from_str::<Value>(&out).unwrap(), after, "{out}");
        out
    }

    fn list<'a>(value: &'a mut Value, key: &str) -> &'a mut Vec<Value> {
        value[key].as_sequence_mut().unwrap()
    }

    #[test]
    fn nothing_changes_without_a_change() {
        assert_eq!(edited(TEXT, |_| {}), TEXT);
    }

    #[test]
    fn only_what_changed_is_written() {
        assert_eq!(edited(TEXT, |v| v["other"] = "y".into()), TEXT.replace("other: x", "other: y"));
        let named = edited(TEXT, |v| v["features"][0]["name"] = "Paid".into());
        assert_eq!(named, TEXT.replace("\"Pay # 1\"", "Paid"));
        let renamed = edited(TEXT, |v| v["features"][0]["text"] = "new".into());
        assert_eq!(renamed, TEXT.replace("|\n      # no comment\n      line", "new"));
        let longer = edited(TEXT, |v| list(&mut v["features"][0], "tickets").push("B-2".into()));
        assert_eq!(longer, TEXT.replace("# first\n", "# first\n    - B-2\n"));
        let new_key = edited(TEXT, |v| v["features"][0]["owner"] = "me".into());
        assert_eq!(new_key, TEXT.replace("# first\n", "# first\n    owner: me\n"));
    }

    #[test]
    fn entries_come_and_go_with_their_comments() {
        let added = edited(TEXT, |v| list(v, "features").push(serde_yaml::from_str("{ id: new }").unwrap()));
        assert_eq!(added, TEXT.replace("# flow\n", "# flow\n  - id: new\n"));
        let removed = edited(TEXT, |v| drop(list(v, "features").remove(0)));
        assert!(!removed.contains("About pay") && !removed.contains("Deep") && removed.contains("\n  # About ship\n  - { id: ship"), "{removed}");
        let turned = edited(TEXT, |v| list(v, "features").reverse());
        assert!(turned.contains("# About ship\n  - { id: ship, name: 'It''s' } # flow\n  # About pay\n  - id: pay"), "{turned}");
        assert!(edited(TEXT, |v| list(v, "features").clear()).contains("features: []\n"));
    }

    #[test]
    fn a_replaced_value_keeps_its_comments() {
        let flow = edited(TEXT, |v| v["features"][1]["name"] = "New".into());
        assert_eq!(flow, TEXT.replace("- { id: ship, name: 'It''s' } # flow", "# flow\n  - id: ship\n    name: New"));
        let scalar = edited(TEXT, |v| v["version"] = 2.into());
        assert_eq!(scalar, TEXT.replace("version: 1 # fixed", "# fixed\nversion: 2"));
    }

    #[test]
    fn only_comments_are_taken_for_comments() {
        let text = r##"a: "\\" # one
b: ["x \" # no", 'it''s # no', it's] # two
c: >- # three
  text # no

  # no
d: a#b
"##;
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        assert_eq!(comments_in(&lines), ["# one", "# two", "# three"]);
    }

    #[test]
    fn a_key_that_was_read_under_another_name_gets_the_new_one() {
        let text = "- rationale: r # one\n  id: a\n- id: b\n  text: ''\n";
        let read = |line: i64| serde_yaml::from_str::<Value>(&format!("[{{ id: a, why: r, line: {line} }}, {{ id: b, line: {line} }}]")).unwrap();
        let out = edit(text, &read(1), &read(2), Detail::Values).unwrap();
        assert_eq!(out, "# one\n- id: a\n  why: r\n  line: 2\n- id: b\n  text: ''\n  line: 2\n");
    }

    #[test]
    fn line_ends_stay_as_they_are() {
        let text = "a: 1\r\nb: 2 # two";
        assert_eq!(edited(text, |v| v["a"] = 3.into()), "a: 3\r\nb: 2 # two\r\n");
    }

    #[test]
    fn unknown_layouts_are_refused() {
        let value = |text: &str| serde_yaml::from_str::<Value>(text).unwrap();
        for text in ["{ a: 1 }", "? a\n: 1\n"] {
            assert_eq!(edit(text, &value("a: 1"), &value("a: 2"), Detail::Values), None, "{text}");
        }
        assert_eq!(rewrite("{ a: 1 } # one\n", &value("a: 2")), "# one\na: 2\n");
    }
}

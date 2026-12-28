//! A note goes stale when the code it describes changes, and only then.

use crate::support::*;
use serde_json::{json, Value};

const TWO: &str = "export function first() {\n  return 1;\n}\n\nexport function second() {\n  return 2;\n}\n";

/// A note about the code at `line` of a committed `a.ts`
fn noted(text: &str, line: usize) -> Project {
    let mut project = Project::new(&[("a.ts", text)]);
    project.git(&["init", "-q"]);
    let commit = project.commit("start");
    note(&mut project, "Note", "a.ts", line, &commit).unwrap();
    project
}

fn note(project: &mut Project, name: &str, file: &str, line: usize, commit: &str) -> Result<Value, String> {
    let note = json!({ "name": name, "summary": "Returns a number.", "source_file": file, "line": line, "verified_commit": commit });
    project.ask("upsert_concept", note)
}

/// The names of the stale notes
fn stale(project: &mut Project) -> Vec<String> {
    let store = project.store();
    let notes = rows(&store, "SELECT name || '=' || coalesce(json_extract(metrics_json, '$.stale'), 'none') FROM nodes WHERE kind = 'concept'");
    notes.into_iter().filter_map(|n| n.strip_suffix("=1").map(str::to_string)).collect()
}

fn check(text: &str, line: usize, edits: &[(&str, &str, bool)]) {
    for (edit, new_text, is_stale) in edits {
        let mut project = noted(text, line);
        assert!(stale(&mut project).is_empty(), "before `{edit}`");
        project.write("a.ts", new_text);
        assert_eq!(!stale(&mut project).is_empty(), *is_stale, "{edit}");
        project.write("a.ts", text);
        assert!(stale(&mut project).is_empty(), "undone: {edit}");
    }
}

#[test]
fn only_a_change_of_the_code_counts() {
    check(TWO, 6, &[
        ("Windows line endings", &TWO.replace('\n', "\r\n"), false),
        ("a comment above", &TWO.replace("\nexport function second", "\n// about it\nexport function second"), false),
        ("a comment inside", &TWO.replace("  return 2", "  // about it\n  return 2"), true),
        ("the other function", &TWO.replace("return 1", "return 3"), false),
        ("the code", &TWO.replace("return 2", "return 3"), true),
        ("the signature", &TWO.replace("second()", "second(n = 1)"), true),
        ("moved below", &format!("export function zero() {{}}\n\n{TWO}"), false),
        ("renamed", &TWO.replace("second", "third"), true),
        ("gone", "export function first() {}\n", true),
        ("empty", "", true),
    ]);
}

#[test]
fn identical_functions_can_trade_places() {
    let [one, two] = ["export function first() { return 0; }\n", "export function second() { return 0; }\n"];
    check(&format!("{one}{two}"), 2, &[
        ("reordered", &format!("{two}{one}"), false),
        ("the note's one is gone", one, true),
        ("the other one is gone", two, false),
    ]);
    let same = "export function pick(a: string) { return a; }\n";
    let other = "export function pick(a: number) { return a; }\n";
    check(&format!("{same}{other}"), 2, &[
        ("the overload changed", &format!("{same}{}", other.replace("return a", "return -a")), true),
        ("only the other overload changed", &format!("{}{other}", same.replace("return a", "return a + a")), false),
        ("reordered", &format!("{other}{same}"), false),
    ]);
}

#[test]
fn notes_without_a_symbol_follow_their_line() {
    check("// settings\nlimit = 5;\nother = 6;", 3, &[
        ("the last line changed", "// settings\nlimit = 5;\nother = 7;", true),
        ("a final newline", "// settings\nlimit = 5;\nother = 6;\n", false),
        ("the line before it", "// settings\nlimit = 9;\nother = 6;", false),
        ("moved up", "other = 6;\nlimit = 5;", false),
    ]);
}

#[test]
fn a_renamed_file_makes_its_note_stale_until_it_is_back() {
    let mut project = noted(TWO, 6);
    project.git(&["mv", "a.ts", "b.ts"]);
    assert_eq!(stale(&mut project), ["Note"]);
    project.git(&["mv", "b.ts", "a.ts"]);
    assert!(stale(&mut project).is_empty());
}

#[test]
fn a_collected_commit_does_not_make_a_note_stale() {
    let mut project = noted(TWO, 6);
    project.git(&["commit", "-q", "--amend", "-m", "rewritten"]);
    project.git(&["reflog", "expire", "--expire=now", "--all"]);
    project.git(&["gc", "-q", "--prune=now"]);
    assert!(stale(&mut project).is_empty());
}

#[test]
fn a_broken_knowledge_file_is_kept_and_reported() {
    let mut project = noted(TWO, 6);
    let path = project.root.join(".cartographer/knowledge.yaml");
    let broken = std::fs::read_to_string(&path).unwrap() + "concepts: [\n<<<<<<< HEAD\n";
    std::fs::write(&path, &broken).unwrap();
    let freshness = project.sync();
    assert_eq!(freshness["enrichment"], "failed", "{freshness}");
    let head = project.git(&["rev-parse", "HEAD"]);
    assert!(note(&mut project, "Another", "a.ts", 1, &head).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
}

#[test]
fn notes_of_older_versions_keep_their_reason() {
    let mut project = noted(TWO, 6);
    let commit = project.git(&["rev-parse", "HEAD"]);
    project.write(".cartographer/knowledge.yaml", format!(
        "version: 1\nconcepts:\n- id: concept::old\n  kind: concept\n  name: Old\n  summary: Returns two.\n  rationale: The API wants it.\n  source_file: a.ts\n  line: 6\n  verified_commit: {commit}\n  author: agent\n  updated_at: 1700000000\nlinks: []\n"
    ));
    assert!(stale(&mut project).is_empty());
    let why = rows(&project.store(), "SELECT json_extract(metrics_json, '$.why') FROM nodes WHERE id = 'concept::old'");
    assert_eq!(why.into_iter().collect::<Vec<_>>(), ["The API wants it."]);
    project.write("a.ts", TWO.replace("return 2", "return 3"));
    assert_eq!(stale(&mut project), ["Old"]);
}

#[test]
fn a_note_outside_of_a_symbol_says_what_it_is_attached_to() {
    let mut project = Project::new(&[("a.ts", format!("// All amounts are in cents.\n\n\n{TWO}").as_str()), ("README.md", "# Shop\n")]);
    project.git(&["init", "-q"]);
    let commit = project.commit("start");
    let saved = note(&mut project, "Cents", "a.ts", 1, &commit).unwrap();
    let reason = &saved["reasons"][0];
    let message = reason["message"].as_str().unwrap_or_default();
    assert_eq!(reason["code"], "anchored_to_file", "{saved}");
    assert!(message.contains("`a.ts`") && message.contains("`first` (line 4) and `second` (line 8)"), "{message}");
    let about_file = project.data("context_pack", json!({ "target": "file::a.ts" }));
    assert_eq!(listed(&about_file["agent_knowledge"])[0]["name"], "Cents", "{about_file}");
    let shown = cartographer_graph::knowledge_for_node(&project.root, "file::a.ts").unwrap();
    assert_eq!(shown.concepts.len(), 1);

    let unknown_file = note(&mut project, "Shop", "README.md", 1, &commit).unwrap();
    assert_eq!(unknown_file["reasons"][0]["code"], "anchored_to_unindexed_file", "{unknown_file}");
    let inside = note(&mut project, "One", "a.ts", 5, &commit).unwrap();
    assert!(inside.get("reasons").is_none(), "{inside}");
}

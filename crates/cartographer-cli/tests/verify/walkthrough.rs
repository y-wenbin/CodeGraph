//! A walkthrough compares with the commit where the branch started, whatever happened to either side since.

use crate::support::*;
use cartographer_cli::pr_walkthrough::{generate_pr_walkthrough, PrWalkthroughReport};
use cartographer_graph::AnswerStatus;
use serde_json::json;
use tempfile::tempdir;

/// One commit on `main`
fn repo() -> Project {
    let project = Project::new(&[
        ("src/a.ts", "export function first() {}\n"),
        ("src/b.ts", "import { first } from './a';\nexport function second() { first(); }\n"),
    ]);
    project.git(&["init", "-q", "-b", "main"]);
    project.commit("start");
    project
}

fn compare(project: &mut Project, base: &str) -> PrWalkthroughReport {
    let store = project.store();
    generate_pr_walkthrough(&project.root, &store, base).unwrap()
}

fn has_reason(report: &PrWalkthroughReport, code: &str) -> bool {
    report.reasons.iter().any(|r| r.code == code)
}

#[test]
fn the_same_commit_changes_nothing() {
    let mut project = repo();
    for base in ["main", "HEAD"] {
        let report = compare(&mut project, base);
        assert!(report.changed_files.is_empty() && !report.base_moved, "{report:?}");
        assert!(report.structural_diff.added_edges.is_empty() && report.structural_diff.removed_edges.is_empty());
        assert!(report.no_tests_reason.is_some());
    }
}

#[test]
fn only_the_side_of_the_branch_counts() {
    let mut project = repo();
    let start = project.git(&["rev-parse", "HEAD"]);
    project.git(&["checkout", "-q", "-b", "work"]);
    project.write("src/mine.ts", "export function mine() {}\n");
    project.commit("mine");

    let ahead = compare(&mut project, "main");
    assert_eq!((ahead.added_files, ahead.base_moved), (vec!["src/mine.ts".to_string()], false));

    project.git(&["checkout", "-q", "main"]);
    project.write("src/theirs.ts", "export function theirs() {}\n");
    project.write("src/a.ts", "export function first() { theirs(); }\n");
    project.commit("theirs");
    project.git(&["checkout", "-q", "work"]);
    let diverged = compare(&mut project, "main");
    assert_eq!(diverged.changed_files, ["src/mine.ts"]);
    assert!(diverged.base_moved && start.starts_with(&diverged.merge_base_sha), "{diverged:?}");

    // Only the base went on
    project.git(&["checkout", "-q", "--detach", &start]);
    let behind = compare(&mut project, "main");
    assert!(behind.changed_files.is_empty() && behind.base_moved, "{behind:?}");
}

#[test]
fn a_base_that_is_gone_is_an_error() {
    let mut project = repo();
    let store = project.store();
    for base in ["gone", "", "--output=x", "main..HEAD", "deadbeef"] {
        let result = generate_pr_walkthrough(&project.root, &store, base);
        assert!(result.is_err(), "{base:?}: {result:?}");
    }
}

#[test]
fn uncommitted_edits_count_and_untracked_files_are_mentioned() {
    let mut project = repo();
    project.write("src/a.ts", "export function first() { return 1; }\n");
    project.write("src/new.ts", "import { first } from './a';\nexport function third() { first(); }\n");
    let report = compare(&mut project, "main");
    assert_eq!(report.changed_files, ["src/a.ts"]);
    assert!(has_reason(&report, "untracked_files_not_compared"), "{:?}", report.reasons);
    assert_eq!(report.status, AnswerStatus::Partial);

    project.git(&["add", "-A"]);
    let staged = compare(&mut project, "main");
    assert_eq!(staged.added_files, ["src/new.ts"]);
    assert!(!has_reason(&staged, "untracked_files_not_compared"));
    assert_eq!(staged.structural_diff.added_edges.len(), 2, "{:?}", staged.structural_diff);
}

#[test]
fn a_rename_is_a_deletion_and_an_addition() {
    let mut project = repo();
    project.git(&["mv", "src/a.ts", "src/größe und mehr.ts"]);
    project.write("src/b.ts", "import { first } from './größe und mehr';\nexport function second() { first(); }\n");
    project.commit("rename");
    let report = compare(&mut project, "HEAD~1");
    assert_eq!(report.deleted_files, ["src/a.ts"]);
    assert_eq!(report.added_files, ["src/größe und mehr.ts"]);
    let targets = |edges: &[cartographer_store::SnapshotEdgeRecord]| -> Vec<String> { edges.iter().map(|e| e.dst_id.clone()).collect() };
    assert!(targets(&report.structural_diff.added_edges).contains(&"function::src/größe und mehr.ts::first".to_string()), "{:?}", report.structural_diff);
    assert!(targets(&report.structural_diff.removed_edges).contains(&"function::src/a.ts::first".to_string()));
}

#[test]
fn a_submodule_does_not_break_it() {
    let module = repo();
    let mut project = repo();
    let module_path = module.root.to_string_lossy().replace('\\', "/");
    project.git(&["submodule", "add", "-q", &module_path, "vendor/module"]);
    project.commit("add a module");
    let report = compare(&mut project, "HEAD~1");
    assert_eq!(report.added_files, [".gitmodules", "vendor/module"]);
}

#[test]
fn a_shallow_clone_without_the_common_commit_is_an_error() {
    let project = repo();
    project.git(&["checkout", "-q", "-b", "work"]);
    project.write("src/mine.ts", "export function mine() {}\n");
    project.commit("mine");
    project.git(&["checkout", "-q", "main"]);
    project.write("src/a.ts", "export function first() { return 2; }\n");
    project.commit("theirs");
    let clone = tempdir().unwrap();
    let raw = project.root.to_string_lossy().replace('\\', "/");
    let url = if raw.starts_with('/') { format!("file://{raw}") } else { format!("file:///{raw}") };
    git(clone.path(), &["clone", "-q", "--depth", "1", "--no-single-branch", "-b", "work", &url, "."]);
    let error = generate_pr_walkthrough(clone.path(), &fresh_index(clone.path()), "origin/main").unwrap_err();
    assert!(error.to_string().contains("fetch"), "{error}");
}

#[test]
fn file_names_are_no_markup() {
    #[cfg(unix)]
    let (names, check_file, expected_escaped): (&[&str], &str, &[&str]) = (
        &["a`b.ts", "a|b.ts", "<script>x<!--.ts", "a](javascript:x).ts", "a\n## b.ts", "*_~&lt;.ts"],
        "main:a|b.ts",
        &[r"a\`b.ts", r"a\|b.ts", r"\<script\>", r"a\](javascript", r"a ## b.ts", r"\*\_\~\&lt;"],
    );
    #[cfg(not(unix))]
    let (names, check_file, expected_escaped): (&[&str], &str, &[&str]) = (
        &["a`b.ts", "a](b).ts", "a_~&lt;.ts", "a[b](c).ts"],
        "main:a`b.ts",
        &[r"a\`b.ts", r"a\](b).ts", r"a\_\~\&lt;.ts", r"a\[b\](c).ts"],
    );
    let mut project = Project::new(&[("main.ts", "export function run() {}\n")]);
    project.git(&["init", "-q", "-b", "main"]);
    for name in names {
        project.write(name, "export const same = 1;\n");
    }
    project.commit("start");
    let old_version = project.git(&["rev-parse", check_file]);
    for name in names {
        project.write(name, "import { run } from './main';\nexport function go() { run(); }\n");
    }
    project.commit("change");
    // They all had the same content, which is one object. Without it the report must name them.
    let (dir, file) = old_version.split_at(2);
    std::fs::remove_file(project.root.join(".git/objects").join(dir).join(file)).unwrap();
    let report = compare(&mut project, "HEAD~1");
    assert!(has_reason(&report, "base_files_unread"), "{report:?}");
    let line = report.markdown.lines().find(|line| line.contains("could not be read")).unwrap();
    for escaped in expected_escaped {
        assert!(line.contains(escaped), "{escaped}: {line}");
    }
    assert!(!report.markdown.lines().any(|line| line.starts_with("## b.ts")), "{}", report.markdown);
}

#[test]
fn a_walkthrough_compares_from_where_the_branch_started() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write(root, "a.ts", "export function alpha() { return 1; }\n");
    write(root, "b.ts", "export function beta() { return 1; }\n");
    // Enrichment links this screen to its file, on one side of the comparison only
    write(root, "Shop.tsx", "export function Shop() { return <button onClick={buy}>Buy</button>; }\n");
    git(root, &["init", "-q", "-b", "main"]);
    commit(root, "start");
    git(root, &["checkout", "-qb", "feature"]);
    write(root, "a.ts", "export function alpha() { return gamma(); }\nexport function gamma() { return 2; }\n");
    commit(root, "feature");

    let before = generate_pr_walkthrough(root, &fresh_index(root), "main").unwrap();
    assert!(!before.base_moved && before.merge_base_sha == before.base_tip_sha);

    git(root, &["checkout", "-q", "main"]);
    write(root, "b.ts", "export function beta() { return delta(); }\nexport function delta() { return 2; }\n");
    commit(root, "main moves on");
    git(root, &["tag", "-am", "a tag has its own hash", "v1"]);
    git(root, &["checkout", "-q", "--detach", "feature"]);

    for base in ["main", "v1"] {
        let after = generate_pr_walkthrough(root, &fresh_index(root), base).unwrap();
        assert_eq!(after.changed_files, ["a.ts"]);
        assert!(after.structural_diff.removed_edges.is_empty(), "{:?}", after.structural_diff);
        assert_eq!(after.structural_diff.added_edges.len(), 1);
        assert!(after.base_moved && after.merge_base_sha == before.merge_base_sha);
        assert_ne!(after.base_tip_sha, after.merge_base_sha);
        assert!(after.markdown.contains("Newer commits on"));
    }

    // Edits that are not committed count, and new files say that they do not
    write(root, "b.ts", "export function beta() { return 3; }\n");
    write(root, "new.ts", "export function fresh_index() {}\n");
    let dirty = generate_pr_walkthrough(root, &fresh_index(root), "main").unwrap();
    assert_eq!(dirty.changed_files, ["a.ts", "b.ts"]);
    assert_eq!(dirty.status, AnswerStatus::Partial);
    assert!(dirty.reasons.iter().any(|r| r.code == "untracked_files_not_compared"));
    let head = generate_pr_walkthrough(root, &fresh_index(root), "HEAD").unwrap();
    assert_eq!((head.changed_files, head.base_moved), (vec!["b.ts".to_string()], false));
}

#[test]
fn a_walkthrough_without_a_common_commit_is_an_error() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("origin");
    write(&root, "a.ts", "export function a() {}\n");
    git(&root, &["init", "-q", "-b", "main"]);
    commit(&root, "start");
    git(&root, &["checkout", "-qb", "feature"]);
    write(&root, "a.ts", "export function a() { return 1; }\n");
    commit(&root, "feature");
    git(&root, &["checkout", "-q", "main"]);
    write(&root, "b.ts", "export function b() {}\n");
    commit(&root, "main moves on");

    let shallow = dir.path().join("shallow");
    let url = format!("file://{}", root.display());
    git(dir.path(), &["clone", "-q", "--depth", "1", "--no-single-branch", &url, "shallow"]);
    let error = generate_pr_walkthrough(&shallow, &fresh_index(&shallow), "origin/feature").unwrap_err();
    assert!(error.to_string().contains("git fetch --unshallow"), "{error}");

    git(&root, &["checkout", "-q", "--orphan", "other"]);
    commit(&root, "unrelated");
    let error = generate_pr_walkthrough(&root, &fresh_index(&root), "main").unwrap_err();
    assert!(error.to_string().contains("share no history"), "{error}");
}

#[test]
fn a_walkthrough_covers_every_changed_symbol() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let source = |value: usize| -> String {
        (0..120).map(|i| format!("export function fn_{i:03}() {{ return {value}; }}\n")).collect()
    };
    write(root, "many.ts", source(1));
    write(root, "tests/last.test.ts", "import { fn_119 } from '../many';\nfn_119();\n");
    git(root, &["init", "-q"]);
    commit(root, "start");
    write(root, "many.ts", source(2));
    let walkthrough = generate_pr_walkthrough(root, &fresh_index(root), "HEAD").unwrap();
    assert!(
        walkthrough.tests_to_run.iter().any(|t| t.via_kind == "TESTS"),
        "the last of 120 symbols has a test: {:?}",
        walkthrough.tests_to_run
    );

    write(root, "many.ts", source(1));
    write(root, "notes.md", "nothing to index");
    git(root, &["add", "."]);
    let docs = generate_pr_walkthrough(root, &fresh_index(root), "HEAD").unwrap();
    assert_eq!(docs.no_tests_reason.unwrap().code, "no_indexed_symbols_changed");
}

#[test]
fn a_walkthrough_reads_old_files_like_the_index_does() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let utf16 = |text: &str| -> Vec<u8> {
        format!("\u{feff}{text}").encode_utf16().flat_map(u16::to_le_bytes).collect()
    };
    let wide = "export function a() { return b(); }\nexport function b() {}\n";
    // C++ only shows after the part of a file that decides
    let header = format!("{}\nint add(int x) {{ return x; }}\nnamespace shop {{ class Cart {{}}; }}\n", "// c\n".repeat(2000));
    write(root, "wide.ts", utf16(wide));
    write(root, "late.h", &header);
    #[cfg(unix)]
    write(root, "odd\t\"name\".ts", wide);
    git(root, &["init", "-q"]);
    commit(root, "a");
    write(root, "wide.ts", utf16(&format!("{wide}// c\n")));
    write(root, "late.h", format!("{header}// c\n"));
    #[cfg(unix)]
    write(root, "odd\t\"name\".ts", format!("{wide}// c\n"));

    let walkthrough = generate_pr_walkthrough(root, &fresh_index(root), "HEAD").unwrap();
    let expected: &[&str] =
        if cfg!(unix) { &["late.h", "odd\t\"name\".ts", "wide.ts"] } else { &["late.h", "wide.ts"] };
    assert_eq!(walkthrough.changed_files, expected);
    let diff = serde_json::to_value(&walkthrough).unwrap()["structural_diff"].clone();
    assert_eq!((&diff["added_edges"], &diff["removed_edges"]), (&json!([]), &json!([])));
}

#[test]
fn a_walkthrough_reads_both_sides_in_the_same_language() {
    let dir = tempdir().unwrap();
    let header = "namespace shop {\nclass Cart {\npublic:\n  int total() { return add(1); }\n  int add(int x) { return x; }\n};\n}\n";
    // The project is a folder inside a larger git repo
    let project = dir.path().join("libs/cart");
    write(&project, "cart.h", header);
    git(dir.path(), &["init", "-q"]);
    commit(dir.path(), "a");
    write(&project, "cart.h", format!("{header}// a comment\n"));
    let walkthrough = generate_pr_walkthrough(&project, &fresh_index(&project), "HEAD").unwrap();
    assert_eq!(walkthrough.changed_files, ["cart.h"]);
    let diff = serde_json::to_value(&walkthrough).unwrap()["structural_diff"].clone();
    assert_eq!((&diff["added_edges"], &diff["removed_edges"]), (&json!([]), &json!([])));
}

#[test]
fn a_new_cycle_and_the_tests_of_a_change_are_reported() {
    let mut project = Project::new(&[
        ("src/b.ts", "export function helperB(x: number) { return x * 2; }\n"),
        ("src/a.ts", "import { helperB } from './b';\nexport function runA(x: number) { return helperB(x) + 1; }\n"),
        ("tests/b.test.ts", "import { helperB } from '../src/b';\nexport function testHelperB() { return helperB(3); }\n"),
    ]);
    project.git(&["init", "-q"]);
    project.commit("start");
    project.write("src/b.ts", "import { runA } from './a';\nexport function helperB(x: number) { return x > 0 ? x * 2 : runA(1); }\n");
    project.commit("close a cycle");

    let report = compare(&mut project, "HEAD~1");
    assert!(report.changed_files.contains(&"src/b.ts".to_string()) && !report.structural_diff.added_edges.is_empty());
    assert_eq!(report.new_cycles.len(), 1);
    assert!(report.tests_to_run.iter().any(|t| t.symbol.name == "testHelperB"));
    for title in ["The Cartographer PR Architecture Walkthrough", "New Circular Dependencies"] {
        assert!(report.markdown.contains(title), "{title}: {}", report.markdown);
    }
}

#[test]
fn a_file_name_in_any_script_is_shown_as_it_is() {
    let mut project = Project::new(&[("src/決済.ts", "export function payV1() { return 1; }\n")]);
    project.git(&["init", "-q"]);
    project.commit("start");
    project.write("src/決済.ts", "export function payV1() { return 2; }\nexport function payV2() { return payV1(); }\n");
    project.commit("change");
    assert_eq!(compare(&mut project, "HEAD~1").changed_files, ["src/決済.ts"]);
    let store = project.store();
    for option in ["--version", "-p"] {
        assert!(generate_pr_walkthrough(&project.root, &store, option).is_err(), "git must not read {option} as an option");
    }
}

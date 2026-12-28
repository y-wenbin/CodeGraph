//! An answer matches the files on disk, or names the ones it does not match.

use crate::server::{request, serve};
use crate::support::*;
use serde_json::json;
use std::fs;

const A: &str = "export function first() {}\n";

fn repo() -> Project {
    let mut project = Project::new(&[("a.ts", A), ("b.ts", "import { first } from './a';\nexport function second() { first(); }\n")]);
    assert_eq!(symbols(&mut project, "a.ts"), ["first"]);
    project
}

fn symbols(project: &mut Project, file: &str) -> Vec<String> {
    let store = project.store();
    rows(&store, &format!("SELECT name FROM nodes WHERE kind = 'function' AND file_path = '{file}'")).into_iter().collect()
}

#[test]
fn a_deleted_file_is_gone_from_the_next_answer() {
    let mut project = repo();
    fs::remove_file(project.root.join("a.ts")).unwrap();
    assert_eq!(symbols(&mut project, "a.ts"), [""; 0]);
    assert_eq!(project.data("context_pack", json!({ "target": "function::a.ts::first" }))["status"], "not_found");
}

#[cfg(unix)]
#[test]
fn an_unreadable_file_is_named() {
    let mut project = repo();
    let path = project.root.join("a.ts");
    project.write("a.ts", "export function renamed() {}\n");
    let Some(()) = lock_file(&path) else { return };
    let answer = project.ask("context_pack", json!({ "target": "second" })).unwrap();
    assert!(answer["warning"].as_str().unwrap().contains("a.ts"), "{answer}");
    unlock_file(&path);
    assert_eq!(symbols(&mut project, "a.ts"), ["renamed"]);
    assert!(project.sync().get("files_not_refreshed").is_none());
}

#[cfg(unix)]
#[test]
fn a_symlink_loop_does_not_hang_or_repeat() {
    let mut project = repo();
    std::os::unix::fs::symlink(&project.root, project.root.join("loop")).unwrap();
    std::os::unix::fs::symlink("itself.ts", project.root.join("itself.ts")).unwrap();
    let files = rows(&project.store(), "SELECT path FROM files");
    assert_eq!(files.into_iter().collect::<Vec<_>>(), ["a.ts", "b.ts"]);
}

#[test]
fn a_file_replaced_by_binary_or_grown_too_big_leaves_nothing_behind() {
    let big = format!("{A}//{}\n", "x".repeat(50 << 20));
    for text in ["\0\u{1}\u{2}binary", &big] {
        let mut project = repo();
        project.write("a.ts", text);
        assert!(symbols(&mut project, "a.ts").is_empty());
        project.write("a.ts", A);
        assert_eq!(symbols(&mut project, "a.ts"), ["first"]);
    }
}

#[test]
fn a_file_that_grew_too_big_is_named() {
    let mut project = repo();
    project.write("a.ts", format!("{A}//{}\n", "x".repeat(2 << 20)));
    let answer = project.ask("context_pack", json!({ "target": "second" })).unwrap();
    assert!(answer.to_string().contains("a.ts"), "{answer}");
}

#[test]
fn an_edit_with_an_old_modification_time_is_noticed() {
    let mut project = repo();
    let path = project.root.join("a.ts");
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    project.write("a.ts", "export function renamed() {}\n");
    fs::File::options().write(true).open(&path).unwrap().set_modified(modified).unwrap();
    assert_eq!(symbols(&mut project, "a.ts"), ["renamed"]);

    // Of the same length as well
    #[cfg(unix)]
    {
        project.write("a.ts", "export function another() {}\n");
        fs::File::options().write(true).open(&path).unwrap().set_modified(modified).unwrap();
        assert_eq!(symbols(&mut project, "a.ts"), ["another"]);
    }
}

/// Files that change while the first index and the syncs run
#[test]
fn edits_during_indexing_are_not_lost() {
    let names: Vec<String> = (0..60).map(|i| format!("f{i}.ts")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), A)).collect();
    let mut project = Project::new(&files);
    let root = project.root.clone();
    let writer = std::thread::spawn(move || {
        for round in 0..20 {
            for i in 0..60 {
                write(&root, &format!("f{i}.ts"), format!("export function round{round}() {{}}\n"));
            }
        }
    });
    while !writer.is_finished() {
        project.sync();
    }
    writer.join().unwrap();
    let found = rows(&project.store(), "SELECT DISTINCT name FROM nodes WHERE kind = 'function'");
    assert_eq!(found.into_iter().collect::<Vec<_>>(), ["round19"]);
}

/// 1,200 levels are read, and 6,000 are not. Either way the server goes on, whose threads have small stacks.
#[test]
fn a_file_that_is_nested_too_deep_is_named() {
    let nested = |levels| format!("export function third() {{ {}first(){}; }}\nfunction first() {{}}\n", "(".repeat(levels), ")".repeat(levels));
    let mut project = repo();
    let server = serve(&mut project);
    for (levels, is_read) in [(1_200, true), (6_000, false)] {
        project.write("c.ts", nested(levels));
        let (status, body) = request(&server, "POST", "/api/reindex", "");
        assert_eq!((status, body.contains("c.ts")), (200, !is_read), "{levels}: {body:.300}");
        let (status, body) = request(&server, "GET", "/api/ego?id=function::c.ts::third", "");
        assert_eq!((status, body.contains("function::c.ts::first")), (200, is_read), "{levels}: {body:.300}");
        let answer = project.ask("context_pack", json!({ "target": "third" })).unwrap();
        let partly_read = &answer["freshness"]["files_partly_read"]["files"][0];
        assert_eq!(partly_read["path"] == "c.ts", !is_read, "{levels}: {}", answer["freshness"]);
        assert!(is_read || partly_read["reason"] == "1 of 2 lines are nested too deep, first at line 1", "{partly_read}");
        assert!(answer["freshness"]["files_not_refreshed"].is_null(), "{}", answer["freshness"]);
    }
    server.shutdown();
}

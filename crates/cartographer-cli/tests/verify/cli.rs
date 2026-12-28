//! The commands say the same as the tools: what is wrong on stderr, and "not found" with the exit code.

use crate::support::*;
use serde_json::{json, Value};
use std::process::{Command, Output};

/// Runs `the-cartographer <args>` in the project.
fn run(project: &Project, args: &[&str]) -> Output {
    Command::new(program())
        .args(args)
        .current_dir(&project.root)
        .env("CARTOGRAPHER_REPO", &project.root)
        .env("CARTOGRAPHER_HOME", project.root.join(".cartographer/home"))
        .output()
        .unwrap()
}

fn printed(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|e| panic!("{e}: {output:?}"))
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn what_is_not_found_fails_the_command() {
    let mut project = Project::fixture("product-demo");
    project.sync();
    for args in [["arch", "--scope", "zzz"], ["product", "--scope", "zzz"], ["overview", "--scope", "zzz"]] {
        let output = run(&project, &args);
        assert_eq!((output.status.code(), &printed(&output)["status"]), (Some(1), &json!("not_found")), "{args:?}: {output:?}");
    }
    for args in [&["impact", "zzz"] as &[_], &["context", "zzz"], &["trace", "zzz"], &["ticket", "zzz"], &["diff", "zzz"], &["annotate", "zzz", "--body", "note"]] {
        assert_eq!(run(&project, args).status.code(), Some(1), "{args:?}");
    }
    for args in [&["arch"] as &[_], &["product"], &["overview"], &["impact", "saveOrderRecord"], &["locate", "zzz"]] {
        assert_eq!(run(&project, args).status.code(), Some(0), "{args:?}");
    }
}

#[test]
fn an_unknown_kind_is_explained() {
    let mut project = Project::fixture("product-demo");
    let answer = project.ask("locate", json!({ "query": "checkout", "kind": "nope" })).unwrap();
    let reason = &answer["reasons"][0];
    assert_eq!((&answer["data"], &reason["code"]), (&json!([]), &json!("unknown_kind")), "{answer}");
    let message = reason["message"].as_str().unwrap();
    assert!(message.contains("`nope`") && message.contains("`ui_element`"), "{message}");
    let output = run(&project, &["locate", "checkout", "--kind", "nope"]);
    assert_eq!((output.status.code(), printed(&output)), (Some(0), json!([])));
    assert!(stderr(&output).contains(message), "{output:?}");

    let known = project.ask("locate", json!({ "query": "checkout", "kind": "button" })).unwrap();
    assert!(known.get("reasons").is_none(), "{known}");
    assert_eq!(stderr(&run(&project, &["locate", "checkout", "--kind", "button"])), "");
}

#[test]
fn an_unknown_setting_is_named() {
    let mut project = Project::new(&[("a.ts", "export function run() {}\n")]);
    for (config, unknown, nearest) in [
        ("index:\n  max_file_byte: 5\n", "index.max_file_byte", "index.max_file_bytes"),
        ("index:\n  storage_mode: central\n", "index.storage_mode", "index.max_file_bytes"),
        ("max_file_bytes: 5\n", "max_file_bytes", "index.max_file_bytes"),
        ("designs:\n  custom_url_patterns:\n    - { provider: a, host_contains: b, hosts: c }\n", "designs.custom_url_patterns.hosts", "designs.custom_url_patterns.host_contains"),
        ("tickets:\n  field_mappings:\n    jira: { id: key, titel: name }\n", "tickets.field_mappings.jira.titel", "tickets.field_mappings.*.title"),
    ] {
        project.write(".cartographer/config.yaml", config);
        let expected = format!("`{unknown}` (nearest valid key: `{nearest}`)");
        for (tool, arguments) in [("locate", json!({ "query": "run" })), ("impact_analysis", json!({ "targets": ["run"] })), ("arch_map", json!({}))] {
            let answer = project.ask(tool, arguments).unwrap();
            assert!(answer["warning"].as_str().is_some_and(|w| w.contains(&expected)), "{config}: {answer}");
        }
        let output = run(&project, &["locate", "run"]);
        assert!(output.status.success() && stderr(&output).contains(&expected), "{output:?}");
    }
    project.write(".cartographer/config.yaml", "index:\n  max_file_bytes: 90000\ntickets:\n  field_mappings:\n    jira: { id: key }\ndesigns:\n  prototype_dirs: [a, b]\n");
    assert!(project.ask("locate", json!({ "query": "run" })).unwrap().get("warning").is_none());
    assert_eq!(stderr(&run(&project, &["locate", "run"])), "");
}

#[test]
fn a_map_has_no_empty_summaries() {
    let mut project = Project::fixture("polyglot");
    project.sync();
    for level in ["domains", "modules"] {
        let map = printed(&run(&project, &["arch", "--level", level]));
        let domains = map["domains"].as_array().unwrap();
        assert!(!domains.is_empty() && domains.iter().all(|d| d["summary"] != ""), "{map}");
        assert_eq!(domains.iter().any(|d| d["summary"].is_string()), level == "modules", "{map}");
    }
}

#[test]
fn a_note_is_saved_from_the_command_line() {
    let mut project = Project::new(&[("a.ts", "export function run() {}\n")]);
    project.sync();
    let output = run(&project, &["annotate", "run", "--body", "Called at night", "--kind", "adr", "--author", "me"]);
    let note = printed(&output);
    let expected = json!({ "target_id": "function::a.ts::run", "body": "Called at night", "kind": "adr", "author": "me" });
    assert!(output.status.success(), "{output:?}");
    for (field, value) in expected.as_object().unwrap() {
        assert_eq!(&note[field], value, "{note}");
    }
    assert!(std::fs::read_to_string(project.root.join(".cartographer/annotations.yaml")).unwrap().contains("Called at night"));
    let pack = project.data("context_pack", json!({ "target": "run" }));
    assert_eq!(pack["annotations"][0]["body"], "Called at night");

    let refused = run(&project, &["annotate", "rnu", "--body", "lost"]);
    assert_eq!((refused.status.code(), refused.stdout.is_empty()), (Some(1), true), "{refused:?}");
    assert!(stderr(&refused).contains("target not found: `rnu`"), "{refused:?}");
    assert_eq!(rows(&project.store(), "SELECT body FROM annotations").len(), 1);
}

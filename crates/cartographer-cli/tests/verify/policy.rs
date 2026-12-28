//! `the-cartographer check` fails closed: a gate that checked nothing, or was not understood, does not pass.

use crate::support::*;
use cartographer_graph::{evaluate_policy, PolicyCheckReport};
use cartographer_store::{Edge, EdgeKind, GraphStore, Node, NodeKind, Provenance};
use std::path::Path;
use tempfile::tempdir;

/// `web` reaches `db` over a certain link, and `lib` reaches it over a guess.
fn layers() -> Project {
    Project::new(&[
        ("web/page.ts", "import { readRows } from '../db/rows';\nexport function page() { readRows(); }\nexport class PageController { show() { readRows(); } }\n"),
        ("db/rows.ts", "export function readRows() {}\nexport function dropEveryRow() {}\n"),
        ("lib/job.ts", "export function job() { dropEveryRow(); }\n"),
    ])
}

fn check(project: &mut Project, policy: &str) -> Result<PolicyCheckReport, String> {
    let store = project.store();
    project.write(".cartographer/policy.yaml", policy);
    evaluate_policy(&project.root, &store, None).map_err(|e| e.to_string())
}

fn rule(from: &str, to: &str, more: &str) -> String {
    format!("forbid_paths:\n  - {{ name: layers, from: '{from}', to: '{to}'{more} }}\n")
}

#[test]
fn a_broken_rule_is_found() {
    let mut project = layers();
    for (from, to) in [
        ("web/**", "db/**"),
        ("web", "db"),
        ("web/*.ts", "**/rows.ts"),
        ("function::web/page.ts::page", "function::db/rows.ts::readRows"),
        ("page", "readRows"),
        ("kind:function", "db/**"),
        ("  web/**  ", "db/**"),
    ] {
        let report = check(&mut project, &rule(from, to, "")).unwrap();
        assert!(!report.passed && report.violations[0].category == "forbid_paths", "{from} -> {to}: {report:?}");
    }
    let clean = check(&mut project, &rule("db/**", "web/**", "")).unwrap();
    assert!(clean.passed && clean.summary.rules_evaluated == 1, "{clean:?}");
}

#[test]
fn a_selector_that_matches_nothing_fails() {
    let mut project = layers();
    for (from, to) in [("wbe/**", "db/**"), ("web/**", "bd/**"), ("", "db/**"), ("kind:functoin", "db/**"), ("web/{a,b}.ts", "db/**"), ("Web/**", "db/**"), ("/web/**", "db/**")] {
        let report = check(&mut project, &rule(from, to, "")).unwrap();
        assert!(!report.passed && report.summary.rules_not_evaluated == 1, "{from} -> {to}: {report:?}");
        assert_eq!(report.violations[0].category, "unevaluated_rule", "{from} -> {to}");
        let allowed = check(&mut project, &rule(from, to, ", allow_empty: true")).unwrap();
        assert!(allowed.passed && allowed.summary.rules_not_evaluated == 1, "{from} -> {to}: {allowed:?}");
    }
    // It excuses an empty layer, not a broken rule
    assert!(!check(&mut project, &rule("web/**", "db/**", ", allow_empty: true")).unwrap().passed);
}

#[test]
fn what_is_not_understood_is_an_error() {
    let mut project = layers();
    for policy in [
        "forbid_path: []\n",
        "max_cycle: 0\n",
        &rule("web/**", "db/**", ", max_dept: 3"),
        "forbid_paths: { name: layers, from: a, to: b }\n",
        "forbid_paths:\n  - name: layers\n    from: a\n",
        "- forbid_paths\n",
        "just text\n",
        "forbid_paths: [\n",
        "min_confidence: 90\n",
        "min_confidence: -0.1\n",
        "min_confidence: .nan\n",
        "min_confidence: high\n",
        &rule("web/**", "db/**", ", min_confidence: 1.5"),
        "min_e2e_coverage: 80\n",
        "max_cycles: -1\n",
        "max_cycles: 0\nmax_cycles: 5\n",
    ] {
        let result = check(&mut project, policy);
        assert!(result.is_err(), "{policy}: {result:?}");
    }
}

#[test]
fn a_guessed_link_is_counted_and_not_followed() {
    let mut project = layers();
    let report = check(&mut project, &rule("lib/**", "db/**", "")).unwrap();
    assert!(report.passed, "{report:?}");
    assert_eq!(report.summary.low_confidence_edges_ignored, 1);
    assert_eq!(report.forbid_path_checks[0].low_confidence_edges_ignored, 1);
    assert!(!check(&mut project, &rule("lib/**", "db/**", ", min_confidence: 0.5")).unwrap().passed);
}

#[test]
fn a_rule_for_a_class_covers_its_methods() {
    let report = check(&mut layers(), &rule("PageController", "db/**", "")).unwrap();
    assert!(!report.passed, "{report:?}");
}

#[test]
fn a_container_on_either_side_covers_what_is_in_it() {
    let mut project = Project::new(&[(
        "a.ts",
        "export class Page { show() { new Repo().save(); } }\nexport class Repo { save() {} }\nexport class Other { run() {} }\n",
    )]);
    for (from, to, passes) in [
        ("Page", "Repo", false),
        ("Page", "save", false),
        ("show", "Repo", false),
        ("Repo", "Page", true),
        ("Page", "Other", true),
    ] {
        let report = check(&mut project, &rule(from, to, ", min_confidence: 0.1")).unwrap();
        assert_eq!(report.passed, passes, "{from} -> {to}: {report:?}");
        // The rule says how many nodes the selector itself found
        assert_eq!((report.forbid_path_checks[0].from_matches, report.forbid_path_checks[0].to_matches), (1, 1));
    }
}

/// Whether `the-cartographer check` exits with 0
fn passes(repo: &Path, from: &Path, policy: &Path) -> bool {
    let home = repo.join("home");
    let env = [("CARTOGRAPHER_REPO", repo.to_str().unwrap()), ("CARTOGRAPHER_HOME", home.to_str().unwrap())];
    cartographer(from, &["check", "--policy", policy.to_str().unwrap()], &env).0 == 0
}

#[test]
fn a_rule_covers_paths_over_several_files() {
    let mut project = Project::new(&[
        ("db/repo.ts", "export function queryUsers() { return 'SELECT id FROM users'; }\n"),
        ("helper/bridge.ts", "import { queryUsers } from '../db/repo';\nexport function loadBridge() { return queryUsers(); }\n"),
        ("web/page.ts", "import { loadBridge } from '../helper/bridge';\nexport function renderPage() { return loadBridge(); }\n"),
    ]);
    let policy = format!("version: 1\n{}max_cycles: 0\n", rule("web/**", "db/**", ", max_depth: 5"));
    let broken = check(&mut project, &policy).unwrap();
    assert!(!broken.passed && broken.violations.iter().any(|v| v.category == "forbid_paths" && v.path.len() >= 3), "{broken:?}");

    project.write("web/page.ts", "export function renderPage() { return 'clean'; }\n");
    let clean = check(&mut project, &policy).unwrap();
    assert!(clean.passed, "{clean:?}");
}

#[test]
fn a_policy_that_does_not_exist_fails_the_command() {
    let project = layers();
    project.git(&["init", "-q"]);
    project.write(".cartographer/policy.yaml", rule("web/**", "db/**", ""));
    assert!(!passes(&project.root, &project.root, Path::new(".cartographer/policy.yaml")), "the rule is broken");
    assert!(!passes(&project.root, &project.root, Path::new("policies/none.yaml")));
}

#[test]
fn the_usual_policy_path_is_not_taken_for_no_policy() {
    let project = layers();
    project.git(&["init", "-q"]);
    project.write(".cartographer/policy.yaml", rule("web/**", "db/**", ""));
    assert!(!passes(&project.root, &project.root.join("web"), Path::new(".cartographer/policy.yaml")), "from a subfolder");
    assert!(!passes(&project.root, &project.root, Path::new("other/.cartographer/policy.yaml")), "a wrong path");
}

#[test]
fn a_folder_does_not_cover_what_another_one_adds_to_its_types() {
    let mut project = Project::new(&[
        ("src/lib.rs", "pub mod domain;\npub mod infra;\n"),
        ("src/domain/mod.rs", "pub struct Order;\n"),
        ("src/infra/mod.rs", "use crate::domain::Order;\npub fn write_row() {}\nimpl Order {\n    pub fn store(&self) { write_row(); }\n}\n"),
    ]);
    let layers = check(&mut project, &rule("src/domain/**", "src/infra/**", "")).unwrap();
    assert!(layers.passed, "{layers:?}");
    let by_name = check(&mut project, &rule("Order", "write_row", "")).unwrap();
    assert!(!by_name.passed, "{by_name:?}");
}

#[test]
fn a_file_without_a_rule_fails() {
    let mut project = layers();
    for policy in ["", "version: 1\n", "# forbid_paths: later\n", "forbid_paths: []\n", "min_confidence: 0.8\nfail_on_design_drift: false\n"] {
        let report = check(&mut project, policy).unwrap();
        assert!(!report.passed && report.violations[0].category == "unevaluated_rule", "{policy}: {report:?}");
    }
    std::fs::remove_file(project.root.join(".cartographer/policy.yaml")).unwrap();
    let store = project.store();
    assert!(evaluate_policy(&project.root, &store, None).unwrap().passed, "no policy is fine");
}

/// `web/page.ts` calls `lib/bridge.ts` (certain), which calls `db/repo.ts` at `confidence`.
fn check_layers(policy: &str, confidence: f64) -> anyhow::Result<PolicyCheckReport> {
    let dir = tempdir().unwrap();
    write(dir.path(), ".cartographer/policy.yaml", policy);
    let mut store = GraphStore::open_in_memory().unwrap();
    let nodes = [("page", "web/page.ts"), ("bridge", "lib/bridge.ts"), ("repo", "db/repo.ts")]
        .map(|(id, file)| Node::new(id, NodeKind::Function, id, id, file, 1, 2));
    store.upsert_nodes(&nodes)?;
    store.upsert_edges(&[
        Edge::new("page", "bridge", EdgeKind::Calls, Provenance::AstExtracted, 0.95, 1),
        Edge::new("bridge", "repo", EdgeKind::Calls, Provenance::Inferred, confidence, 1),
    ])?;
    evaluate_policy(dir.path(), &store, None)
}

fn categories(report: &PolicyCheckReport) -> Vec<&str> {
    report.violations.iter().map(|v| v.category.as_str()).collect()
}

#[test]
fn a_rule_that_matches_nothing_fails_unless_it_may() {
    let rule = "forbid_paths:\n  - { name: layers, from: 'wbe/**', to: 'db/**'";
    let typo = check_layers(&format!("{rule} }}\n"), 0.95).unwrap();
    assert!(!typo.passed);
    assert_eq!(categories(&typo), ["unevaluated_rule"]);
    let message = &typo.violations[0].message;
    assert!(message.contains("this rule checked 0 files: `from: wbe/**` matched 0 nodes."), "{message}");
    assert_eq!((typo.summary.rules_evaluated, typo.summary.rules_not_evaluated), (0, 1));

    let allowed = check_layers(&format!("{rule}, allow_empty: true }}\n"), 0.95).unwrap();
    assert!(allowed.passed);
    assert_eq!((allowed.summary.rules_evaluated, allowed.summary.rules_not_evaluated), (0, 1));

    // The other rules need something to check too, and a misspelled key is no rule at all
    let others = check_layers("max_cycles: 0\nfail_on_design_drift: true\nmin_e2e_coverage: 0.5\n", 0.95).unwrap();
    assert_eq!(categories(&others), ["unevaluated_rule", "unevaluated_rule"]);
    assert_eq!((others.summary.rules_evaluated, others.summary.rules_not_evaluated), (1, 2));
    assert!(check_layers("max_cycle: 0\n", 0.95).is_err());
    assert!(check_layers("min_confidence: 90\n", 0.95).is_err());

    let dir = tempdir().unwrap();
    let check = |policy: &str| {
        evaluate_policy(dir.path(), &GraphStore::open_in_memory().unwrap(), Some(&dir.path().join(policy)))
    };
    assert!(check("polcy.yaml").is_err());
    assert!(check(".cartographer/policy.yaml").is_err(), "whoever names a file expects it to be there");
    let none = evaluate_policy(dir.path(), &GraphStore::open_in_memory().unwrap(), None).unwrap();
    assert!(none.passed, "a repository can have no policy");
}

#[test]
fn a_guessed_link_does_not_break_a_rule_but_is_counted() {
    let rule = "forbid_paths:\n  - { name: layers, from: 'web/**', to: 'db/**'";
    let guessed = check_layers(&format!("{rule} }}\n"), 0.65).unwrap();
    assert!(guessed.passed, "{:?}", guessed.violations);
    assert_eq!(guessed.summary.low_confidence_edges_ignored, 1);
    let check = &guessed.forbid_path_checks[0];
    assert_eq!((check.low_confidence_edges_ignored, check.min_confidence), (1, 0.90));

    let certain = check_layers(&format!("{rule} }}\n"), 0.90).unwrap();
    assert_eq!(categories(&certain), ["forbid_paths"]);
    assert_eq!(certain.violations[0].path.len(), 3);
    assert_eq!(certain.summary.low_confidence_edges_ignored, 0);

    let lower_everywhere = check_layers(&format!("min_confidence: 0.6\n{rule} }}\n"), 0.65).unwrap();
    assert!(!lower_everywhere.passed);
    let rule_wins = check_layers(&format!("min_confidence: 0.6\n{rule}, min_confidence: 0.8 }}\n"), 0.65).unwrap();
    assert!(rule_wins.passed);
}

//! Notes of agents and people: what they are attached to, when they are stale, and who confirmed them.

use crate::server::{get, serve};
use crate::support::*;
use cartographer_cli::pipeline::run_adaptive_enrichment;
use cartographer_graph::{
    context_pack, knowledge_for_node, load_knowledge_manifest, review_knowledge_item, upsert_agent_concept, ContextIntent, KnowledgeApplyReport,
};
use cartographer_parser::sync_dirty_files;
use cartographer_store::{GraphStore, NodeKind, Provenance};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use tempfile::tempdir;

const LIMITS: &str = "import { now } from './clock';\nconst WINDOW = 60;\n\nexport function retryLimit(tier: string) {\n  if (tier === 'pro') return 120;\n  return 60;\n}\n\nexport function other() {\n  return now();\n}\n";
const RETRY_LIMIT: &str = "export function retryLimit(tier: string) {\n  if (tier === 'pro') return 120;\n  return 60;\n}\n";

/// A committed git repository with one file, `src/limits.ts`
struct Repo {
    project: Project,
    store: GraphStore,
    head: String,
}

impl Repo {
    fn new() -> Self {
        let mut project = Project::new(&[("src/limits.ts", LIMITS)]);
        project.git(&["init", "-q"]);
        let head = project.commit("start");
        let store = project.store();
        Self { project, store, head }
    }

    /// Calls an MCP tool, with a current anchor on `return 60;` unless `args` has another
    fn call(&mut self, tool: &str, args: Value) -> Result<Value, String> {
        let mut arguments = json!({ "source_file": "src/limits.ts", "line": 6, "verified_commit": self.head });
        arguments.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        Ok(self.project.ask(tool, arguments)?["data"].take())
    }

    fn save(&mut self, args: Value) -> Result<Value, String> {
        let mut concept = json!({ "name": "Retry limit", "summary": "Retries stop at 60 per minute." });
        concept.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        self.call("upsert_concept", concept)
    }

    fn link_to_retry_limit(&mut self, args: Value) -> Value {
        let target = self.store.locate("retryLimit", None, 1).unwrap()[0].node.id.clone();
        let mut link = json!({ "src_id": "concept::retry-limit", "dst_id": target });
        link.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        self.call("link_nodes", link).unwrap()
    }

    fn apply(&mut self) -> KnowledgeApplyReport {
        sync_dirty_files(&self.project.root, &mut self.store).unwrap();
        run_adaptive_enrichment(&self.project.root, &mut self.store, None).unwrap().knowledge
    }

    fn edit(&mut self, text: &str) -> KnowledgeApplyReport {
        self.project.write("src/limits.ts", text);
        self.apply()
    }

    fn concept(&self) -> cartographer_graph::AgentConcept {
        load_knowledge_manifest(&self.project.root).unwrap().concepts[0].clone()
    }

    fn yaml(&self) -> String {
        fs::read_to_string(self.project.root.join(".cartographer/knowledge.yaml")).unwrap()
    }

    /// The first note about `retryLimit` that `context_pack` gives an agent, or `null`
    fn packed_note(&mut self) -> Value {
        let pack = self.call("context_pack", json!({ "target": "retryLimit", "token_budget": 4000 })).unwrap();
        pack.get("agent_knowledge").map_or(Value::Null, |notes| listed(notes)[0].clone())
    }
}

#[test]
fn an_edit_of_the_anchored_symbol_makes_the_note_stale_until_it_is_undone() {
    let mut repo = Repo::new();
    repo.save(json!({})).unwrap();
    assert_eq!(repo.apply().stale_concepts, 0);

    let report = repo.edit(&LIMITS.replace("return 60;", "return 3;"));
    assert_eq!((report.stale_concepts, report.stale_changed, report.stale_gone), (1, 1, 0));
    let reason = repo.concept().stale_reason;
    assert!(reason.contains("retryLimit") && reason.contains("changed"), "{reason}");

    assert_eq!(repo.edit(LIMITS).stale_concepts, 0);
    assert_eq!(repo.concept().stale_reason, "");
}

#[test]
fn edits_elsewhere_moves_and_reformatting_keep_the_note() {
    let mut repo = Repo::new();
    repo.save(json!({})).unwrap();
    let rest = LIMITS.replace(RETRY_LIMIT, "");
    for (what, text, line) in [
        ("unrelated function edited", LIMITS.replace("return now();", "return now() + 1;"), 6),
        ("moved to the end", format!("{rest}\n{RETRY_LIMIT}"), rest.lines().count() as i64 + 4),
        ("moved to the start of a shorter file", RETRY_LIMIT.to_string(), 3),
        ("indented differently", LIMITS.replace("  ", "\t\t").replace('\n', "\r\n"), 6),
    ] {
        assert_eq!(repo.edit(&text).stale_concepts, 0, "{what}: {}", repo.concept().stale_reason);
        assert_eq!(repo.concept().line, line, "{what}");
    }
}

#[test]
fn a_note_whose_symbol_or_file_is_gone_is_counted_apart() {
    let mut repo = Repo::new();
    repo.save(json!({})).unwrap();
    for text in [LIMITS.replace(RETRY_LIMIT, ""), LIMITS.replace("retryLimit", "maxRetries")] {
        let report = repo.edit(&text);
        assert_eq!((report.stale_concepts, report.stale_changed, report.stale_gone), (1, 0, 1));
        assert!(repo.concept().stale_reason.contains("is gone"));
    }
    fs::remove_file(repo.project.root.join("src/limits.ts")).unwrap();
    assert_eq!(repo.apply().stale_gone, 1);
    assert!(repo.concept().stale_reason.contains("does not exist"));
}

#[test]
fn a_line_outside_of_any_symbol_is_followed_by_its_text() {
    let mut repo = Repo::new();
    repo.save(json!({ "line": 2 })).unwrap();
    assert_eq!(repo.edit(&format!("// new\n{}", LIMITS.replace("return 60;", "return 3;"))).stale_concepts, 0);
    assert_eq!(repo.concept().line, 3);
    assert_eq!(repo.edit(&LIMITS.replace("WINDOW = 60", "WINDOW = 5")).stale_changed, 1);
}

#[test]
fn overloads_and_python_indentation_are_told_apart() {
    let mut repo = Repo::new();
    let overloads = "class A {\n  int f(int x) {\n    return x;\n  }\n  int f(String s) {\n    return 2;\n  }\n}\n";
    let python = "def f(x):\n    if x:\n        a()\n        b()\n";
    repo.project.write("A.java", overloads);
    repo.project.write("f.py", python);
    repo.save(json!({ "name": "Overload", "source_file": "A.java", "line": 6 })).unwrap();
    repo.save(json!({ "name": "Python", "source_file": "f.py", "line": 4 })).unwrap();

    // The second `f` has the line in its id, and moves
    repo.project.write("A.java", overloads.replace("return x;", "x++;\n    return x;"));
    repo.project.write("f.py", format!("import os\n\n{python}"));
    let report = repo.apply();
    assert_eq!(report.stale_concepts, 0, "{}", repo.yaml());

    repo.project.write("A.java", overloads.replace("return 2;", "return 3;"));
    repo.project.write("f.py", python.replace("        b()", "    b()"));
    assert_eq!(repo.apply().stale_changed, 2, "{}", repo.yaml());
}

#[test]
fn only_commits_of_the_repository_count_as_verified() {
    let mut repo = Repo::new();
    for commit in ["deadbeef", "NO_GIT", "main", ""] {
        let error = repo.save(json!({ "verified_commit": commit })).unwrap_err();
        assert!(error.contains("verified_commit"), "{commit}: {error}");
    }
    let short = repo.head[..7].to_string();
    repo.save(json!({ "verified_commit": short })).unwrap();
    // A blob is not a commit
    let blob = repo.project.git(&["rev-parse", "HEAD:src/limits.ts"]);
    repo.save(json!({ "verified_commit": blob })).unwrap_err();

    fs::remove_dir_all(repo.project.root.join(".git")).unwrap();
    let head = repo.head.clone();
    repo.save(json!({ "verified_commit": head })).unwrap_err();
    repo.save(json!({ "verified_commit": "NO_GIT" })).unwrap();
}

#[test]
fn notes_from_older_versions_get_their_baseline_when_applied() {
    let mut repo = Repo::new();
    let old = "version: 1\nconcepts:\n- id: concept::retry-limit\n  kind: concept\n  name: Retry limit\n  summary: Retries stop at 60.\n  \
               rationale: The gateway bans above it.\n  source_file: src/limits.ts\n  line: 6\n  verified_commit: abc1234\n  author: agent\n  \
               approved: true\n  stale: false\n  stale_reason: ''\n  updated_at: 1\nlinks: []\n";
    repo.project.write(".cartographer/knowledge.yaml", old);
    assert_eq!(repo.apply().stale_concepts, 0);
    let concept = repo.concept();
    assert!(concept.approved && concept.anchor.is_some());
    assert_eq!(concept.reason.why, "The gateway bans above it.");
    let yaml = repo.yaml();
    assert!(yaml.contains("  why: The gateway") && !yaml.contains("rationale"), "{yaml}");
    // Nothing is written again without a change
    repo.apply();
    assert_eq!(repo.yaml(), yaml);

    assert_eq!(repo.edit(&LIMITS.replace("return 60;", "return 3;")).stale_changed, 1);
}

#[test]
fn saving_a_note_again_confirms_it_for_the_current_code() {
    let mut repo = Repo::new();
    repo.save(json!({})).unwrap();
    review_knowledge_item(&repo.project.root, &mut repo.store, "concept", "concept::retry-limit", "approve").unwrap();
    let edited = LIMITS.replace("return 60;", "return 3;");
    assert_eq!(repo.edit(&edited).stale_concepts, 1);

    let saved = repo.save(json!({})).unwrap();
    assert_eq!((&saved["stale"], &saved["approved"]), (&json!(false), &json!(true)));
    assert_eq!(repo.apply().stale_concepts, 0);
    assert_eq!(repo.edit(LIMITS).stale_changed, 1);

    // A human approved other words
    let reworded = repo.save(json!({ "summary": "Retries never stop." })).unwrap();
    assert_eq!(reworded["approved"], false);
}

#[test]
fn context_pack_says_whether_a_note_is_stale_and_approved() {
    let mut repo = Repo::new();
    repo.save(json!({})).unwrap();
    let link = repo.link_to_retry_limit(json!({ "line": 2 }));
    let note = repo.packed_note();
    assert_eq!((&note["stale"], &note["approved"]), (&json!(false), &json!(false)));
    assert_eq!(note.get("stale_reason"), None);

    for (kind, id) in [("concept", "concept::retry-limit"), ("link", link["id"].as_str().unwrap())] {
        assert_eq!(repo.packed_note()["approved"], false, "both the concept and its link need approval");
        review_knowledge_item(&repo.project.root, &mut repo.store, kind, id, "approve").unwrap();
    }
    assert_eq!(repo.packed_note()["approved"], true);

    // Only the concept is stale: its link is anchored to another line
    repo.edit(&LIMITS.replace("return 60;", "return 3;"));
    let note = repo.packed_note();
    assert_eq!(note["stale"], true);
    assert!(note["stale_reason"].as_str().unwrap().contains("changed"), "{note}");
    assert!(note["summary"].as_str().unwrap().contains("[STALE: do not rely on this]"), "{note}");
    // The mark also shows where a tool gives the concept itself
    let pack = context_pack(&repo.store, "concept::retry-limit", ContextIntent::Edit, 4000).unwrap();
    assert!(pack.target.summary.contains("[STALE"), "{}", pack.target.summary);
}

#[test]
fn a_concept_shows_up_where_its_code_is_without_a_link() {
    let mut repo = Repo::new();
    repo.save(json!({ "why": "The gateway bans above it." })).unwrap();
    let note = repo.packed_note();
    assert_eq!((&note["name"], &note["why"]), (&json!("Retry limit"), &json!("The gateway bans above it.")));
    assert_eq!((&note["stale"], &note["approved"]), (&json!(false), &json!(false)));
    let target = repo.store.locate("retryLimit", None, 1).unwrap()[0].node.id.clone();
    assert_eq!(knowledge_for_node(&repo.project.root, &target).unwrap().concepts.len(), 1);

    repo.edit(&LIMITS.replace("return 60;", "return 3;"));
    assert_eq!(repo.packed_note()["stale"], true);
    // A note is not something that breaks when the code changes
    let impact = repo.call("impact_analysis", json!({ "targets": ["retryLimit"] })).unwrap();
    assert!(impact.get("affected_symbols").and_then(Value::as_array).is_none_or(|s| s.is_empty()), "{impact}");

    review_knowledge_item(&repo.project.root, &mut repo.store, "concept", "concept::retry-limit", "dismiss").unwrap();
    assert_eq!(repo.packed_note(), Value::Null);
}

#[test]
fn reasons_reach_the_agent_field_by_field() {
    let mut repo = Repo::new();
    let reason = json!({
        "why": "The gateway bans clients above 60 per minute.",
        "rejected": "Exponential backoff alone: it still passed 60.",
        "if_broken": "All checkouts fail for an hour.",
        "source": "ENG-142"
    });
    repo.save(reason.clone()).unwrap();
    // `rationale` is still understood
    let link = repo.link_to_retry_limit(json!({ "rationale": "This is where it stops." }));
    assert_eq!(link["why"], "This is where it stops.");

    let stored = serde_json::to_value(repo.concept()).unwrap();
    let note = repo.packed_note();
    for (field, text) in reason.as_object().unwrap() {
        assert_eq!(&stored[field], text);
        assert!(note[field].as_str().unwrap().starts_with(text.as_str().unwrap()), "{field}: {note}");
    }
    assert!(note["why"].as_str().unwrap().ends_with("; This is where it stops."), "{note}");
}

#[test]
fn the_explorer_gets_the_reason_under_both_of_its_names() {
    let mut repo = Repo::new();
    repo.save(json!({ "why": "The gateway bans above it." })).unwrap();
    repo.link_to_retry_limit(json!({}));
    let server = serve(&mut repo.project);
    let get = |path: &str| get(&server, path).json();
    for knowledge in [get("/api/knowledge"), get("/api/ego?id=concept::retry-limit")["agent_knowledge"].clone()] {
        let concept = &knowledge["concepts"][0];
        assert_eq!((&concept["why"], &concept["rationale"]), (&json!("The gateway bans above it."), &concept["why"]));
        assert_eq!(knowledge["links"][0]["rationale"], "");
    }
    server.shutdown();
}

#[test]
fn similar_concept_names_do_not_overwrite_each_other() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.ts", "export function a() {}\n");
    let mut store = fresh_index(dir.path());
    let mut save = |name: &str, summary: &str| {
        upsert_agent_concept(dir.path(), &mut store, concept(name, summary, "a.ts")).unwrap().id
    };
    let names = [
        "C", "C++", "C#", "🚀 launch", "🔥 launch", "Order: create", "Order create", "🔥", "Rate Limit", "rate-limit",
    ];
    let ids: BTreeSet<String> = names.iter().map(|n| save(n, "first")).collect();
    assert_eq!(ids.len(), names.len(), "{ids:?}");
    assert_eq!(save("C++", "second"), save("C++", "third"));
    assert_eq!(save("C", "x"), "concept::c");
    assert_eq!(load_knowledge_manifest(dir.path()).unwrap().concepts.len(), names.len());

    // An id from an older version stays
    let path = dir.path().join(".cartographer/knowledge.yaml");
    let old = fs::read_to_string(&path).unwrap().replace(&save("Order: create", "x"), "concept::old-id");
    fs::write(&path, old).unwrap();
    assert_eq!(save("Order: create", "y"), "concept::old-id");
}

#[test]
fn concepts_in_any_script_have_their_own_ids() {
    let project = Project::new(&[("pay.ts", "export function pay() {}\n")]);
    let mut store = fresh_index(&project.root);
    let ids: BTreeSet<String> = ["決済冪等性", "在庫引き当て", "🚀", "🔒"]
        .map(|name| upsert_agent_concept(&project.root, &mut store, concept(name, "Text", "pay.ts")).unwrap().id)
        .into();
    assert_eq!((ids.len(), names(&store, NodeKind::Concept).len()), (4, 4), "{ids:?}");
}

#[test]
fn an_anchor_that_is_not_in_the_project_is_refused() {
    let mut repo = Repo::new();
    for anchor in [json!({ "source_file": "../escape.ts", "line": 1 }), json!({ "line": 999 })] {
        repo.save(anchor.clone()).expect_err(&anchor.to_string());
    }
}

/// The link has its own anchor, so it can be stale while the concept is not
#[test]
fn a_linked_concept_reaches_the_code_and_is_reviewed_by_people() {
    let mut repo = Repo::new();
    repo.project.write("src/notes.ts", "// line 1\nexport const MAX_RETRIES = 3;\n");
    assert_eq!(repo.save(json!({ "why": "The gateway bans above it." })).unwrap()["id"], "concept::retry-limit");
    assert!(repo.project.root.join(".cartographer/knowledge.yaml").is_file());
    let link = repo.link_to_retry_limit(json!({ "kind": "RATIONALE_FOR", "source_file": "src/notes.ts", "line": 2 }));

    let target = repo.project.id_of("retryLimit");
    let provenance = |repo: &Repo| -> Vec<Provenance> {
        let incoming = repo.store.neighbors_in(&target).unwrap().into_iter();
        incoming.filter(|e| e.src_id == "concept::retry-limit").map(|e| e.provenance).collect()
    };
    assert!(provenance(&repo).contains(&Provenance::AgentInferred));
    let pack = context_pack(&repo.store, "retryLimit", ContextIntent::Edit, 2000).unwrap();
    assert!(pack.agent_knowledge.iter().any(|k| k.symbol.node_id == "concept::retry-limit" && k.provenance == "AGENT_INFERRED"));

    fs::remove_file(repo.project.root.join("src/notes.ts")).unwrap();
    let report = repo.apply();
    assert_eq!((report.stale_concepts, report.stale_links), (0, 1));
    let stale = &load_knowledge_manifest(&repo.project.root).unwrap().links[0];
    assert!(stale.stale && !stale.stale_reason.is_empty());

    let mut review = |kind: &str, id: &str, action: &str| review_knowledge_item(&repo.project.root, &mut repo.store, kind, id, action).unwrap();
    assert_eq!(review("link", link["id"].as_str().unwrap(), "approve").approved_items, 1);
    assert!(provenance(&repo).contains(&Provenance::HumanAnnotated));
    let mut review = |kind: &str, id: &str, action: &str| review_knowledge_item(&repo.project.root, &mut repo.store, kind, id, action).unwrap();
    let dismissed = review("concept", "concept::retry-limit", "dismiss");
    assert_eq!((dismissed.concepts_total, dismissed.links_total), (0, 0));
    assert!(repo.store.get_node("concept::retry-limit").unwrap().is_none());
}

//! What ships besides the binary: the plugins of the harnesses, and the UI inside the binary.

use crate::server::{get, serve};
use crate::support::*;
use cartographer_cli::embedded_ui::{has_embedded_ui, EMBEDDED_UI_ASSETS};
use cartographer_cli::http::ServerHandle;
use cartographer_cli::server::{spawn_ephemeral_server, ServerConfig};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn json_file(rel: &str) -> Value {
    serde_json::from_str(&fs::read_to_string(workspace_root().join(rel)).unwrap()).unwrap()
}

fn files_below(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    entries.flat_map(|path| if path.is_dir() { files_below(&path) } else { vec![path] }).collect()
}

/// A test with the folder of its build inside checks that folder, not its own, after `target` was copied
#[test]
fn no_test_has_the_folder_of_its_build_inside() {
    let crates = workspace_root().join("crates");
    let mut tests = files_below(&crates);
    tests.retain(|path| path.extension().is_some_and(|end| end == "rs") && path.iter().any(|part| part == "tests"));
    let using = |variable: &str| -> Vec<&Path> {
        let text = format!("env!(\"CARGO_{variable}");
        let users = tests.iter().filter(|path| fs::read_to_string(path).unwrap().contains(&text));
        users.map(|path| path.strip_prefix(&crates).unwrap()).collect()
    };
    assert!(using("MANIFEST_DIR").is_empty(), "{:?}", using("MANIFEST_DIR"));
    // Only `program`, for an older cargo
    assert_eq!(using("BIN_EXE"), [Path::new("cartographer-cli/tests/verify/support.rs")]);
}

/// Antigravity rejects a manifest with any other key
#[test]
fn the_antigravity_manifest_has_only_known_keys() {
    let manifest = json_file("plugins/antigravity/plugin.json");
    let known = [
        "$schema", "name", "displayName", "version", "description", "author", "homepage", "repository", "license", "keywords", "logo",
        "suggestedPrompts", "disabled",
    ];
    for key in manifest.as_object().unwrap().keys() {
        assert!(known.contains(&key.as_str()), "{key}");
    }
    assert_eq!(manifest["name"], "the-cartographer");
    assert!(manifest["suggestedPrompts"].as_array().unwrap().len() <= 3);
    let logo = manifest["logo"].as_str().unwrap();
    assert!(workspace_root().join("plugins/antigravity").join(logo).is_file());
}

#[test]
fn every_harness_has_its_files() {
    let root = workspace_root();
    for file in [
        ".agents/plugins/marketplace.json",
        ".cursor-plugin/marketplace.json",
        "packages/npm-cli/package.json",
        "plugins/antigravity/README.md",
        "plugins/antigravity/mcp_config.json",
        "plugins/antigravity/rules/AGENTS.md",
        "plugins/codex/.codex-plugin/plugin.json",
        "plugins/codex/.mcp.json",
        "plugins/cursor/.cursor-plugin/plugin.json",
        "plugins/cursor/README.md",
        "plugins/cursor/mcp.json",
        "plugins/cursor/rules/cartographer.mdc",
        "plugins/deepseek-harness/mcp-http.json",
        "plugins/deepseek-harness/mcp-stdio.json",
        "plugins/deepseek-harness/rules/AGENTS.md",
        "plugins/generic-oss/AGENTS.md",
        "plugins/opencode/opencode.snippet.jsonc",
        "server.json",
    ] {
        assert!(root.join(file).is_file(), "{file}");
    }
    for skill in ["cartographer-orient", "cartographer-safe-edit", "cartographer-product"] {
        for folder in ["", "plugins/antigravity", "plugins/cursor", "plugins/deepseek-harness"] {
            assert!(root.join(folder).join("skills").join(skill).join("SKILL.md").is_file(), "{folder} {skill}");
        }
    }
}

#[test]
fn marketplace_plugins_are_self_contained_pinned_and_free_of_hooks() {
    let root = workspace_root();
    let version = env!("CARGO_PKG_VERSION");
    let marketplace = json_file(".claude-plugin/marketplace.json");
    assert_eq!((&marketplace["owner"]["name"], &marketplace["plugins"][0]["source"]), (&json!("y-wenbin"), &json!("./plugins/claude")));
    let manifest = json_file("plugins/claude/.claude-plugin/plugin.json");
    assert_eq!((&manifest["name"], &manifest["version"]), (&json!("the-cartographer"), &json!(version)));

    // Nothing else of the repository ships with the plugin of Claude Code
    let bundle = root.join("plugins/claude");
    let files = files_below(&bundle);
    let size: u64 = files.iter().map(|f| f.metadata().unwrap().len()).sum();
    assert!(size < 1_000_000, "{size} bytes");
    let names: BTreeSet<String> = files.iter().map(|f| f.strip_prefix(&bundle).unwrap().to_string_lossy().replace('\\', "/")).collect();
    let expected = [
        ".claude-plugin/icon.png",
        ".claude-plugin/plugin.json",
        ".mcp.json",
        "LICENSE-APACHE",
        "LICENSE-MIT",
        "README.md",
        "skills/cartographer-orient/SKILL.md",
        "skills/cartographer-product/SKILL.md",
        "skills/cartographer-safe-edit/SKILL.md",
    ];
    assert_eq!(names, set(&expected));

    let pinned = format!("@y-wenbin/the-cartographer@{version}");
    for config in ["plugins/antigravity/mcp_config.json", "plugins/claude/.mcp.json", "plugins/codex/.mcp.json", "plugins/cursor/mcp.json"] {
        let server_key = if config == "plugins/antigravity/mcp_config.json" { "carto" } else { "the-cartographer" };
        let server = &json_file(config)["mcpServers"][server_key];
        assert_eq!((&server["command"], &server["args"]), (&json!("npx"), &json!(["-y", pinned, "mcp"])), "{config}");
    }
    for hooks in ["hooks", "plugins/antigravity/hooks.json", "plugins/claude/hooks"] {
        assert!(!root.join(hooks).exists(), "{hooks} would run a command at every session start");
    }
}

// ---- The UI

/// The page, the worker for layouts and a missing asset
fn check_ui(server: &ServerHandle, assets: &[String]) {
    let page = get(server, "/");
    let is_current = page.status == 200 && page.text.contains("The Cartographer Explorer");
    assert!(is_current, "the built UI is missing or old: run `npm run build` in packages/explorer-ui, then test again");

    let worker = assets.iter().find(|path| path.starts_with("assets/elk-worker") && path.ends_with(".js")).unwrap();
    let worker = get(server, &format!("/{worker}"));
    assert_eq!(worker.status, 200);
    // A classic worker only starts with this type
    assert_eq!(worker.header("Content-Type"), Some("application/javascript; charset=utf-8"));
    assert_eq!(worker.header("Cache-Control"), Some("public, max-age=31536000, immutable"));
    assert_eq!(get(server, "/assets/does-not-exist.js").status, 404, "an asset never falls back to the page");
}

fn is_entry_chunk(path: &str) -> bool {
    path.starts_with("assets/index-") && path.ends_with(".js")
}

#[test]
fn the_binary_serves_the_ui_inside_it() {
    assert!(has_embedded_ui());
    let (_, entry) = EMBEDDED_UI_ASSETS.iter().find(|(path, _)| is_entry_chunk(path)).unwrap();
    assert!(entry.len() < 500_000, "the layouts belong in their worker");

    let mut project = Project::new(&[("src/main.rs", "fn boot() -> i32 { 1 }\n")]);
    let server = serve(&mut project);
    let assets: Vec<String> = EMBEDDED_UI_ASSETS.iter().map(|(path, _)| path.to_string()).collect();
    check_ui(&server, &assets);
    let repos = get(&server, "/api/repos");
    assert_eq!((repos.status, repos.json()["active_repo_id"].as_str().unwrap().len()), (200, 16));
    server.shutdown();
}

#[test]
fn a_folder_with_a_built_ui_is_served_instead() {
    let dist = workspace_root().join("packages/explorer-ui/dist");
    let assets: Vec<String> = files_below(&dist).iter().map(|f| f.strip_prefix(&dist).unwrap().to_string_lossy().replace('\\', "/")).collect();
    let entry = assets.iter().find(|path| is_entry_chunk(path)).unwrap();
    assert!(dist.join(entry).metadata().unwrap().len() < 500_000);

    let project = Project::new(&[("a.py", "def run():\n    pass\n")]);
    let server = spawn_ephemeral_server(ServerConfig {
        repo_root: project.root.clone(),
        db_path: project.root.join(".cartographer/graph.db"),
        ui_dist_dir: Some(dist),
        watch_interval_ms: 60_000,
    })
    .unwrap();
    check_ui(&server, &assets);
    server.shutdown();
}

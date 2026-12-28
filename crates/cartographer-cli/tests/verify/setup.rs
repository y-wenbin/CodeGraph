//! `the-cartographer setup` adds itself to the settings of every harness, and leaves the rest of them alone.

use crate::support::*;
use cartographer_cli::harness_config::LaunchCommand;
use cartographer_cli::setup::{detect_installed_harnesses, run_doctor, run_setup, HarnessTarget, InstallScope};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use tempfile::tempdir;

fn json_file(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn every_harness_is_configured_once_and_keeps_its_other_servers() {
    let dir = tempdir().unwrap();
    let (home, repo) = (dir.path().join("home"), dir.path().join("my_project"));
    write(&repo, ".mcp.json", r#"{"mcpServers":{"existing":{"command":"foo","args":[]}}}"#);
    write(&home, ".codex/config.toml", "[mcp_servers.other]\ncommand = \"uvx\"\nargs = [\"other\"]\n");
    write(&repo, "opencode.json", r#"{"mcp":{"servers":{"existing":{"type":"local","command":["bar"]}}}}"#);

    use HarnessTarget::*;
    use InstallScope::{Global, Project};
    for _ in 0..2 {
        for (harness, scope) in [
            (ClaudeCode, Project),
            (ClaudeCode, Global),
            (Antigravity, Global),
            (Codex, Global),
            (OpenCode, Project),
            (Cursor, Project),
            (VsCode, Global),
            (DeepSeekHarness, Project),
            (GenericMcp, Project),
            (ShellAgent, Project),
        ] {
            run_setup(harness, scope, &repo, Some(&home), "the-cartographer", false).unwrap();
        }
    }

    let claude = json_file(&repo.join(".mcp.json"));
    assert!(claude["mcpServers"]["existing"].is_object());
    assert_eq!(claude["mcpServers"]["the-cartographer"]["command"], "the-cartographer");
    assert_eq!(json_file(&home.join(".claude.json"))["mcpServers"]["the-cartographer"]["command"], "the-cartographer");

    let codex = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(codex.contains("[mcp_servers.other]"));
    assert_eq!(codex.matches("[mcp_servers.the-cartographer]").count(), 1);

    let opencode = json_file(&repo.join("opencode.json"));
    assert!(opencode["mcp"]["servers"]["existing"].is_object());
    assert_eq!(opencode["mcp"]["servers"]["the-cartographer"]["type"], "local");
    assert_eq!(json_file(&home.join(".copilot/mcp-config.json"))["mcpServers"]["the-cartographer"]["type"], "stdio");
    assert_eq!(fs::read_to_string(repo.join("AGENTS.md")).unwrap().matches("<!-- cartographer:start -->").count(), 1);

    let antigravity = home.join(".gemini/config/plugins/the-cartographer");
    for file in ["plugin.json", "mcp_config.json", "rules/AGENTS.md", "assets/logo.svg"] {
        assert!(antigravity.join(file).is_file(), "{file}");
    }
    for file in [
        ".claude/skills/cartographer-orient/SKILL.md",
        ".cursor/mcp.json",
        ".cursor/rules/cartographer.mdc",
        ".cursor/skills/cartographer-orient/SKILL.md",
        ".deepseek/mcp.json",
        ".deepseek/rules/AGENTS.md",
        ".deepseek/skills/cartographer-orient/SKILL.md",
    ] {
        assert!(repo.join(file).is_file(), "{file}");
    }
    assert!(home.join(".copilot/skills/cartographer-orient/SKILL.md").is_file());
    // Files that these harnesses do not read, or that belong to the user
    for file in [".claude/mcp.json", ".gemini/config/config.json"] {
        assert!(!home.join(file).exists(), "{file}");
    }

    let doctor = run_doctor(&repo, Some(&home), &dir.path().join("device")).unwrap();
    assert_eq!(doctor.status, "ok");
    assert!(doctor.sqlite_wal_fts5_ok && doctor.embedded_ui_available);
}

#[test]
fn settings_with_comments_are_left_alone_and_the_rest_is_configured() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    let mine = "{\n  // work\n  \"mcpServers\": {\"github\": {\"command\": \"gh\"}}\n}\n";
    write(&home, ".cursor/mcp.json", mine);
    fs::create_dir_all(home.join(".codex")).unwrap();

    let report = run_setup(HarnessTarget::Auto, InstallScope::Global, dir.path(), Some(&home), "the-cartographer", false).unwrap();
    assert_eq!(fs::read_to_string(home.join(".cursor/mcp.json")).unwrap(), mine);
    let unfinished = report.unfinished();
    assert_eq!(unfinished.len(), 1);
    assert!(unfinished[0].note.contains(r#""mcpServers""#), "the note says what to paste");
    assert!(home.join(".codex/config.toml").is_file());
}

#[test]
fn a_harness_is_detected_by_its_folder_in_the_project() {
    let dir = tempdir().unwrap();
    let (home, repo) = (dir.path().join("home"), dir.path().join("repo"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(repo.join(".vscode")).unwrap();
    assert!(detect_installed_harnesses(&home, &repo).contains(&HarnessTarget::VsCode));
}

#[cfg(unix)]
#[test]
fn an_odd_path_is_quoted_for_the_shell() {
    let command = LaunchCommand::from("/Users/Jane Doe/My $Tools/the-cartographer");
    assert_eq!(command.shell_line(), "'/Users/Jane Doe/My $Tools/the-cartographer'");
}

#[test]
fn global_setup_ignores_the_editor_settings_of_a_repo() {
    let dir = tempdir().unwrap();
    let (home, repo) = (dir.path().join("home"), dir.path().join("repo"));
    fs::create_dir_all(home.join(".cursor")).unwrap();
    fs::create_dir_all(repo.join(".vscode")).unwrap();
    let configured = |scope| -> BTreeSet<String> {
        let report = run_setup(HarnessTarget::Auto, scope, &repo, Some(&home), "the-cartographer", true).unwrap();
        report.actions.into_iter().map(|a| a.harness).collect()
    };
    assert_eq!(configured(InstallScope::Global), ["cursor".to_string()].into());
    fs::remove_dir(home.join(".cursor")).unwrap();
    run_setup(HarnessTarget::Auto, InstallScope::Global, &repo, Some(&home), "the-cartographer", false).unwrap();
    assert!(!repo.join(".cartographer").exists(), "a global setup makes no folder a project");
    assert!(configured(InstallScope::Project).contains("vscode"));
}

#[test]
fn setup_replaces_what_it_wrote_under_the_old_name() {
    use HarnessTarget::*;
    let dir = tempdir().unwrap();
    let (home, repo) = (dir.path().join("home"), dir.path().join("repo"));
    let plugin = ".gemini/config/plugins/codegraph";
    let skill = "skills/codegraph-orient/SKILL.md";
    // With what the user added since
    write(&home, ".claude.json", r#"{"mcpServers":{"a":{},"codegraph":{"command":"npx","args":["-y","@y-wenbin/codegraph@latest","mcp"],"env":{"A":"1"}},"b":{}}}"#);
    write(&home, ".cursor/mcp.json", r#"{"mcpServers":{"codegraph":{"command":"/opt/old/codegraph","args":["mcp"]},"the-cartographer":{"command":"x"}}}"#);
    write(&home, ".config/opencode/opencode.json", r#"{"mcp":{"servers":{"codegraph":{"type":"local","command":["cmd","/c","C:\\bin\\codegraph.exe","mcp"]}}}}"#);
    write(&home, ".codex/config.toml", "[mcp_servers.codegraph]\ncommand = \"codegraph\"\nargs = [\n  \"mcp\",\n]\nenabled = false\n\n[mcp_servers.codegraph.env]\nA = \"1\"\n\n[mcp_servers.b]\n");
    write(&home, &format!("{plugin}/mcp_config.json"), r#"{"mcpServers":{"codegraph":{"command":"codegraph","args":["mcp"]}}}"#);
    for file in [&format!("{plugin}/plugin.json"), &format!("{plugin}/hooks.json"), &format!("{plugin}/{skill}"), ".cursor/rules/codegraph.mdc"] {
        write(&home, file, "");
    }
    write(&home, &format!(".claude/{skill}"), "");
    write(&home, ".claude/skills/codegraph-orient/mine.md", "");
    write(&home, ".claude/skills/codegraph-product/SKILL.md", "");
    write(&repo, "AGENTS.md", "Mine\n\n<!-- codegraph:start -->\nold\n<!-- codegraph:end -->\nAlso mine\n");

    let set_up = |harness, dry_run| run_setup(harness, InstallScope::Global, &repo, Some(&home), "the-cartographer", dry_run).unwrap();
    let harnesses = [ClaudeCode, Cursor, OpenCode, Codex, Antigravity, ShellAgent];
    assert!(harnesses.iter().any(|h| set_up(*h, true).actions.iter().any(|a| a.action == "would_remove_old_file")));
    assert!(home.join(".cursor/rules/codegraph.mdc").is_file(), "a dry run removes nothing");
    for _ in 0..2 {
        for harness in harnesses {
            let report = set_up(harness, false);
            assert!(report.actions.iter().all(|a| a.action != "left_unrecognized_server"), "{report:?}");
        }
    }

    let claude = fs::read_to_string(home.join(".claude.json")).unwrap();
    assert!(!claude.contains("codegraph"), "{claude}");
    let servers = &json_file(&home.join(".claude.json"))["mcpServers"];
    assert_eq!(servers["the-cartographer"], json!({ "command": "the-cartographer", "args": ["mcp"], "env": { "A": "1" } }));
    let place = |name: &str| claude.find(&format!("\"{name}\":")).unwrap();
    assert!(place("a") < place("the-cartographer") && place("the-cartographer") < place("b"), "{claude}");
    let ours = json!({ "the-cartographer": { "command": "the-cartographer", "args": ["mcp"] } });
    assert_eq!(json_file(&home.join(".cursor/mcp.json"))["mcpServers"], ours);
    let opencode = json_file(&home.join(".config/opencode/opencode.json"));
    assert_eq!(opencode["mcp"]["servers"], json!({ "the-cartographer": { "type": "local", "command": ["the-cartographer", "mcp"], "disabled": false } }));
    let codex = "[mcp_servers.the-cartographer]\ncommand = \"the-cartographer\"\nargs = [\"mcp\"]\nenabled = false\n\n[mcp_servers.the-cartographer.env]\nA = \"1\"\n\n[mcp_servers.b]\n";
    assert_eq!(fs::read_to_string(home.join(".codex/config.toml")).unwrap(), codex);

    for gone in [plugin, ".cursor/rules/codegraph.mdc", ".claude/skills/codegraph-product", ".claude/skills/codegraph-orient/SKILL.md"] {
        assert!(!home.join(gone).exists(), "{gone}");
    }
    assert!(home.join(".claude/skills/codegraph-orient/mine.md").is_file(), "a file of the user stays");
    let rules = fs::read_to_string(repo.join("AGENTS.md")).unwrap();
    assert!(rules.starts_with("Mine\n\n<!-- cartographer:start -->\n") && rules.ends_with("<!-- cartographer:end -->\nAlso mine\n"));
    assert!(!rules.contains("codegraph:"));
}

/// Setup has always replaced its files on every run, so changes to them never lasted. Other files are left alone.
#[test]
fn only_the_files_of_setup_are_replaced_and_changed_ones_too() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let ours = [
        ".cursor/skills/codegraph-orient/SKILL.md",
        ".cursor/rules/codegraph.mdc",
        ".cursor/skills/cartographer-orient/SKILL.md",
        ".cursor/rules/cartographer.mdc",
    ];
    let theirs = [
        ".cursor/skills/codegraph-orient/notes.md",
        ".cursor/skills/codegraph-mine/SKILL.md",
        ".cursor/rules/codegraph-mine.mdc",
        ".claude/skills/codegraph-orient/SKILL.md",
    ];
    for file in ours.iter().chain(&theirs) {
        write(home, file, "changed by a person");
    }
    let report = run_setup(HarnessTarget::Cursor, InstallScope::Global, home, Some(home), "the-cartographer", false).unwrap();
    let removed: Vec<_> = report.actions.iter().filter(|a| a.action == "removed_old_file").map(|a| Path::new(&a.path)).collect();
    assert_eq!(removed, [home.join(ours[1]), home.join(ours[0])]);
    assert!(removed.iter().all(|path| !path.exists()));
    for file in &ours[2..] {
        assert_ne!(fs::read_to_string(home.join(file)).unwrap(), "changed by a person", "{file}");
    }
    for file in theirs {
        assert_eq!(fs::read_to_string(home.join(file)).unwrap(), "changed by a person", "{file}");
    }
}

#[test]
fn a_server_that_setup_did_not_write_keeps_the_old_name() {
    use HarnessTarget::*;
    let dir = tempdir().unwrap();
    let home = dir.path();
    let json = |entry: &str| format!(r#"{{"mcpServers":{{"codegraph":{entry}}}}}"#);
    let toml = "[mcp_servers.codegraph]\ncommand = \"uvx\"\nargs = [\"codegraph\"]\n";
    let plugin = ".gemini/config/plugins/codegraph/mcp_config.json";
    write(home, ".claude.json", json(r#"{"command":"npx","args":["-y","@other/codegraph","mcp"]}"#));
    write(home, ".cursor/mcp.json", json(r#"{"url":"http://localhost:9000"}"#));
    write(home, ".copilot/mcp-config.json", json(r#"{"command":"codegraph","args":["serve"]}"#));
    write(home, ".codex/config.toml", toml);
    write(home, plugin, json(r#"{"command":"their-graph"}"#));

    for (harness, file, kept) in [
        (ClaudeCode, ".claude.json", "@other/codegraph"),
        (Cursor, ".cursor/mcp.json", "http://localhost:9000"),
        (VsCode, ".copilot/mcp-config.json", "serve"),
        (Codex, ".codex/config.toml", toml),
        (Antigravity, plugin, "their-graph"),
    ] {
        let report = run_setup(harness, InstallScope::Global, home, Some(home), "the-cartographer", false).unwrap();
        let left: Vec<_> = report.actions.iter().filter(|a| a.action == "left_unrecognized_server").collect();
        assert_eq!(left.len(), 1, "{report:?}");
        assert!(left[0].note.contains("setup did not write it"), "{left:?}");
        assert!(report.unfinished().is_empty(), "it is not a failure");
        let text = fs::read_to_string(home.join(file)).unwrap();
        assert!(text.contains("codegraph") && text.contains(kept), "{text}");
        assert!(harness == Antigravity || text.contains("the-cartographer"), "{text}");
    }
}

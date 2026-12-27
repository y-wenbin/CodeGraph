use crate::embedded_ui::has_embedded_ui;
use crate::harness_config::{merge_codex_toml, merge_json, LaunchCommand, Merged};
use crate::workspace::{list_registered_repos, user_home_dir};
use anyhow::{anyhow, Result};
use codegraph_store::GraphStore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::Path;
use std::process::Command;

const SKILL_ORIENT: &str = include_str!("../../../skills/codegraph-orient/SKILL.md");
const SKILL_SAFE_EDIT: &str = include_str!("../../../skills/codegraph-safe-edit/SKILL.md");
const SKILL_PRODUCT: &str = include_str!("../../../skills/codegraph-product/SKILL.md");
const RULES_AGENTS: &str = include_str!("../../../rules/codegraph-agent-rules.md");
const CURSOR_RULE_MDC: &str = include_str!("../../../plugins/cursor/rules/codegraph.mdc");
const LOGO_SVG: &str = include_str!("../../../plugins/antigravity/assets/logo.svg");
const ANTIGRAVITY_PLUGIN_JSON: &str =
    include_str!("../../../plugins/antigravity/plugin.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HarnessTarget {
    Auto,
    ClaudeCode,
    Antigravity,
    Codex,
    OpenCode,
    Cursor,
    VsCode,
    DeepSeekHarness,
    GenericMcp,
    ShellAgent,
}

impl HarnessTarget {
    pub fn parse(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "claude" | "claude-code" | "claudecode" => Ok(Self::ClaudeCode),
            "antigravity" | "agy" | "google-antigravity" => Ok(Self::Antigravity),
            "codex" | "openai-codex" => Ok(Self::Codex),
            "opencode" | "open-code" => Ok(Self::OpenCode),
            "cursor" => Ok(Self::Cursor),
            "vscode" | "vs-code" | "copilot" | "github-copilot" => Ok(Self::VsCode),
            "deepseek" | "deepseek-harness" => Ok(Self::DeepSeekHarness),
            "generic" | "generic-mcp" | "mcp" => Ok(Self::GenericMcp),
            "shell" | "shell-agent" | "oss" => Ok(Self::ShellAgent),
            other => Err(anyhow!(
                "unknown harness `{other}` (expected: auto, claude-code, antigravity, codex, opencode, cursor, vscode, deepseek-harness, generic-mcp, shell-agent)"
            )),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ClaudeCode => "claude-code",
            Self::Antigravity => "antigravity",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::Cursor => "cursor",
            Self::VsCode => "vscode",
            Self::DeepSeekHarness => "deepseek-harness",
            Self::GenericMcp => "generic-mcp",
            Self::ShellAgent => "shell-agent",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallScope {
    Global,
    Project,
}

impl InstallScope {
    pub fn parse(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "global" | "user" => Ok(Self::Global),
            "project" | "local" | "repo" => Ok(Self::Project),
            other => Err(anyhow!("unknown scope `{other}` (expected: global, project)")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupAction {
    pub harness: String,
    pub path: String,
    pub action: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupReport {
    pub scope: InstallScope,
    pub binary: String,
    pub dry_run: bool,
    pub actions: Vec<SetupAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub status: String,
    pub version: String,
    pub embedded_ui_available: bool,
    pub sqlite_wal_fts5_ok: bool,
    pub git_available: bool,
    pub detected_harnesses: Vec<String>,
    pub registered_repos_count: usize,
    pub codegraph_home: String,
}

const DETECTABLE: [HarnessTarget; 7] = [
    HarnessTarget::ClaudeCode,
    HarnessTarget::Antigravity,
    HarnessTarget::Codex,
    HarnessTarget::OpenCode,
    HarnessTarget::Cursor,
    HarnessTarget::VsCode,
    HarnessTarget::DeepSeekHarness,
];

/// Harnesses that this person uses, or that the project has settings for.
pub fn detect_installed_harnesses(home_dir: &Path, repo_root: &Path) -> Vec<HarnessTarget> {
    let found = DETECTABLE
        .into_iter()
        .filter(|h| is_used_on_device(*h, home_dir) || is_used_in_repo(*h, repo_root))
        .collect();
    or_generic(found)
}

fn or_generic(found: Vec<HarnessTarget>) -> Vec<HarnessTarget> {
    if found.is_empty() { vec![HarnessTarget::GenericMcp] } else { found }
}

fn is_used_on_device(harness: HarnessTarget, home: &Path) -> bool {
    let has = |folder: &str| home.join(folder).is_dir();
    match harness {
        HarnessTarget::ClaudeCode => has(".claude") || home.join(".claude.json").is_file(),
        HarnessTarget::Antigravity => has(".gemini/config"),
        HarnessTarget::Codex => has(".codex"),
        HarnessTarget::OpenCode => has(".config/opencode"),
        HarnessTarget::Cursor => has(".cursor"),
        HarnessTarget::VsCode => has(".vscode") || has(".copilot"),
        HarnessTarget::DeepSeekHarness => has(".deepseek"),
        _ => false,
    }
}

fn is_used_in_repo(harness: HarnessTarget, repo_root: &Path) -> bool {
    let has = |folder: &str| repo_root.join(folder).is_dir();
    match harness {
        HarnessTarget::ClaudeCode => has(".claude"),
        HarnessTarget::Antigravity => has_antigravity_files(repo_root),
        HarnessTarget::Codex => has(".codex"),
        HarnessTarget::OpenCode => has(".opencode"),
        HarnessTarget::Cursor => has(".cursor"),
        HarnessTarget::VsCode => has(".vscode"),
        HarnessTarget::DeepSeekHarness => has(".deepseek"),
        _ => false,
    }
}

/// `.agents/` is shared: Codex reads `.agents/skills` and `.agents/plugins/marketplace.json` from it.
fn has_antigravity_files(repo_root: &Path) -> bool {
    let agents = repo_root.join(".agents");
    let has_plugin_folder = fs::read_dir(agents.join("plugins"))
        .is_ok_and(|entries| entries.flatten().any(|e| e.path().is_dir()));
    has_plugin_folder || agents.join("rules").is_dir() || agents.join("mcp_config.json").is_file()
}

/// Installs/merges CodeGraph MCP configs, skills, and rules for one or all detected harnesses.
/// All operations are idempotent and preserve existing user configurations. A harness that cannot be
/// configured is reported and does not stop the others.
pub fn run_setup(
    target: HarnessTarget,
    scope: InstallScope,
    repo_root: &Path,
    home_override: Option<&Path>,
    launch: impl Into<LaunchCommand>,
    dry_run: bool,
) -> Result<SetupReport> {
    let launch = &launch.into();
    let home = home_override
        .map(Path::to_path_buf)
        .unwrap_or_else(user_home_dir);
    let targets = match (target, scope) {
        // Settings that a team committed don't show what this person has installed
        (HarnessTarget::Auto, InstallScope::Global) => or_generic(
            DETECTABLE.into_iter().filter(|h| is_used_on_device(*h, &home)).collect(),
        ),
        (HarnessTarget::Auto, InstallScope::Project) => detect_installed_harnesses(&home, repo_root),
        _ => vec![target],
    };

    let mut actions = Vec::new();
    for h in targets {
        let configured = match h {
            HarnessTarget::ClaudeCode => {
                setup_claude_code(scope, repo_root, &home, launch, dry_run, &mut actions)
            }
            HarnessTarget::Antigravity => {
                setup_antigravity(scope, repo_root, &home, launch, dry_run, &mut actions)
            }
            HarnessTarget::Codex => {
                setup_codex(scope, repo_root, &home, launch, dry_run, &mut actions)
            }
            HarnessTarget::OpenCode => {
                setup_opencode(scope, repo_root, &home, launch, dry_run, &mut actions)
            }
            HarnessTarget::Cursor => {
                setup_cursor(scope, repo_root, &home, launch, dry_run, &mut actions)
            }
            HarnessTarget::VsCode => {
                setup_vscode(scope, repo_root, &home, launch, dry_run, &mut actions)
            }
            HarnessTarget::DeepSeekHarness => {
                setup_deepseek_harness(scope, repo_root, &home, launch, dry_run, &mut actions)
            }
            HarnessTarget::GenericMcp => {
                // A `.codegraph` folder with files makes the folder around it a project
                let base = if scope == InstallScope::Global { &home } else { repo_root };
                setup_generic_mcp(base, launch, dry_run, &mut actions)
            }
            HarnessTarget::ShellAgent => {
                setup_shell_agent(repo_root, launch, dry_run, &mut actions)
            }
            HarnessTarget::Auto => Ok(()),
        };
        if let Err(e) = configured {
            actions.push(SetupAction {
                harness: h.as_str().into(),
                path: String::new(),
                action: "failed".into(),
                note: format!("{e:#}"),
            });
        }
    }

    Ok(SetupReport {
        scope,
        binary: launch.shell_line(),
        dry_run,
        actions,
    })
}

/// Reports a merge, or tells the user what to paste when their file had to be left alone.
fn merge_action(
    harness: HarnessTarget,
    path: &Path,
    merged: Merged,
    action: &str,
    note: &str,
    snippet: &str,
) -> SetupAction {
    let (action, note) = match merged {
        Merged::Written => (action.to_string(), note.to_string()),
        Merged::Skipped(why) => (
            "skipped_left_unchanged".to_string(),
            format!("Left your file unchanged: {why}. Add this to it yourself: {snippet}"),
        ),
    };
    SetupAction {
        harness: harness.as_str().into(),
        path: path.to_string_lossy().to_string(),
        action,
        note,
    }
}

impl SetupReport {
    /// Harnesses that still need the user's attention.
    pub fn unfinished(&self) -> Vec<&SetupAction> {
        self.actions
            .iter()
            .filter(|a| a.action == "failed" || a.action == "skipped_left_unchanged")
            .collect()
    }
}

/// Merges `mcpServers.codegraph` into the config file at `path`.
fn merge_mcp_servers(
    harness: HarnessTarget,
    path: &Path,
    server: serde_json::Value,
    note: &str,
    dry_run: bool,
) -> Result<SetupAction> {
    let merged = merge_json(path, &["mcpServers", "codegraph"], &server, dry_run)?;
    let action = if dry_run { "would_merge_mcp" } else { "merged_mcp" };
    let snippet = json!({ "mcpServers": { "codegraph": server } }).to_string();
    Ok(merge_action(harness, path, merged, action, note, &snippet))
}

fn setup_claude_code(
    scope: InstallScope,
    repo_root: &Path,
    home: &Path,
    launch: &LaunchCommand,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let mcp_path = match scope {
        InstallScope::Project => repo_root.join(".mcp.json"),
        InstallScope::Global => home.join(".claude.json"),
    };
    actions.push(merge_mcp_servers(
        HarnessTarget::ClaudeCode,
        &mcp_path,
        launch.mcp_server(),
        "Or install via Claude Code marketplace: /plugin marketplace add y-wenbin/CodeGraph",
        dry_run,
    )?);

    let skills_root = match scope {
        InstallScope::Project => repo_root.join(".claude/skills"),
        InstallScope::Global => home.join(".claude/skills"),
    };
    write_canonical_skills(&skills_root, dry_run)?;
    actions.push(SetupAction {
        harness: "claude-code".into(),
        path: skills_root.to_string_lossy().to_string(),
        action: if dry_run { "would_write_skills" } else { "wrote_skills" }.into(),
        note: "Installed codegraph-orient, codegraph-safe-edit, and codegraph-product skills."
            .into(),
    });
    Ok(())
}

fn setup_antigravity(
    scope: InstallScope,
    repo_root: &Path,
    home: &Path,
    launch: &LaunchCommand,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let plugin_dir = match scope {
        InstallScope::Global => home.join(".gemini/config/plugins/codegraph"),
        InstallScope::Project => repo_root.join(".agents/plugins/codegraph"),
    };
    if !dry_run {
        fs::create_dir_all(plugin_dir.join("assets"))?;
        fs::create_dir_all(plugin_dir.join("rules"))?;
        fs::write(plugin_dir.join("plugin.json"), ANTIGRAVITY_PLUGIN_JSON)?;
        fs::write(plugin_dir.join("assets/logo.svg"), LOGO_SVG)?;
        fs::write(plugin_dir.join("rules/AGENTS.md"), RULES_AGENTS)?;
        let mcp_cfg = json!({ "mcpServers": { "codegraph": launch.mcp_server() } });
        // `echo {}` keeps the session starting normally when CodeGraph itself cannot run
        let hooks = json!({
            "codegraph": {
                "SessionStart": [{
                    "type": "command",
                    "command": format!("{} hook session-start || echo {{}}", launch.shell_line()),
                    "timeout": 120
                }]
            }
        });
        fs::write(plugin_dir.join("hooks.json"), serde_json::to_string_pretty(&hooks)? + "\n")?;
        fs::write(
            plugin_dir.join("mcp_config.json"),
            serde_json::to_string_pretty(&mcp_cfg)? + "\n",
        )?;
    }
    write_canonical_skills(&plugin_dir.join("skills"), dry_run)?;
    actions.push(SetupAction {
        harness: "antigravity".into(),
        path: plugin_dir.to_string_lossy().to_string(),
        action: if dry_run {
            "would_install_plugin_bundle"
        } else {
            "installed_plugin_bundle"
        }
        .into(),
        note: "Installed Antigravity plugin bundle (config.json untouched; enable in Customizations -> Plugins if needed)."
            .into(),
    });
    Ok(())
}

fn setup_codex(
    scope: InstallScope,
    repo_root: &Path,
    home: &Path,
    launch: &LaunchCommand,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let toml_path = match scope {
        InstallScope::Global => home.join(".codex/config.toml"),
        InstallScope::Project => repo_root.join(".codex/config.toml"),
    };
    let merged = merge_codex_toml(&toml_path, launch, dry_run)?;
    actions.push(merge_action(
        HarnessTarget::Codex,
        &toml_path,
        merged,
        if dry_run { "would_merge_toml" } else { "merged_toml" },
        "Configured [mcp_servers.codegraph] cleanly without altering other TOML sections.",
        &format!("command = {}, args = {}", json!(launch.command), json!(launch.mcp_args())),
    ));
    Ok(())
}

fn setup_opencode(
    scope: InstallScope,
    repo_root: &Path,
    home: &Path,
    launch: &LaunchCommand,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let cfg_path = match scope {
        InstallScope::Global => home.join(".config/opencode/opencode.json"),
        InstallScope::Project => repo_root.join("opencode.json"),
    };
    let mut command = vec![launch.command.clone()];
    command.extend(launch.mcp_args());
    let server = json!({ "type": "local", "command": command, "disabled": false });
    let merged = merge_json(&cfg_path, &["mcp", "servers", "codegraph"], &server, dry_run)?;
    actions.push(merge_action(
        HarnessTarget::OpenCode,
        &cfg_path,
        merged,
        if dry_run { "would_merge_json" } else { "merged_json" },
        "Merged mcp.servers.codegraph into OpenCode config.",
        &json!({ "mcp": { "servers": { "codegraph": server } } }).to_string(),
    ));

    let skills_root = match scope {
        InstallScope::Global => home.join(".config/opencode/skills"),
        InstallScope::Project => repo_root.join(".opencode/skills"),
    };
    write_canonical_skills(&skills_root, dry_run)?;
    actions.push(SetupAction {
        harness: "opencode".into(),
        path: skills_root.to_string_lossy().to_string(),
        action: if dry_run { "would_write_skills" } else { "wrote_skills" }.into(),
        note: "Installed portable CodeGraph SKILL.md modules for OpenCode.".into(),
    });
    Ok(())
}

fn setup_cursor(
    scope: InstallScope,
    repo_root: &Path,
    home: &Path,
    launch: &LaunchCommand,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let base_dir = match scope {
        InstallScope::Global => home.join(".cursor"),
        InstallScope::Project => repo_root.join(".cursor"),
    };
    let mcp_path = base_dir.join("mcp.json");
    actions.push(merge_mcp_servers(
        HarnessTarget::Cursor,
        &mcp_path,
        launch.mcp_server(),
        "Merged mcpServers.codegraph for Cursor.",
        dry_run,
    )?);

    let rule_path = base_dir.join("rules/codegraph.mdc");
    if !dry_run {
        if let Some(p) = rule_path.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(&rule_path, CURSOR_RULE_MDC)?;
    }
    actions.push(SetupAction {
        harness: "cursor".into(),
        path: rule_path.to_string_lossy().to_string(),
        action: if dry_run { "would_write_rule" } else { "wrote_rule" }.into(),
        note: "Installed Cursor always-apply rule (.cursor/rules/codegraph.mdc).".into(),
    });

    let skills_root = base_dir.join("skills");
    write_canonical_skills(&skills_root, dry_run)?;
    actions.push(SetupAction {
        harness: "cursor".into(),
        path: skills_root.to_string_lossy().to_string(),
        action: if dry_run { "would_write_skills" } else { "wrote_skills" }.into(),
        note: "Installed codegraph-orient, codegraph-safe-edit, and codegraph-product skills for Cursor."
            .into(),
    });
    Ok(())
}

/// VS Code runs GitHub Copilot, which reads these files in the editor and in its own CLI.
fn setup_vscode(
    scope: InstallScope,
    repo_root: &Path,
    home: &Path,
    launch: &LaunchCommand,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let (mcp_path, skills_root) = match scope {
        InstallScope::Global => (
            home.join(".copilot/mcp-config.json"),
            home.join(".copilot/skills"),
        ),
        InstallScope::Project => (repo_root.join(".mcp.json"), repo_root.join(".github/skills")),
    };
    let mut server = launch.mcp_server();
    if scope == InstallScope::Global {
        server["type"] = json!("stdio");
        server["tools"] = json!(["*"]);
    }
    actions.push(merge_mcp_servers(
        HarnessTarget::VsCode,
        &mcp_path,
        server,
        "Merged mcpServers.codegraph for GitHub Copilot in VS Code.",
        dry_run,
    )?);

    write_canonical_skills(&skills_root, dry_run)?;
    actions.push(SetupAction {
        harness: "vscode".into(),
        path: skills_root.to_string_lossy().to_string(),
        action: if dry_run { "would_write_skills" } else { "wrote_skills" }.into(),
        note: "Installed codegraph-orient, codegraph-safe-edit, and codegraph-product skills for GitHub Copilot."
            .into(),
    });
    Ok(())
}

fn setup_deepseek_harness(
    scope: InstallScope,
    repo_root: &Path,
    home: &Path,
    launch: &LaunchCommand,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let base_dir = match scope {
        InstallScope::Global => home.join(".deepseek"),
        InstallScope::Project => repo_root.join(".deepseek"),
    };
    let mcp_path = base_dir.join("mcp.json");
    actions.push(merge_mcp_servers(
        HarnessTarget::DeepSeekHarness,
        &mcp_path,
        launch.mcp_server(),
        "Merged mcpServers.codegraph for DeepSeek harness.",
        dry_run,
    )?);

    let rule_path = base_dir.join("rules/AGENTS.md");
    if !dry_run {
        if let Some(p) = rule_path.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(&rule_path, RULES_AGENTS)?;
    }
    actions.push(SetupAction {
        harness: "deepseek-harness".into(),
        path: rule_path.to_string_lossy().to_string(),
        action: if dry_run { "would_write_rule" } else { "wrote_rule" }.into(),
        note: "Installed DeepSeek harness steering rules (rules/AGENTS.md).".into(),
    });

    let skills_root = base_dir.join("skills");
    write_canonical_skills(&skills_root, dry_run)?;
    actions.push(SetupAction {
        harness: "deepseek-harness".into(),
        path: skills_root.to_string_lossy().to_string(),
        action: if dry_run { "would_write_skills" } else { "wrote_skills" }.into(),
        note: "Installed codegraph-orient, codegraph-safe-edit, and codegraph-product skills for DeepSeek harness."
            .into(),
    });
    Ok(())
}

fn setup_generic_mcp(
    base: &Path,
    launch: &LaunchCommand,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let stdio_path = base.join(".codegraph/mcp-stdio.json");
    let http_path = base.join(".codegraph/mcp-http.json");
    if !dry_run {
        if let Some(p) = stdio_path.parent() {
            fs::create_dir_all(p)?;
        }
        let stdio = json!({ "mcpServers": { "codegraph": launch.mcp_server() } });
        let http = json!({
            "mcpServers": {
                "codegraph": {
                    "transport": "streamable-http",
                    "url": "http://127.0.0.1:7421/mcp"
                }
            }
        });
        fs::write(&stdio_path, serde_json::to_string_pretty(&stdio)? + "\n")?;
        fs::write(&http_path, serde_json::to_string_pretty(&http)? + "\n")?;
    }
    actions.push(SetupAction {
        harness: "generic-mcp".into(),
        path: stdio_path.to_string_lossy().to_string(),
        action: if dry_run { "would_write_templates" } else { "wrote_templates" }.into(),
        note: "Generated stdio and Streamable HTTP MCP configs for DeepSeek / OpenHands / Cline / Goose."
            .into(),
    });
    Ok(())
}

fn setup_shell_agent(
    repo_root: &Path,
    launch: &LaunchCommand,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let agents_md = repo_root.join("AGENTS.md");
    let start_marker = "<!-- codegraph:start -->";
    let end_marker = "<!-- codegraph:end -->";
    let binary = launch.shell_line();
    let block = format!(
        "{start_marker}\n{RULES_AGENTS}\nBinary: `{binary}` (supports `mcp`, `mcp --transport http`, and CLI JSON mode).\n{end_marker}\n"
    );

    let existing = fs::read_to_string(&agents_md).unwrap_or_default();
    let updated = if let (Some(s), Some(e)) = (existing.find(start_marker), existing.find(end_marker))
    {
        let after_end = e + end_marker.len();
        let tail = existing[after_end..].trim_start_matches('\n');
        let prefix = &existing[..s];
        format!("{prefix}{block}{tail}")
    } else if existing.is_empty() {
        block
    } else {
        let sep = if existing.ends_with('\n') { "\n" } else { "\n\n" };
        format!("{existing}{sep}{block}")
    };

    if !dry_run {
        fs::write(&agents_md, updated)?;
    }
    actions.push(SetupAction {
        harness: "shell-agent".into(),
        path: agents_md.to_string_lossy().to_string(),
        action: if dry_run {
            "would_update_agents_md"
        } else {
            "updated_agents_md"
        }
        .into(),
        note: "Merged idempotent CodeGraph instructions into AGENTS.md for DeepSeek / SWE-agent / shell harnesses."
            .into(),
    });
    Ok(())
}

fn write_canonical_skills(skills_root: &Path, dry_run: bool) -> Result<()> {
    if dry_run {
        return Ok(());
    }
    for (dir_name, content) in [
        ("codegraph-orient", SKILL_ORIENT),
        ("codegraph-safe-edit", SKILL_SAFE_EDIT),
        ("codegraph-product", SKILL_PRODUCT),
    ] {
        let dir = skills_root.join(dir_name);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("SKILL.md"), content)?;
    }
    Ok(())
}

/// Runs a fast diagnostic check of SQLite WAL+FTS5, embedded UI, git, and harness detection.
pub fn run_doctor(
    repo_root: &Path,
    home_override: Option<&Path>,
    codegraph_home: &Path,
) -> Result<DoctorReport> {
    let home = home_override
        .map(Path::to_path_buf)
        .unwrap_or_else(user_home_dir);

    let sqlite_ok = GraphStore::open_in_memory()
        .and_then(|s| s.stats())
        .is_ok();

    let git_ok = Command::new("git")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    let detected: Vec<String> = detect_installed_harnesses(&home, repo_root)
        .into_iter()
        .map(|h| h.as_str().to_string())
        .collect();

    let repos = list_registered_repos(codegraph_home);

    Ok(DoctorReport {
        status: if sqlite_ok { "ok".into() } else { "degraded".into() },
        version: env!("CARGO_PKG_VERSION").into(),
        embedded_ui_available: has_embedded_ui(),
        sqlite_wal_fts5_ok: sqlite_ok,
        git_available: git_ok,
        detected_harnesses: detected,
        registered_repos_count: repos.len(),
        codegraph_home: codegraph_home.to_string_lossy().to_string(),
    })
}

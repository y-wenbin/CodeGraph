use crate::embedded_ui::has_embedded_ui;
use crate::workspace::{list_registered_repos, user_home_dir};
use anyhow::{anyhow, Result};
use codegraph_store::GraphStore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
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
            "deepseek" | "deepseek-harness" => Ok(Self::DeepSeekHarness),
            "generic" | "generic-mcp" | "mcp" => Ok(Self::GenericMcp),
            "shell" | "shell-agent" | "oss" => Ok(Self::ShellAgent),
            other => Err(anyhow!(
                "unknown harness `{other}` (expected: auto, claude-code, antigravity, codex, opencode, cursor, deepseek-harness, generic-mcp, shell-agent)"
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

pub fn detect_installed_harnesses(home_dir: &Path, repo_root: &Path) -> Vec<HarnessTarget> {
    let mut found = Vec::new();
    if home_dir.join(".claude").is_dir()
        || home_dir.join(".claude.json").is_file()
        || repo_root.join(".claude").is_dir()
    {
        found.push(HarnessTarget::ClaudeCode);
    }
    if home_dir.join(".gemini/config").is_dir() || repo_root.join(".agents").is_dir() {
        found.push(HarnessTarget::Antigravity);
    }
    if home_dir.join(".codex").is_dir() || repo_root.join(".codex").is_dir() {
        found.push(HarnessTarget::Codex);
    }
    if home_dir.join(".config/opencode").is_dir() || repo_root.join(".opencode").is_dir() {
        found.push(HarnessTarget::OpenCode);
    }
    if home_dir.join(".cursor").is_dir() || repo_root.join(".cursor").is_dir() {
        found.push(HarnessTarget::Cursor);
    }
    if home_dir.join(".deepseek").is_dir() || repo_root.join(".deepseek").is_dir() {
        found.push(HarnessTarget::DeepSeekHarness);
    }
    if found.is_empty() {
        found.push(HarnessTarget::GenericMcp);
    }
    found
}

/// Installs/merges CodeGraph MCP configs, skills, and rules for one or all detected harnesses.
/// All operations are idempotent and preserve existing user configurations.
pub fn run_setup(
    target: HarnessTarget,
    scope: InstallScope,
    repo_root: &Path,
    home_override: Option<&Path>,
    binary_cmd: &str,
    dry_run: bool,
) -> Result<SetupReport> {
    let home = home_override
        .map(Path::to_path_buf)
        .unwrap_or_else(user_home_dir);
    let targets = if target == HarnessTarget::Auto {
        detect_installed_harnesses(&home, repo_root)
    } else {
        vec![target]
    };

    let mut actions = Vec::new();
    for h in targets {
        match h {
            HarnessTarget::ClaudeCode => {
                setup_claude_code(scope, repo_root, &home, binary_cmd, dry_run, &mut actions)?;
            }
            HarnessTarget::Antigravity => {
                setup_antigravity(scope, repo_root, &home, binary_cmd, dry_run, &mut actions)?;
            }
            HarnessTarget::Codex => {
                setup_codex(scope, repo_root, &home, binary_cmd, dry_run, &mut actions)?;
            }
            HarnessTarget::OpenCode => {
                setup_opencode(scope, repo_root, &home, binary_cmd, dry_run, &mut actions)?;
            }
            HarnessTarget::Cursor => {
                setup_cursor(scope, repo_root, &home, binary_cmd, dry_run, &mut actions)?;
            }
            HarnessTarget::DeepSeekHarness => {
                setup_deepseek_harness(scope, repo_root, &home, binary_cmd, dry_run, &mut actions)?;
            }
            HarnessTarget::GenericMcp => {
                setup_generic_mcp(repo_root, binary_cmd, dry_run, &mut actions)?;
            }
            HarnessTarget::ShellAgent => {
                setup_shell_agent(repo_root, binary_cmd, dry_run, &mut actions)?;
            }
            HarnessTarget::Auto => {}
        }
    }

    Ok(SetupReport {
        scope,
        binary: binary_cmd.to_string(),
        dry_run,
        actions,
    })
}

fn setup_claude_code(
    scope: InstallScope,
    repo_root: &Path,
    home: &Path,
    binary_cmd: &str,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let mcp_path = match scope {
        InstallScope::Project => repo_root.join(".mcp.json"),
        InstallScope::Global => home.join(".claude.json"),
    };
    merge_mcp_servers_json(&mcp_path, binary_cmd, dry_run)?;
    actions.push(SetupAction {
        harness: "claude-code".into(),
        path: mcp_path.to_string_lossy().to_string(),
        action: if dry_run { "would_merge_mcp" } else { "merged_mcp" }.into(),
        note: "Or install via Claude Code marketplace: /plugin marketplace add y-wenbin/CodeGraph"
            .into(),
    });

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
    binary_cmd: &str,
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
        let mcp_cfg = json!({
            "mcpServers": {
                "codegraph": {
                    "command": binary_cmd,
                    "args": ["mcp"]
                }
            }
        });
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
    binary_cmd: &str,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let toml_path = match scope {
        InstallScope::Global => home.join(".codex/config.toml"),
        InstallScope::Project => repo_root.join(".codex/config.toml"),
    };
    merge_codex_toml(&toml_path, binary_cmd, dry_run)?;
    actions.push(SetupAction {
        harness: "codex".into(),
        path: toml_path.to_string_lossy().to_string(),
        action: if dry_run {
            "would_merge_toml"
        } else {
            "merged_toml"
        }
        .into(),
        note: "Configured [mcp_servers.codegraph] cleanly without altering other TOML sections."
            .into(),
    });
    Ok(())
}

fn setup_opencode(
    scope: InstallScope,
    repo_root: &Path,
    home: &Path,
    binary_cmd: &str,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let cfg_path = match scope {
        InstallScope::Global => home.join(".config/opencode/opencode.json"),
        InstallScope::Project => repo_root.join("opencode.json"),
    };
    merge_opencode_json(&cfg_path, binary_cmd, dry_run)?;
    actions.push(SetupAction {
        harness: "opencode".into(),
        path: cfg_path.to_string_lossy().to_string(),
        action: if dry_run { "would_merge_json" } else { "merged_json" }.into(),
        note: "Merged mcp.servers.codegraph into OpenCode config.".into(),
    });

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
    binary_cmd: &str,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let base_dir = match scope {
        InstallScope::Global => home.join(".cursor"),
        InstallScope::Project => repo_root.join(".cursor"),
    };
    let mcp_path = base_dir.join("mcp.json");
    merge_mcp_servers_json(&mcp_path, binary_cmd, dry_run)?;
    actions.push(SetupAction {
        harness: "cursor".into(),
        path: mcp_path.to_string_lossy().to_string(),
        action: if dry_run { "would_merge_mcp" } else { "merged_mcp" }.into(),
        note: "Merged mcpServers.codegraph for Cursor.".into(),
    });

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

fn setup_deepseek_harness(
    scope: InstallScope,
    repo_root: &Path,
    home: &Path,
    binary_cmd: &str,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let base_dir = match scope {
        InstallScope::Global => home.join(".deepseek"),
        InstallScope::Project => repo_root.join(".deepseek"),
    };
    let mcp_path = base_dir.join("mcp.json");
    merge_mcp_servers_json(&mcp_path, binary_cmd, dry_run)?;
    actions.push(SetupAction {
        harness: "deepseek-harness".into(),
        path: mcp_path.to_string_lossy().to_string(),
        action: if dry_run { "would_merge_mcp" } else { "merged_mcp" }.into(),
        note: "Merged mcpServers.codegraph for DeepSeek harness.".into(),
    });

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
    repo_root: &Path,
    binary_cmd: &str,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let stdio_path = repo_root.join(".codegraph/mcp-stdio.json");
    let http_path = repo_root.join(".codegraph/mcp-http.json");
    if !dry_run {
        if let Some(p) = stdio_path.parent() {
            fs::create_dir_all(p)?;
        }
        let stdio = json!({
            "mcpServers": {
                "codegraph": {
                    "command": binary_cmd,
                    "args": ["mcp"]
                }
            }
        });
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
    binary_cmd: &str,
    dry_run: bool,
    actions: &mut Vec<SetupAction>,
) -> Result<()> {
    let agents_md = repo_root.join("AGENTS.md");
    let start_marker = "<!-- codegraph:start -->";
    let end_marker = "<!-- codegraph:end -->";
    let block = format!(
        "{start_marker}\n{RULES_AGENTS}\nBinary: `{binary_cmd}` (supports `mcp`, `mcp --transport http`, and CLI JSON mode).\n{end_marker}\n"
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

fn merge_mcp_servers_json(path: &Path, binary_cmd: &str, dry_run: bool) -> Result<()> {
    let mut root: Value = if path.is_file() {
        let raw = fs::read_to_string(path)?;
        serde_json::from_str(&raw).unwrap_or_else(|_| json!({}))
    } else {
        json!({})
    };
    if !root.is_object() {
        root = json!({});
    }
    let obj = root.as_object_mut().unwrap();
    let servers = obj
        .entry("mcpServers".to_string())
        .or_insert_with(|| json!({}));
    if !servers.is_object() {
        *servers = json!({});
    }
    servers.as_object_mut().unwrap().insert(
        "codegraph".to_string(),
        json!({
            "command": binary_cmd,
            "args": ["mcp"]
        }),
    );
    if !dry_run {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(path, serde_json::to_string_pretty(&root)? + "\n")?;
    }
    Ok(())
}

fn merge_opencode_json(path: &Path, binary_cmd: &str, dry_run: bool) -> Result<()> {
    let mut root: Value = if path.is_file() {
        let raw = fs::read_to_string(path)?;
        serde_json::from_str(&raw).unwrap_or_else(|_| json!({}))
    } else {
        json!({})
    };
    if !root.is_object() {
        root = json!({});
    }
    let mcp = root
        .as_object_mut()
        .unwrap()
        .entry("mcp".to_string())
        .or_insert_with(|| json!({}));
    if !mcp.is_object() {
        *mcp = json!({});
    }
    let servers = mcp
        .as_object_mut()
        .unwrap()
        .entry("servers".to_string())
        .or_insert_with(|| json!({}));
    if !servers.is_object() {
        *servers = json!({});
    }
    servers.as_object_mut().unwrap().insert(
        "codegraph".to_string(),
        json!({
            "type": "local",
            "command": [binary_cmd, "mcp"],
            "disabled": false
        }),
    );
    if !dry_run {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(path, serde_json::to_string_pretty(&root)? + "\n")?;
    }
    Ok(())
}

fn merge_codex_toml(path: &Path, binary_cmd: &str, dry_run: bool) -> Result<()> {
    let section_header = "[mcp_servers.codegraph]";
    let escaped_cmd = binary_cmd.replace('\\', "\\\\").replace('"', "\\\"");
    let new_block = format!(
        "{section_header}\ncommand = \"{escaped_cmd}\"\nargs = [\"mcp\"]\n"
    );

    let existing = if path.is_file() {
        fs::read_to_string(path)?
    } else {
        String::new()
    };

    let mut out_lines: Vec<String> = Vec::new();
    let mut skipping_codegraph = false;
    let mut replaced = false;

    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed == section_header {
            skipping_codegraph = true;
            if !replaced {
                out_lines.push(new_block.trim_end_matches('\n').to_string());
                replaced = true;
            }
            continue;
        }
        if skipping_codegraph && trimmed.starts_with('[') && trimmed.ends_with(']') {
            skipping_codegraph = false;
        }
        if !skipping_codegraph {
            out_lines.push(line.to_string());
        }
    }

    if !replaced {
        if !out_lines.is_empty() && !out_lines.last().map(|l| l.is_empty()).unwrap_or(true) {
            out_lines.push(String::new());
        }
        out_lines.push(new_block.trim_end_matches('\n').to_string());
    }

    let final_toml = out_lines.join("\n") + "\n";
    if !dry_run {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(path, final_toml)?;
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

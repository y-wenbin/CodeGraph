//! `the-cartographer setup`, which adds The Cartographer to coding tools ("harnesses"), and `the-cartographer doctor`.

use crate::embedded_ui::has_embedded_ui;
use crate::harness_config::{is_old_server, merge_codex_toml, merge_json, LaunchCommand, Merged};
use crate::workspace::{list_registered_repos, user_home_dir};
use anyhow::{anyhow, Result};
use cartographer_graph::project_file_problems;
use cartographer_store::names::{dir_in, OLD_NAME};
use cartographer_store::GraphStore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SKILLS: [(&str, &str); 3] = [
    ("cartographer-orient", include_str!("../../../skills/cartographer-orient/SKILL.md")),
    ("cartographer-safe-edit", include_str!("../../../skills/cartographer-safe-edit/SKILL.md")),
    ("cartographer-product", include_str!("../../../skills/cartographer-product/SKILL.md")),
];
const RULES_AGENTS: &str = include_str!("../../../rules/cartographer-agent-rules.md");
const CURSOR_RULE_MDC: &str = include_str!("../../../plugins/cursor/rules/cartographer.mdc");
const LOGO_SVG: &str = include_str!("../../../plugins/antigravity/assets/logo.svg");
const ANTIGRAVITY_PLUGIN_JSON: &str = include_str!("../../../plugins/antigravity/plugin.json");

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
    pub cartographer_home: String,
    /// Why files in `.cartographer` can't be read
    pub project_file_problems: Vec<String>,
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

/// Installs/merges The Cartographer's MCP configs, skills, and rules for one or all detected harnesses.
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
    let home = home_override.map_or_else(user_home_dir, Path::to_path_buf);
    let targets = match (target, scope) {
        // Settings that a team committed don't show what this person has installed
        (HarnessTarget::Auto, InstallScope::Global) => or_generic(
            DETECTABLE.into_iter().filter(|h| is_used_on_device(*h, &home)).collect(),
        ),
        (HarnessTarget::Auto, InstallScope::Project) => detect_installed_harnesses(&home, repo_root),
        _ => vec![target],
    };

    let mut setup = Setup { scope, repo_root, home: &home, launch, dry_run, actions: Vec::new() };
    for harness in targets {
        if let Err(e) = setup.configure(harness) {
            setup.report(harness, Path::new(""), ["failed"; 2], &format!("{e:#}"));
        }
    }
    Ok(SetupReport { scope, binary: launch.shell_line(), dry_run, actions: setup.actions })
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

/// One run of `the-cartographer setup`: where it writes, and what it did.
struct Setup<'a> {
    scope: InstallScope,
    repo_root: &'a Path,
    home: &'a Path,
    launch: &'a LaunchCommand,
    dry_run: bool,
    actions: Vec<SetupAction>,
}

impl Setup<'_> {
    /// `global` in the home folder, or `project` in the repository
    fn place(&self, global: &str, project: &str) -> PathBuf {
        match self.scope {
            InstallScope::Global => self.home.join(global),
            InstallScope::Project => self.repo_root.join(project),
        }
    }

    /// `action` in the past tense, such as `wrote_skills`, or what it `would` do in a dry run
    fn report(&mut self, harness: HarnessTarget, path: &Path, [would, action]: [&str; 2], note: &str) {
        self.actions.push(SetupAction {
            harness: harness.as_str().into(),
            path: path.to_string_lossy().into_owned(),
            action: if self.dry_run { would } else { action }.into(),
            note: note.into(),
        });
    }

    fn write(&self, path: &Path, content: &str) -> Result<()> {
        if self.dry_run {
            return Ok(());
        }
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        Ok(fs::write(path, content)?)
    }

    fn write_json(&self, path: &Path, content: &Value) -> Result<()> {
        self.write(path, &(serde_json::to_string_pretty(content)? + "\n"))
    }

    fn write_skills(&self, folder: &Path) -> Result<()> {
        for (name, content) in SKILLS {
            self.write(&folder.join(name).join("SKILL.md"), content)?;
        }
        Ok(())
    }

    /// Removes files that setup wrote under the old name, and folders in `base` that this leaves empty.
    fn remove_old(&mut self, harness: HarnessTarget, base: &Path, files: &[String]) -> Result<()> {
        for path in files.iter().map(|file| base.join(file)).filter(|path| path.is_file()) {
            if !self.dry_run {
                fs::remove_file(&path)?;
                // Fails at the first folder that has more in it
                let _ = path.ancestors().skip(1).take_while(|dir| *dir != base).try_for_each(fs::remove_dir);
            }
            self.report(harness, &path, ["would_remove_old_file", "removed_old_file"], "Replaced by the file with the new name.");
        }
        Ok(())
    }

    fn install_skills(&mut self, harness: HarnessTarget, folder: &Path, note: &str) -> Result<()> {
        self.write_skills(folder)?;
        self.remove_old(harness, folder, &old_skills(""))?;
        self.report(harness, folder, ["would_write_skills", "wrote_skills"], note);
        Ok(())
    }

    fn install_rule(&mut self, harness: HarnessTarget, path: &Path, content: &str, note: &str) -> Result<()> {
        self.write(path, content)?;
        self.report(harness, path, ["would_write_rule", "wrote_rule"], note);
        Ok(())
    }

    /// Reports a merge, or tells the user what to paste when their file had to be left alone.
    fn report_merge(&mut self, harness: HarnessTarget, path: &Path, merged: Merged, action: [&str; 2], note: &str, snippet: &str) {
        match merged {
            Merged::Written => self.report(harness, path, action, note),
            Merged::WrittenBesideOldName => {
                self.report(harness, path, action, note);
                let note = format!(
                    "Left the server `{OLD_NAME}` in this file as it is, because setup did not write it. Remove it if it \
                     starts The Cartographer too."
                );
                self.report(harness, path, ["left_unrecognized_server"; 2], &note);
            }
            Merged::Skipped(why) => {
                let note = format!("Left your file unchanged: {why}. Add this to it yourself: {snippet}");
                self.report(harness, path, ["skipped_left_unchanged"; 2], &note);
            }
        }
    }

    /// Merges `mcpServers.the-cartographer` into the config file at `path`.
    fn merge_mcp_server(&mut self, harness: HarnessTarget, path: &Path, server: Value, note: &str) -> Result<()> {
        let merged = merge_json(path, &["mcpServers", "the-cartographer"], &server, self.dry_run)?;
        let snippet = mcp_servers(server).to_string();
        self.report_merge(harness, path, merged, ["would_merge_mcp", "merged_mcp"], note, &snippet);
        Ok(())
    }

    fn configure(&mut self, harness: HarnessTarget) -> Result<()> {
        match harness {
            HarnessTarget::ClaudeCode => {
                let config = self.place(".claude.json", ".mcp.json");
                let note = "Or install via Claude Code marketplace: /plugin marketplace add y-wenbin/the-cartographer";
                self.merge_mcp_server(harness, &config, self.launch.mcp_server(), note)?;
                let skills = self.place(".claude/skills", ".claude/skills");
                self.install_skills(harness, &skills, "Installed cartographer-orient, cartographer-safe-edit, and cartographer-product skills.")
            }
            HarnessTarget::Antigravity => self.install_antigravity_plugin(),
            HarnessTarget::Codex => {
                let config = self.place(".codex/config.toml", ".codex/config.toml");
                let merged = merge_codex_toml(&config, self.launch, self.dry_run)?;
                let note = "Configured [mcp_servers.the-cartographer] cleanly without altering other TOML sections.";
                let snippet = format!("command = {}, args = {}", json!(self.launch.command), json!(self.launch.mcp_args()));
                self.report_merge(harness, &config, merged, ["would_merge_toml", "merged_toml"], note, &snippet);
                Ok(())
            }
            HarnessTarget::OpenCode => {
                let config = self.place(".config/opencode/opencode.json", "opencode.json");
                let command: Vec<String> = [self.launch.command.clone()].into_iter().chain(self.launch.mcp_args()).collect();
                let server = json!({ "type": "local", "command": command, "disabled": false });
                let merged = merge_json(&config, &["mcp", "servers", "the-cartographer"], &server, self.dry_run)?;
                let note = "Merged mcp.servers.the-cartographer into OpenCode config.";
                let snippet = json!({ "mcp": { "servers": { "the-cartographer": server } } }).to_string();
                self.report_merge(harness, &config, merged, ["would_merge_json", "merged_json"], note, &snippet);
                let skills = self.place(".config/opencode/skills", ".opencode/skills");
                self.install_skills(harness, &skills, "Installed The Cartographer's portable SKILL.md modules for OpenCode.")
            }
            HarnessTarget::Cursor => {
                let folder = self.place(".cursor", ".cursor");
                let note = "Merged mcpServers.the-cartographer for Cursor.";
                self.merge_mcp_server(harness, &folder.join("mcp.json"), self.launch.mcp_server(), note)?;
                let note = "Installed Cursor always-apply rule (.cursor/rules/cartographer.mdc).";
                self.install_rule(harness, &folder.join("rules/cartographer.mdc"), CURSOR_RULE_MDC, note)?;
                self.remove_old(harness, &folder, &[format!("rules/{OLD_NAME}.mdc")])?;
                let note = "Installed cartographer-orient, cartographer-safe-edit, and cartographer-product skills for Cursor.";
                self.install_skills(harness, &folder.join("skills"), note)
            }
            // VS Code runs GitHub Copilot, which reads these files in the editor and in its own CLI
            HarnessTarget::VsCode => {
                let config = self.place(".copilot/mcp-config.json", ".mcp.json");
                let mut server = self.launch.mcp_server();
                if self.scope == InstallScope::Global {
                    server["type"] = json!("stdio");
                    server["tools"] = json!(["*"]);
                }
                self.merge_mcp_server(harness, &config, server, "Merged mcpServers.the-cartographer for GitHub Copilot in VS Code.")?;
                let skills = self.place(".copilot/skills", ".github/skills");
                let note = "Installed cartographer-orient, cartographer-safe-edit, and cartographer-product skills for GitHub Copilot.";
                self.install_skills(harness, &skills, note)
            }
            HarnessTarget::DeepSeekHarness => {
                let folder = self.place(".deepseek", ".deepseek");
                let note = "Merged mcpServers.the-cartographer for DeepSeek harness.";
                self.merge_mcp_server(harness, &folder.join("mcp.json"), self.launch.mcp_server(), note)?;
                let note = "Installed DeepSeek harness steering rules (rules/AGENTS.md).";
                self.install_rule(harness, &folder.join("rules/AGENTS.md"), RULES_AGENTS, note)?;
                let note = "Installed cartographer-orient, cartographer-safe-edit, and cartographer-product skills for DeepSeek harness.";
                self.install_skills(harness, &folder.join("skills"), note)
            }
            HarnessTarget::GenericMcp => {
                // In the home folder for `global`: a `.cartographer` folder with files makes the folder around it a project
                let folder = self.place(dir_in(self.home), dir_in(self.repo_root));
                let stdio = folder.join("mcp-stdio.json");
                let http = json!({ "transport": "streamable-http", "url": "http://127.0.0.1:7421/mcp" });
                self.write_json(&stdio, &mcp_servers(self.launch.mcp_server()))?;
                self.write_json(&folder.join("mcp-http.json"), &mcp_servers(http))?;
                let note = "Generated stdio and Streamable HTTP MCP configs for DeepSeek / OpenHands / Cline / Goose.";
                self.report(harness, &stdio, ["would_write_templates", "wrote_templates"], note);
                Ok(())
            }
            HarnessTarget::ShellAgent => {
                let path = self.repo_root.join("AGENTS.md");
                let existing = fs::read_to_string(&path).unwrap_or_default();
                self.write(&path, &with_agent_rules(&existing, self.launch))?;
                let note = "Merged The Cartographer's instructions into AGENTS.md for DeepSeek / SWE-agent / shell harnesses.";
                self.report(harness, &path, ["would_update_agents_md", "updated_agents_md"], note);
                Ok(())
            }
            HarnessTarget::Auto => Ok(()),
        }
    }

    fn install_antigravity_plugin(&mut self) -> Result<()> {
        let folder = self.place(".gemini/config/plugins/the-cartographer", ".agents/plugins/the-cartographer");
        self.write(&folder.join("plugin.json"), ANTIGRAVITY_PLUGIN_JSON)?;
        self.write(&folder.join("assets/logo.svg"), LOGO_SVG)?;
        self.write(&folder.join("rules/AGENTS.md"), RULES_AGENTS)?;
        self.write_json(&folder.join("mcp_config.json"), &json!({ "mcpServers": { "carto": self.launch.mcp_server() } }))?;
        self.write_skills(&folder.join("skills"))?;
        self.remove_old_antigravity_plugin(folder.parent().unwrap_or(&folder))?;
        let note = "Installed Antigravity plugin bundle (config.json untouched; enable in Customizations -> Plugins if needed).";
        self.report(HarnessTarget::Antigravity, &folder, ["would_install_plugin_bundle", "installed_plugin_bundle"], note);
        Ok(())
    }

    fn remove_old_antigravity_plugin(&mut self, plugins: &Path) -> Result<()> {
        let old = plugins.join(OLD_NAME);
        let Ok(config) = fs::read(old.join("mcp_config.json")) else { return Ok(()) };
        let config: Value = serde_json::from_slice(&config).unwrap_or_default();
        if !is_old_server(&config["mcpServers"][OLD_NAME]) {
            let note = "Left this plugin as it is, because setup did not write it. Remove it if it starts The Cartographer too.";
            self.report(HarnessTarget::Antigravity, &old, ["left_unrecognized_server"; 2], note);
            return Ok(());
        }
        let files = ["plugin.json", "assets/logo.svg", "rules/AGENTS.md", "mcp_config.json", "hooks.json"];
        let mut files: Vec<String> = files.iter().map(|file| format!("{OLD_NAME}/{file}")).collect();
        files.extend(old_skills(&format!("{OLD_NAME}/skills/")));
        self.remove_old(HarnessTarget::Antigravity, plugins, &files)
    }
}

/// Where setup wrote the skills under their old names. `parent` ends with a slash, or is empty.
fn old_skills(parent: &str) -> Vec<String> {
    SKILLS.iter().map(|(name, _)| format!("{parent}{}/SKILL.md", name.replace("cartographer", OLD_NAME))).collect()
}

fn mcp_servers(server: Value) -> Value {
    json!({ "mcpServers": { "the-cartographer": server } })
}

/// `AGENTS.md` with our rules between two markers, where a later run replaces them.
fn with_agent_rules(existing: &str, launch: &LaunchCommand) -> String {
    let markers = |name: &str| [format!("<!-- {name}:start -->"), format!("<!-- {name}:end -->")];
    let [start, end] = markers("cartographer");
    let binary = launch.shell_line();
    let block = format!(
        "{start}\n{RULES_AGENTS}\nBinary: `{binary}` (supports `mcp`, `mcp --transport http`, and CLI JSON mode).\n{end}\n"
    );
    for [start, end] in [[start, end], markers(OLD_NAME)] {
        if let (Some(from), Some(to)) = (existing.find(&start), existing.find(&end)) {
            let after = existing[to + end.len()..].trim_start_matches('\n');
            return format!("{}{block}{after}", &existing[..from]);
        }
    }
    match existing {
        "" => block,
        _ if existing.ends_with('\n') => format!("{existing}\n{block}"),
        _ => format!("{existing}\n\n{block}"),
    }
}

pub fn run_doctor(
    repo_root: &Path,
    home_override: Option<&Path>,
    cartographer_home: &Path,
) -> Result<DoctorReport> {
    let home = home_override.map_or_else(user_home_dir, Path::to_path_buf);

    let sqlite_ok = GraphStore::open_in_memory().and_then(|s| s.stats()).is_ok();
    let git = Command::new("git").arg("--version").output();
    let detected = detect_installed_harnesses(&home, repo_root);
    let project_file_problems = project_file_problems(repo_root);

    Ok(DoctorReport {
        status: if sqlite_ok && project_file_problems.is_empty() { "ok".into() } else { "degraded".into() },
        version: env!("CARGO_PKG_VERSION").into(),
        embedded_ui_available: has_embedded_ui(),
        sqlite_wal_fts5_ok: sqlite_ok,
        git_available: git.is_ok_and(|out| out.status.success()),
        detected_harnesses: detected.into_iter().map(|h| h.as_str().to_string()).collect(),
        registered_repos_count: list_registered_repos(cartographer_home).len(),
        cartographer_home: cartographer_home.to_string_lossy().to_string(),
        project_file_problems,
    })
}

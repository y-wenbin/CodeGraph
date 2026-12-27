use codegraph_cli::embedded_ui::{embedded_ui_asset, embedded_ui_paths, has_embedded_ui};
use codegraph_cli::mcp::{spawn_ephemeral_mcp_http_server, McpSession};
use codegraph_cli::security::{is_repo_trusted, trust_repo, untrust_repo};
use codegraph_cli::server::{spawn_ephemeral_server, ServerConfig};
use codegraph_cli::setup::{run_doctor, run_setup, HarnessTarget, InstallScope};
use codegraph_cli::workspace::{
    build_repo_identity, compute_repo_id, list_registered_repos, prune_missing_repos, RepoRoot, StorageMode,
};
use codegraph_parser::{discover_source_files, index_repository, sync_dirty_files};
use codegraph_store::GraphStore;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn http_call(addr: SocketAddr, method: &str, path: &str, body: Option<&str>) -> (u16, String, Value) {
    let mut stream = TcpStream::connect(addr).expect("connect failed");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let payload = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    stream.write_all(req.as_bytes()).unwrap();
    stream.flush().unwrap();

    let mut reader = BufReader::new(&mut stream);
    let mut head = String::new();
    let mut content_len: Option<usize> = None;
    loop {
        let mut hline = String::new();
        if reader.read_line(&mut hline).unwrap() == 0 {
            break;
        }
        let trimmed = hline.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().ok();
            }
        }
        head.push_str(&hline);
    }

    let status = head
        .lines()
        .next()
        .expect("missing HTTP status line")
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u16>()
        .unwrap();

    let body_bytes = if let Some(len) = content_len {
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf).unwrap();
        buf
    } else {
        let mut buf = Vec::new();
        reader.read_to_end(&mut buf).unwrap();
        buf
    };
    let body_str = String::from_utf8_lossy(&body_bytes);
    let val: Value = serde_json::from_str(&body_str).unwrap_or_else(|_| json!({ "raw": body_str }));
    (status, head, val)
}

fn run_git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git failed");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

#[test]
fn phase_d1_embedded_ui_serves_without_external_dist_dir() {
    assert!(
        has_embedded_ui(),
        "Explorer UI must be embedded into codegraph binary at build time"
    );
    let paths = embedded_ui_paths();
    let worker_rel = paths
        .iter()
        .copied()
        .find(|p| p.starts_with("assets/elk-worker") && p.ends_with(".js"))
        .expect("embedded assets/elk-worker*.js missing");
    let index_js_rel = paths
        .iter()
        .copied()
        .find(|p| p.starts_with("assets/index-") && p.ends_with(".js"))
        .expect("embedded assets/index-*.js missing");
    let index_js_bytes = embedded_ui_asset(index_js_rel).unwrap();
    assert!(
        index_js_bytes.len() < 500_000,
        "embedded main entry chunk must be <500 kB, got {} bytes",
        index_js_bytes.len()
    );

    let dir = tempdir().unwrap();
    let repo = dir.path().join("isolated_repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join("src/main.rs"), "fn boot() -> i32 { 1 }\n").unwrap();
    let db_path = repo.join(".codegraph/graph.db");
    {
        let mut store = GraphStore::open(&db_path).unwrap();
        index_repository(&repo, &mut store, false).unwrap();
    }

    // ui_dist_dir = None -> must serve directly from compiled-in embedded bytes
    let handle = spawn_ephemeral_server(ServerConfig {
        repo_root: repo,
        db_path,
        ui_dist_dir: None,
        watch_interval_ms: 2000,
    })
    .unwrap();

    let (st_root, _, body_root) = http_call(handle.addr, "GET", "/", None);
    assert_eq!(st_root, 200);
    assert!(body_root["raw"]
        .as_str()
        .unwrap_or("")
        .contains("CodeGraph Explorer"));

    // Verify embedded ELK classic Web Worker serves with strict MIME + immutable cache
    let mut ws = TcpStream::connect(handle.addr).unwrap();
    ws.write_all(
        format!("GET /{worker_rel} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .as_bytes(),
    )
    .unwrap();
    let mut head_buf = vec![0u8; 512];
    let n = ws.read(&mut head_buf).unwrap();
    let head = String::from_utf8_lossy(&head_buf[..n]);
    assert!(head.starts_with("HTTP/1.1 200 OK"), "head={head}");
    assert!(head.contains("Content-Type: application/javascript; charset=utf-8"));
    assert!(head.contains("Cache-Control: public, max-age=31536000, immutable"));

    let (st_missing, _, _) = http_call(handle.addr, "GET", "/assets/does-not-exist.js", None);
    assert_eq!(st_missing, 404);

    let (st_repos, _, repos_val) = http_call(handle.addr, "GET", "/api/repos", None);
    assert_eq!(st_repos, 200);
    assert!(repos_val["active_repo_id"].as_str().unwrap().len() == 16);

    handle.shutdown();
}

#[test]
fn phase_d1_multi_repo_same_device_isolation_roots_and_central_store() {
    let dir = tempdir().unwrap();
    let cg_home = dir.path().join("cg_home");

    // Two distinct repos on the same device sharing the exact same folder name (`api`)
    let work_api = dir.path().join("work/api");
    let personal_api = dir.path().join("personal/api");
    std::fs::create_dir_all(work_api.join("src")).unwrap();
    std::fs::create_dir_all(personal_api.join("src")).unwrap();

    std::fs::write(
        work_api.join("src/billing.ts"),
        "export function billingCharge(cents: number) { return cents > 0; }\n",
    )
    .unwrap();
    std::fs::write(
        personal_api.join("src/recipes.ts"),
        "export function recipeSearch(term: string) { return term.length > 0; }\n",
    )
    .unwrap();

    // Initialize git in work/api to verify `.git/info/exclude` keeps `git status` clean
    run_git(&work_api, &["init"]);
    run_git(&work_api, &["config", "user.email", "143581456+y-wenbin@users.noreply.github.com"]);
    run_git(&work_api, &["config", "user.name", "y-wenbin"]);
    run_git(&work_api, &["add", "."]);
    run_git(&work_api, &["commit", "-m", "initial billing api"]);

    let work_id = compute_repo_id(&work_api.canonicalize().unwrap());
    let personal_id = compute_repo_id(&personal_api.canonicalize().unwrap());
    assert_ne!(
        work_id, personal_id,
        "two repos named `api` in different directories MUST have distinct repo_ids"
    );

    // One global McpSession serves both repos without mixing them up
    let mut session = McpSession::new(
        work_api.clone(),
        false,
        StorageMode::Local,
        cg_home.clone(),
        None,
    );

    // First query on unindexed work/api auto-bootstraps DB and keeps git status clean
    let resp1 = session
        .handle_request(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "locate", "arguments": { "query": "billingCharge" } }
        }))
        .unwrap();
    let sc1 = &resp1["result"]["structuredContent"];
    assert_eq!(sc1["repo_context"]["repo_id"], work_id);
    assert!(!sc1["data"].as_array().unwrap().is_empty());
    let git_status = run_git(&work_api, &["status", "--porcelain"]);
    assert!(
        git_status.trim().is_empty(),
        "auto-bootstrapping .codegraph/graph.db must NOT dirty git status: `{git_status}`"
    );

    // Query personal/api via per-call `repo` override inside the same MCP session
    let resp2 = session
        .handle_request(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "locate",
                "arguments": {
                    "query": "recipeSearch",
                    "repo": personal_api.to_string_lossy()
                }
            }
        }))
        .unwrap();
    let sc2 = &resp2["result"]["structuredContent"];
    assert_eq!(sc2["repo_context"]["repo_id"], personal_id);
    assert!(!sc2["data"].as_array().unwrap().is_empty());

    // `billingCharge` must not exist in personal/api
    let cross = session
        .handle_request(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "locate",
                "arguments": { "query": "billingCharge", "repo": personal_id }
            }
        }))
        .unwrap();
    assert!(cross["result"]["structuredContent"]["data"]
        .as_array()
        .unwrap()
        .is_empty());

    // Switch active root dynamically via `roots/set` using file:// URI
    let canon_personal = personal_api
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    let clean_personal = canon_personal.strip_prefix("//?/").unwrap_or(&canon_personal);
    let personal_uri = if clean_personal.starts_with('/') {
        format!("file://{clean_personal}")
    } else {
        format!("file:///{clean_personal}")
    };
    let sw = session
        .handle_request(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "roots/set",
            "params": { "roots": [{ "uri": personal_uri }] }
        }))
        .unwrap();
    assert_eq!(sw["result"]["active_repo_id"], personal_id);

    // Now default `locate` (no `repo` arg) automatically targets personal/api
    let resp_after_switch = session
        .handle_request(&json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": { "name": "locate", "arguments": { "query": "recipeSearch" } }
        }))
        .unwrap();
    assert_eq!(
        resp_after_switch["result"]["structuredContent"]["repo_context"]["repo_id"],
        personal_id
    );
    assert!(!resp_after_switch["result"]["structuredContent"]["data"]
        .as_array()
        .unwrap()
        .is_empty());

    // `list_repos` lists both distinct repos on the device
    let listed = session
        .handle_request(&json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": { "name": "list_repos", "arguments": {} }
        }))
        .unwrap();
    let reg_repos = listed["result"]["structuredContent"]["data"]["registered_repos"]
        .as_array()
        .unwrap();
    assert_eq!(reg_repos.len(), 2);

    // Central storage mode writes zero files inside the repository directory
    let clean_repo = dir.path().join("clean_central");
    std::fs::create_dir_all(clean_repo.join("src")).unwrap();
    std::fs::write(clean_repo.join("src/lib.rs"), "pub fn pure_fn() -> u32 { 7 }\n").unwrap();
    let central_ident = build_repo_identity(&RepoRoot::locate(&clean_repo).unwrap(), None, StorageMode::Central, &cg_home);
    assert!(central_ident.db_path.starts_with(&cg_home));
    {
        let mut central_session = McpSession::new(
            clean_repo.clone(),
            false,
            StorageMode::Central,
            cg_home.clone(),
            None,
        );
        let r = central_session
            .handle_request(&json!({
                "jsonrpc": "2.0",
                "id": 7,
                "method": "tools/call",
                "params": { "name": "locate", "arguments": { "query": "pure_fn" } }
            }))
            .unwrap();
        assert!(!r["result"]["structuredContent"]["data"]
            .as_array()
            .unwrap()
            .is_empty());
    }
    assert!(
        !clean_repo.join(".codegraph").exists(),
        "central storage mode must not create .codegraph inside the repo"
    );

    // Prune removes deleted directories from device registry cleanly
    std::fs::remove_dir_all(&clean_repo).unwrap();
    assert_eq!(prune_missing_repos(&cg_home).unwrap(), 1);
    assert_eq!(list_registered_repos(&cg_home).len(), 2);
}

#[test]
fn phase_d1_streamable_http_mcp_prompts_resources_and_readonly() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("http_mcp_repo");
    let cg_home = dir.path().join("cg_home");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(
        repo.join("src/auth.ts"),
        "export function verifyToken(tok: string) { return tok.length > 8; }\n",
    )
    .unwrap();

    let session = McpSession::new(repo, true, StorageMode::Local, cg_home, None);
    let handle = spawn_ephemeral_mcp_http_server(session).unwrap();

    let (st_h, _, health) = http_call(handle.addr, "GET", "/mcp/health", None);
    assert_eq!(st_h, 200);
    assert_eq!(health["status"], "ok");
    assert_eq!(health["read_only"], true);

    let (st_p, _, prompts) = http_call(
        handle.addr,
        "POST",
        "/mcp",
        Some(&json!({"jsonrpc":"2.0","id":1,"method":"prompts/list"}).to_string()),
    );
    assert_eq!(st_p, 200);
    assert_eq!(prompts["result"]["prompts"].as_array().unwrap().len(), 4);

    let (st_r, _, resources) = http_call(
        handle.addr,
        "POST",
        "/mcp",
        Some(&json!({"jsonrpc":"2.0","id":2,"method":"resources/list"}).to_string()),
    );
    assert_eq!(st_r, 200);
    assert_eq!(resources["result"]["resources"].as_array().unwrap().len(), 4);

    let (st_loc, _, loc) = http_call(
        handle.addr,
        "POST",
        "/mcp",
        Some(
            &json!({
                "jsonrpc":"2.0","id":3,"method":"tools/call",
                "params":{"name":"locate","arguments":{"query":"verifyToken"}}
            })
            .to_string(),
        ),
    );
    assert_eq!(st_loc, 200);
    assert!(!loc["result"]["structuredContent"]["data"]
        .as_array()
        .unwrap()
        .is_empty());

    // Read-only mode must reject `annotate`
    let (st_ann, _, ann) = http_call(
        handle.addr,
        "POST",
        "/mcp",
        Some(
            &json!({
                "jsonrpc":"2.0","id":4,"method":"tools/call",
                "params":{"name":"annotate","arguments":{"target_id":"x","body":"blocked"}}
            })
            .to_string(),
        ),
    );
    assert_eq!(st_ann, 200);
    assert_eq!(ann["result"]["isError"], true);

    handle.shutdown();
}

#[test]
fn phase_d2_all_harness_manifests_and_antigravity_schema_valid() {
    let root = workspace_root();

    // Claude Code manifests
    let cc_plugin: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join(".claude-plugin/plugin.json")).unwrap())
            .unwrap();
    assert_eq!(cc_plugin["name"], "codegraph");
    assert_eq!(cc_plugin["author"]["name"], "y-wenbin");

    let cc_mkt: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join(".claude-plugin/marketplace.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(cc_mkt["owner"]["name"], "y-wenbin");

    let mcp_root: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join(".mcp.json")).unwrap()).unwrap();
    assert_eq!(mcp_root["mcpServers"]["codegraph"]["command"], "npx");

    let hooks: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("hooks/hooks.json")).unwrap())
            .unwrap();
    assert!(hooks["hooks"]["SessionStart"].is_array());

    // Google Antigravity strict plugin.json schema
    let agy_dir = root.join("plugins/antigravity");
    let agy: Value =
        serde_json::from_str(&std::fs::read_to_string(agy_dir.join("plugin.json")).unwrap())
            .unwrap();
    let allowed: HashSet<&str> = [
        "name",
        "displayName",
        "version",
        "description",
        "author",
        "homepage",
        "repository",
        "logo",
        "suggestedPrompts",
        "disabled",
    ]
    .into_iter()
    .collect();
    for key in agy.as_object().unwrap().keys() {
        assert!(
            allowed.contains(key.as_str()),
            "plugins/antigravity/plugin.json contains disallowed top-level key `{key}`"
        );
    }
    assert_eq!(agy["name"], "codegraph");
    assert!(agy["suggestedPrompts"].as_array().unwrap().len() <= 3);
    assert!(agy_dir.join(agy["logo"].as_str().unwrap()).is_file());
    assert!(agy_dir.join("mcp_config.json").is_file());
    assert!(agy_dir.join("hooks.json").is_file());
    assert!(agy_dir.join("rules/AGENTS.md").is_file());

    // Codex, OpenCode, Generic OSS, npm wrapper, and canonical skills
    let codex: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("plugins/codex/plugin.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(codex["name"], "codegraph");
    for file in [
        "plugins/codex/mcp.json",
        "plugins/codex/.mcp.json",
        "plugins/codex/.codex-plugin/plugin.json",
        ".agents/plugins/marketplace.json",
        ".cursor-plugin/marketplace.json",
        "plugins/cursor/.cursor-plugin/plugin.json",
        "plugins/cursor/README.md",
        "server.json",
    ] {
        assert!(root.join(file).is_file(), "missing {file}");
    }
    assert!(root.join("plugins/opencode/opencode.snippet.jsonc").is_file());
    assert!(root.join("plugins/cursor/mcp.json").is_file());
    assert!(root.join("plugins/cursor/rules/codegraph.mdc").is_file());
    assert!(root.join("plugins/deepseek-harness/mcp-stdio.json").is_file());
    assert!(root.join("plugins/deepseek-harness/mcp-http.json").is_file());
    assert!(root.join("plugins/deepseek-harness/rules/AGENTS.md").is_file());
    assert!(root.join("plugins/generic-oss/AGENTS.md").is_file());
    assert!(root.join("packages/npm-cli/package.json").is_file());
    for skill in ["codegraph-orient", "codegraph-safe-edit", "codegraph-product"] {
        assert!(root.join("skills").join(skill).join("SKILL.md").is_file());
        assert!(agy_dir.join("skills").join(skill).join("SKILL.md").is_file());
        assert!(root.join("plugins/cursor/skills").join(skill).join("SKILL.md").is_file());
        assert!(root.join("plugins/deepseek-harness/skills").join(skill).join("SKILL.md").is_file());
    }
}

#[test]
fn phase_d3_setup_all_harnesses_idempotent_and_doctor_ok() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    let repo = dir.path().join("my_project");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&repo).unwrap();

    // Pre-populate existing configs to verify non-destructive merging
    std::fs::write(
        repo.join(".mcp.json"),
        r#"{"mcpServers":{"existing":{"command":"foo","args":[]}}}"#,
    )
    .unwrap();
    std::fs::create_dir_all(home.join(".codex")).unwrap();
    std::fs::write(
        home.join(".codex/config.toml"),
        "[mcp_servers.other]\ncommand = \"uvx\"\nargs = [\"other\"]\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("opencode.json"),
        r#"{"mcp":{"servers":{"existing":{"type":"local","command":["bar"]}}}}"#,
    )
    .unwrap();

    // Run twice for idempotency across every supported harness
    for _ in 0..2 {
        run_setup(HarnessTarget::ClaudeCode, InstallScope::Project, &repo, Some(&home), "codegraph", false).unwrap();
        run_setup(HarnessTarget::ClaudeCode, InstallScope::Global, &repo, Some(&home), "codegraph", false).unwrap();
        run_setup(HarnessTarget::Antigravity, InstallScope::Global, &repo, Some(&home), "codegraph", false).unwrap();
        run_setup(HarnessTarget::Codex, InstallScope::Global, &repo, Some(&home), "codegraph", false).unwrap();
        run_setup(HarnessTarget::OpenCode, InstallScope::Project, &repo, Some(&home), "codegraph", false).unwrap();
        run_setup(HarnessTarget::Cursor, InstallScope::Project, &repo, Some(&home), "codegraph", false).unwrap();
        run_setup(HarnessTarget::VsCode, InstallScope::Global, &repo, Some(&home), "codegraph", false).unwrap();
        run_setup(HarnessTarget::DeepSeekHarness, InstallScope::Project, &repo, Some(&home), "codegraph", false).unwrap();
        run_setup(HarnessTarget::GenericMcp, InstallScope::Project, &repo, Some(&home), "codegraph", false).unwrap();
        run_setup(HarnessTarget::ShellAgent, InstallScope::Project, &repo, Some(&home), "codegraph", false).unwrap();
    }

    // Claude Code: project .mcp.json preserved existing + added codegraph; global writes ~/.claude.json
    let cc: Value = serde_json::from_str(&std::fs::read_to_string(repo.join(".mcp.json")).unwrap()).unwrap();
    assert!(cc["mcpServers"]["existing"].is_object());
    assert_eq!(cc["mcpServers"]["codegraph"]["command"], "codegraph");
    assert!(repo.join(".claude/skills/codegraph-orient/SKILL.md").is_file());
    let cc_global: Value = serde_json::from_str(&std::fs::read_to_string(home.join(".claude.json")).unwrap()).unwrap();
    assert_eq!(cc_global["mcpServers"]["codegraph"]["command"], "codegraph");
    assert!(!home.join(".claude/mcp.json").exists(), "global Claude Code setup must write ~/.claude.json, not ~/.claude/mcp.json");

    // Antigravity: installed plugin bundle, NEVER created/edited config.json
    let agy_dir = home.join(".gemini/config/plugins/codegraph");
    assert!(agy_dir.join("plugin.json").is_file());
    assert!(agy_dir.join("mcp_config.json").is_file());
    assert!(agy_dir.join("rules/AGENTS.md").is_file());
    assert!(agy_dir.join("assets/logo.svg").is_file());
    assert!(!home.join(".gemini/config/config.json").exists());

    // Codex TOML: preserved [mcp_servers.other] + exactly 1 [mcp_servers.codegraph]
    let toml = std::fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(toml.contains("[mcp_servers.other]"));
    assert_eq!(toml.matches("[mcp_servers.codegraph]").count(), 1);

    // OpenCode: preserved existing + added codegraph
    let oc: Value = serde_json::from_str(&std::fs::read_to_string(repo.join("opencode.json")).unwrap()).unwrap();
    assert!(oc["mcp"]["servers"]["existing"].is_object());
    assert_eq!(oc["mcp"]["servers"]["codegraph"]["type"], "local");

    // Cursor: mcp.json + alwaysApply .mdc rule + skills
    assert!(repo.join(".cursor/mcp.json").is_file());
    assert!(repo.join(".cursor/rules/codegraph.mdc").is_file());
    assert!(repo.join(".cursor/skills/codegraph-orient/SKILL.md").is_file());

    // VS Code / Copilot: portable user config + skills
    let copilot: Value = serde_json::from_str(&std::fs::read_to_string(home.join(".copilot/mcp-config.json")).unwrap()).unwrap();
    assert_eq!(copilot["mcpServers"]["codegraph"]["type"], "stdio");
    assert!(home.join(".copilot/skills/codegraph-orient/SKILL.md").is_file());

    // DeepSeek harness: mcp.json + rules/AGENTS.md + skills
    assert!(repo.join(".deepseek/mcp.json").is_file());
    assert!(repo.join(".deepseek/rules/AGENTS.md").is_file());
    assert!(repo.join(".deepseek/skills/codegraph-orient/SKILL.md").is_file());

    // Shell agent: idempotent AGENTS.md block appears exactly once
    let agents = std::fs::read_to_string(repo.join("AGENTS.md")).unwrap();
    assert_eq!(agents.matches("<!-- codegraph:start -->").count(), 1);

    // Doctor check passes
    let cg_home = dir.path().join("cg_home");
    let doc = run_doctor(&repo, Some(&home), &cg_home).unwrap();
    assert_eq!(doc.status, "ok");
    assert!(doc.sqlite_wal_fts5_ok);
    assert!(doc.embedded_ui_available);
}

#[test]
fn setup_leaves_commented_configs_alone_and_still_configures_the_rest() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join(".cursor")).unwrap();
    std::fs::create_dir_all(home.join(".codex")).unwrap();
    let mine = "{\n  // work\n  \"mcpServers\": {\"github\": {\"command\": \"gh\"}}\n}\n";
    std::fs::write(home.join(".cursor/mcp.json"), mine).unwrap();

    let rep = run_setup(HarnessTarget::Auto, InstallScope::Global, dir.path(), Some(&home), "codegraph", false).unwrap();

    assert_eq!(std::fs::read_to_string(home.join(".cursor/mcp.json")).unwrap(), mine);
    let unfinished = rep.unfinished();
    assert_eq!(unfinished.len(), 1);
    assert!(unfinished[0].note.contains(r#""mcpServers""#), "the note says what to paste");
    assert!(home.join(".codex/config.toml").is_file());
}

#[test]
fn phase_d4_scale_codegraphignore_minified_guard_and_repo_trust() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("scale_repo");
    let cg_home = dir.path().join("cg_home");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::create_dir_all(repo.join("generated")).unwrap();

    // Security trust allowlist check
    assert!(!is_repo_trusted(&repo, &cg_home));
    trust_repo(&repo, &cg_home).unwrap();
    assert!(is_repo_trusted(&repo, &cg_home));
    assert!(untrust_repo(&repo, &cg_home).unwrap());
    assert!(!is_repo_trusted(&repo, &cg_home));

    // `.codegraphignore`, minified bundle skip, and >1 MiB file size guard
    std::fs::write(repo.join(".codegraphignore"), "generated/\n").unwrap();
    std::fs::write(repo.join("generated/auto.ts"), "export function skippedGen() {}\n").unwrap();
    std::fs::write(repo.join("src/vendor.min.js"), "function minifiedBlob(){}\n").unwrap();
    let huge = format!("// {}\nexport function hugeFile() {{}}\n", "x".repeat(1_100_000));
    std::fs::write(repo.join("src/huge.ts"), huge).unwrap();

    // Generate 220 real TypeScript modules (>200 triggers targeted large-repo incremental sync)
    for i in 0..220 {
        std::fs::write(
            repo.join(format!("src/mod_{i}.ts")),
            format!("export function handler_{i}(v: number) {{ return v + {i}; }}\n"),
        )
        .unwrap();
    }

    let discovered = discover_source_files(&repo);
    assert_eq!(
        discovered.len(),
        220,
        "generated/, vendor.min.js, and >1MB huge.ts must all be skipped"
    );

    let mut store = GraphStore::open(&repo.join(".codegraph/graph.db")).unwrap();
    let rep_init = index_repository(&repo, &mut store, false).unwrap();
    assert_eq!(rep_init.files_indexed, 220);

    // Edit 1 file and verify targeted incremental sync is fast (<500ms)
    std::fs::write(
        repo.join("src/mod_5.ts"),
        "import { handler_4 } from './mod_4';\nexport function handler_5_v2(v: number) { return handler_4(v) + 5; }\n",
    )
    .unwrap();
    let t0 = Instant::now();
    let rep_inc = sync_dirty_files(&repo, &mut store).unwrap();
    let inc_ms = t0.elapsed().as_millis();
    assert_eq!(rep_inc.files_indexed, 1);
    assert!(
        inc_ms < 500,
        "single-file incremental sync on 220-file repo should be <500ms, took {inc_ms}ms"
    );
    assert!(!store.locate("handler_5_v2", None, 5).unwrap().is_empty());
    let old_hits = store.locate("handler_5", None, 20).unwrap();
    assert!(
        !old_hits.iter().any(|h| h.node.name == "handler_5"),
        "stale symbol handler_5 should be removed after incremental sync"
    );
}

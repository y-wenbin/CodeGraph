//! Which project a command or a client works on, where its graph is stored, and what the device remembers.

use crate::support::*;
use cartographer_cli::mcp::McpSession;
use cartographer_cli::security::{is_repo_trusted, trust_repo, untrust_repo};
use cartographer_cli::workspace::{
    build_repo_identity, compute_repo_id, ensure_git_info_exclude, find_repo_root, is_too_broad_to_index, list_registered_repos, open_repo,
    prune_missing_repos, RepoRoot, StorageMode,
};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tempfile::tempdir;

fn tool_error(response: &Value) -> String {
    answer(response).unwrap_err()
}

// ---- One resolver for every entry point

#[test]
fn every_entry_point_uses_the_enclosing_repo() {
    type EntryPoint = dyn Fn(&Device, &Path);
    let entry_points: [&EntryPoint; 6] = [
        &|d, web| drop(d.run(web, &["index"])),
        &|d, web| drop(d.run(&d.path("home"), &["--repo", web.to_str().unwrap(), "index"])),
        &|d, web| drop(d.command(web, &["index"]).env("CARTOGRAPHER_REPO", web).output()),
        &|d, web| drop(d.mcp(web, &[], &[capabilities(None)])),
        &|d, web| drop(d.mcp(&d.path("home"), &[], &[capabilities(web.to_str())])),
        &|d, web| {
            let mut hook = d.command(web, &["hook", "session-start"]).stdin(Stdio::piped()).spawn().unwrap();
            hook.stdin.take().unwrap().write_all(json!({"cwd": web}).to_string().as_bytes()).unwrap();
            hook.wait().unwrap();
        },
    ];
    for (i, open) in entry_points.iter().enumerate() {
        let device = Device::new();
        let web = device.path("mono/packages/web");
        write(&web, "a.ts", "export function a() {}\n");
        git(&device.path("mono"), &["init", "-q"]);
        open(&device, &web);
        assert_eq!(device.databases(), ["mono/.cartographer/graph.db"], "entry point {i}");
    }
}

#[test]
fn a_leftover_database_does_not_split_a_repo_but_settings_do() {
    let dir = tempdir().unwrap();
    let mono = dir.path().canonicalize().unwrap().join("mono");
    let web = mono.join("packages/web");
    write(&web, ".cartographer/graph.db", "");
    write(&web, "src/a.ts", "");
    git(&mono, &["init", "-q"]);
    assert_eq!(find_repo_root(&web.join("src")), mono);
    write(&web, ".cartographer/config.yaml", "index: {}\n");
    assert_eq!(find_repo_root(&web.join("src")), web);
    assert!(is_too_broad_to_index(Path::new("/")));
}

#[test]
fn a_home_folder_in_git_does_not_swallow_the_folders_below_it() {
    let device = Device::new();
    let downloads = device.path("home/Downloads");
    write(&device.path("home"), "secret.ts", "export function secret() {}\n");
    write(&downloads, "x.ts", "export function x() {}\n");
    git(&device.path("home"), &["init", "-q"]);
    let answers = device.mcp(&downloads, &[], &[capabilities(None), capabilities(device.path("home").to_str())]);
    assert_eq!(answered_for(&answers[0]), downloads);
    tool_error(&answers[1]);
    assert_eq!(device.databases(), ["home/Downloads/.cartographer/graph.db"]);
}

#[test]
fn an_explicit_repo_outranks_the_environment() {
    let device = Device::new();
    let [a, b] = ["a", "b"].map(|name| device.project(name));
    let run = |args: &[&str]| device.command(&a, args).env("CARTOGRAPHER_REPO", &b).output().unwrap();
    run(&["--repo", ".", "index"]);
    assert_eq!(device.databases(), ["a/.cartographer/graph.db"]);
    run(&["index"]);
    assert_eq!(device.databases(), ["a/.cartographer/graph.db", "b/.cartographer/graph.db"]);
}

/// Not even with settings in `~/.cartographer`, which is where the device keeps its own files
#[test]
fn a_folder_outside_any_repo_does_not_resolve_to_the_home_folder() {
    let device = Device::new();
    let project = device.project("home/notes/demo");
    fs::create_dir_all(device.home()).unwrap();
    let index = || device.command(&project, &["index"]).env_remove("CARTOGRAPHER_HOME").output().unwrap();
    assert!(index().status.success());
    assert_eq!(device.databases(), ["home/notes/demo/.cartographer/graph.db"]);

    fs::create_dir_all(device.path("home/notes/.git")).unwrap();
    assert!(index().status.success());
    assert_eq!(device.databases(), ["home/notes/.cartographer/graph.db", "home/notes/demo/.cartographer/graph.db"]);
}

#[test]
fn a_session_in_a_subfolder_answers_for_the_whole_repo() {
    let device = Device::new();
    let mono = device.path("mono");
    write(&mono, "packages/shared/math.ts", "export function sharedAdd(a: number, b: number) { return a + b; }\n");
    write(&mono, "apps/web/page.ts", "import { sharedAdd } from '../../packages/shared/math';\nexport function render() { return sharedAdd(1, 2); }\n");
    git(&mono, &["init", "-q"]);
    commit(&mono, "start");

    let web = mono.join("apps/web");
    let mut session = device.session(&web);
    session.handle_jsonrpc_request(&roots_set(&[&web]));
    let hits = answer(&call(&mut session, "locate", json!({ "query": "sharedAdd" }))).unwrap()["data"].take();
    assert!(listed(&hits).iter().any(|h| h["file"] == "packages/shared/math.ts"), "{hits}");
    assert!(!web.join(".cartographer").exists());
    assert_eq!(git(&mono, &["status", "--porcelain"]), "");
}

#[test]
fn an_index_leaves_the_status_of_a_worktree_clean() {
    let device = Device::new();
    let (main, worktree) = (device.project("main"), device.path("feature"));
    git(&main, &["init", "-q"]);
    commit(&main, "start");
    git(&main, &["worktree", "add", "-q", worktree.to_str().unwrap(), "-b", "feature"]);
    call(&mut device.session(&worktree), "locate", json!({ "query": "x" }));
    assert_eq!(device.databases(), ["feature/.cartographer/graph.db"]);
    assert_eq!(git(&worktree, &["status", "--porcelain"]), "");
}

// ---- Folders that are no project

#[test]
fn rejected_folders_are_left_untouched() {
    let device = Device::new();
    let home = device.path("home");
    let repo = device.path("repo");
    write(&home, "notes/a.ts", "export function a() {}\n");
    write(&repo, "a.ts", "export function a() {}\n");
    git(&repo, &["init", "-q"]);

    assert!(!device.run(&home, &["index"]).status.success());
    assert!(!device.run(&repo, &["--repo", home.to_str().unwrap(), "index"]).status.success());
    let above_home = device.path("");
    let missing = device.path("typo/deep");
    for wrong in [home.to_str(), above_home.to_str(), missing.to_str(), Some("/"), Some("no-such-project")] {
        for mode in [&[][..], &["--read-only"][..]] {
            let answers = device.mcp(&repo, mode, &[capabilities(wrong)]);
            tool_error(&answers[0]);
        }
    }
    assert_eq!(device.databases(), Vec::<String>::new());
    assert!(!device.path("typo").exists() && !repo.join("no-such-project").exists());
}

#[test]
fn deleted_projects_are_neither_recreated_nor_ambiguous() {
    let device = Device::new();
    let home = device.home();
    let (kept, deleted) = (device.path("work/api"), device.path("old/api"));
    for repo in [&kept, &deleted] {
        write(repo, "a.ts", "export function a() {}\n");
        let root = RepoRoot::locate(repo).unwrap();
        open_repo(&build_repo_identity(&root, None, StorageMode::Local, &home), &home).unwrap();
    }
    let elsewhere = device.path("home");
    let error = RepoRoot::from_reference("api", &elsewhere, &home).unwrap_err().to_string();
    assert!(error.contains("ambiguous"), "{error}");

    fs::remove_dir_all(&deleted).unwrap();
    assert_eq!(RepoRoot::from_reference("api", &elsewhere, &home).unwrap().as_path(), kept);
    fs::remove_dir_all(&kept).unwrap();
    assert!(RepoRoot::from_reference("api", &elsewhere, &home).is_err());
    assert!(!kept.exists());
}

#[test]
fn a_wrong_default_repo_does_not_stop_the_server() {
    let device = Device::new();
    let repo = device.project("repo");
    let missing = device.path("missing");
    let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
    let messages = [ping, capabilities(None), roots_set(&[&repo]), capabilities(None)];
    for wrong in [missing.to_str().unwrap(), device.path("home").to_str().unwrap()] {
        let answers = device.mcp(&repo, &["--repo", wrong], &messages);
        assert_eq!(answers[0]["result"], json!({}));
        tool_error(&answers[1]);
        assert_eq!(answered_for(&answers[3]), repo);
    }
}

// ---- Several projects in one session

/// Two projects of one name, `api`
fn two_apis(device: &Device) -> [PathBuf; 2] {
    let [work, personal] = ["work/api", "personal/api"].map(|name| device.path(name));
    write(&work, "src/billing.ts", "export function billingCharge(cents: number) { return cents > 0; }\n");
    write(&personal, "src/recipes.ts", "export function recipeSearch(term: string) { return term.length > 0; }\n");
    [work, personal]
}

#[test]
fn projects_of_one_name_are_kept_apart() {
    let device = Device::new();
    let [work, personal] = two_apis(&device);
    git(&work, &["init", "-q"]);
    commit(&work, "start");
    let [work_id, personal_id] = [&work, &personal].map(|root| compute_repo_id(root));
    assert_ne!(work_id, personal_id);

    let mut session = device.session(&work);
    let mut locate = |name: &str, repo: Option<&str>| {
        let mut arguments = json!({ "query": name });
        if let Some(repo) = repo {
            arguments["repo"] = json!(repo);
        }
        let answer = answer(&call(&mut session, "locate", arguments)).unwrap();
        (answer["repo_context"]["repo_id"].as_str().unwrap().to_string(), answer["data"].as_array().unwrap().len())
    };
    assert_eq!(locate("billingCharge", None), (work_id.clone(), 1));
    assert_eq!(git(&work, &["status", "--porcelain"]), "", "the first index leaves no trace in git");
    assert_eq!(locate("recipeSearch", personal.to_str()), (personal_id.clone(), 1));
    assert_eq!(locate("billingCharge", Some(&personal_id)), (personal_id.clone(), 0));

    let switched = session.handle_jsonrpc_request(&roots_set(&[&personal])).unwrap();
    assert_eq!(switched["result"]["active_repo_id"], personal_id);
    let found = answer(&call(&mut session, "locate", json!({ "query": "recipeSearch" }))).unwrap();
    assert_eq!((&found["repo_context"]["repo_id"], found["data"].as_array().unwrap().len()), (&json!(personal_id), 1));
    let listed = answer(&call(&mut session, "list_repos", json!({}))).unwrap();
    assert_eq!(listed["data"]["registered_repos"].as_array().unwrap().len(), 2);
}

#[test]
fn a_name_that_two_projects_have_is_ambiguous() {
    let device = Device::new();
    let [work, personal] = two_apis(&device);
    let mut session = device.session(&work);
    for repo in [&work, &personal] {
        session.handle_jsonrpc_request(&capabilities(repo.to_str()));
    }
    let error = RepoRoot::from_reference("api", &device.project("other"), &device.home()).unwrap_err().to_string();
    assert!(error.contains("ambiguous repository name `api`"), "{error}");
}

#[test]
fn central_storage_writes_nothing_into_the_project() {
    let device = Device::new();
    let repo = device.project("repo");
    let identity = build_repo_identity(&RepoRoot::locate(&repo).unwrap(), None, StorageMode::Central, &device.home());
    assert!(identity.db_path.starts_with(device.home()));
    let mut session = McpSession::new(repo.clone(), false, StorageMode::Central, device.home(), None);
    let found = answer(&call(&mut session, "locate", json!({ "query": "x" }))).unwrap();
    assert!(!found["data"].as_array().unwrap().is_empty());
    assert!(!repo.join(".cartographer").exists());
}

#[test]
fn later_messages_do_not_outrank_the_clients_roots() {
    let device = Device::new();
    let [a, b, c] = ["a", "b", "c"].map(|name| device.project(name));
    let answered = |messages: &[Value]| {
        let answers = device.mcp(&c, &[], messages);
        answered_for(answers.last().unwrap())
    };
    assert_eq!(answered(&[capabilities(None)]), c);
    assert_eq!(answered(&[message("initialize", json!({"rootUri": uri(&b)})), capabilities(None)]), b);
    let late = [roots_set(&[&a]), message("initialize", json!({"rootUri": uri(&b)})), capabilities(None)];
    assert_eq!(answered(&late), a);
    assert_eq!(answered(&[roots_set(&[&device.path("home"), &a]), capabilities(None)]), a);

    let wrong = device.mcp(&c, &[], &[roots_set(&[&device.path("missing")]), capabilities(None)]);
    assert_eq!(wrong[0]["error"]["code"], -32602);
    assert_eq!(answered_for(&wrong[1]), c);
}

#[test]
fn stdio_clients_are_asked_for_their_roots() {
    let device = Device::new();
    let (a, c) = (device.path("a"), device.path("c"));
    write(&a, "x.ts", "export function x() {}\n");
    write(&c, "x.ts", "export function x() {}\n");
    let answers = device.mcp(
        &c,
        &[],
        &[
            message("initialize", json!({"capabilities": {"roots": {"listChanged": true}}})),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": "cartographer-roots-1", "result": {"roots": [{"uri": uri(&a)}]}}),
            capabilities(None),
        ],
    );
    assert_eq!(answers.len(), 3);
    assert_eq!(answers[1]["method"], "roots/list");
    assert_eq!(answered_for(&answers[2]), a);

    let silent = [message("initialize", json!({})), json!({"jsonrpc": "2.0", "method": "notifications/initialized"})];
    assert_eq!(device.mcp(&c, &[], &silent).len(), 1, "a client without roots is not asked");
}

// ---- What the device remembers

#[test]
fn parallel_first_uses_are_all_registered() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    let repos: Vec<PathBuf> = (0..24).map(|i| dir.path().join(format!("repo{i}"))).collect();
    std::thread::scope(|scope| {
        for repo in &repos {
            write(repo, "a.ts", "export function a() {}\n");
            let home = &home;
            scope.spawn(move || {
                let root = RepoRoot::locate(repo).unwrap();
                let identity = build_repo_identity(&root, None, StorageMode::Local, home);
                open_repo(&identity, home).unwrap();
            });
        }
    });
    assert_eq!(list_registered_repos(&home).len(), repos.len());
}

#[test]
fn a_damaged_or_unreadable_registry_is_not_lost() {
    let device = Device::new();
    let home = device.home();
    let repo = device.project("repo");
    write(&home, "registry.json", r#"{"version":1,"repos":{"a":{"repo_id":"a","repo_root":"/x"}}}"#);
    device.run(&repo, &["index"]);
    assert_eq!(list_registered_repos(&home).len(), 2, "an entry with missing fields stays");

    write(&home, "registry.json", "{ damaged");
    device.run(&repo, &["index"]);
    assert_eq!(list_registered_repos(&home).len(), 1);
    assert_eq!(fs::read_to_string(home.join("registry.json.bak")).unwrap(), "{ damaged");
}

#[cfg(unix)]
#[test]
fn a_lock_file_of_another_user_is_enough() {
    use std::os::unix::fs::PermissionsExt;
    let device = Device::new();
    let home = device.home();
    write(&home, "registry.json.lock", "");
    fs::set_permissions(home.join("registry.json.lock"), fs::Permissions::from_mode(0o444)).unwrap();
    let repo = device.project("repo");
    assert!(device.run(&repo, &["index"]).status.success());
    assert_eq!(list_registered_repos(&home).len(), 1);
}

#[test]
fn the_git_exclude_file_keeps_its_content() {
    let dir = tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    let exclude = dir.path().join(".git/info/exclude");
    fs::write(&exclude, b"caf\xe9.txt").unwrap();
    assert!(ensure_git_info_exclude(dir.path()).unwrap());
    assert!(!ensure_git_info_exclude(dir.path()).unwrap());
    let content = fs::read(&exclude).unwrap();
    assert!(content.starts_with(b"caf\xe9.txt\n#"), "{}", String::from_utf8_lossy(&content));
}

#[test]
fn deleted_projects_are_pruned_from_the_registry() {
    let device = Device::new();
    let repos = ["a", "b", "c"].map(|name| device.project(name));
    for repo in &repos {
        call(&mut device.session(repo), "capabilities", json!({}));
    }
    fs::remove_dir_all(&repos[2]).unwrap();
    assert_eq!(prune_missing_repos(&device.home()).unwrap(), 1);
    assert_eq!(list_registered_repos(&device.home()).len(), 2);
}

#[test]
fn trust_in_a_project_is_given_and_taken_back() {
    let device = Device::new();
    let (repo, home) = (device.project("repo"), device.home());
    assert!(!is_repo_trusted(&repo, &home));
    trust_repo(&repo, &home).unwrap();
    assert!(is_repo_trusted(&repo, &home));
    assert!(untrust_repo(&repo, &home).unwrap());
    assert!(!is_repo_trusted(&repo, &home));
}

//! What was set up when the product was called CodeGraph goes on working, and `migrate` gives it the new name.

use crate::support::*;
use cartographer_graph::sync_annotations;
use cartographer_store::GraphStore;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};

const POINTER: &str =
    "[the-cartographer] This project still uses .codegraph. Run `the-cartographer migrate` to rename it to .cartographer.\n";
const NEXT: &str = "Commit the new names if git tracks these files. The graph brings the rest up to date with the next \
                    question, or with `the-cartographer index`.";

/// The demo product with its files in `folder`, indexed, with a ticket and a note on the cluster of `folder`
fn demo(device: &Device, folder: &str) -> PathBuf {
    let root = device.path("demo");
    copy_dir(&workspace_root().join("fixtures/product-demo"), &root);
    fs::rename(root.join(".cartographer"), root.join(".moving")).unwrap();
    fs::rename(root.join(".moving"), root.join(folder)).unwrap();
    git(&root, &["init", "-q"]);
    commit(&root, "start");
    ok(device, &root, &["index"]);
    ok(device, &root, &["sync-tickets", "--from-file", &format!("{folder}/lark_tickets.json"), "--provider", "lark_bitable"]);
    ok(device, &root, &["annotate", &format!("dom::{folder}"), "--body", "Owned by payments"]);
    // The ticket changes the clusters
    ok(device, &root, &["index"]);
    root
}

/// What a command prints, which must succeed
fn ok(device: &Device, root: &Path, args: &[&str]) -> String {
    let out = device.run(root, args);
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn migrate(device: &Device, root: &Path) -> Value {
    serde_json::from_str(&ok(device, root, &["migrate"])).unwrap()
}

fn nothing_to_migrate() -> Value {
    json!({ "migrated": false, "changed": [] })
}

/// What a command prints on stderr, which must fail
fn refused(device: &Device, root: &Path, args: &[&str]) -> String {
    let out = device.run(root, args);
    assert_eq!((out.status.code(), out.stdout.len()), (Some(1), 0), "{args:?}");
    String::from_utf8(out.stderr).unwrap()
}

/// Every stored value that does not say when, as text
fn stored(database: &Path) -> BTreeSet<String> {
    let store = GraphStore::open(database).unwrap();
    [
        "SELECT json_array('node', id, kind, name, qualified_name, file_path, start_line, end_line, signature, docstring, summary, content_hash, community_id, metrics_json) FROM nodes",
        "SELECT json_array('search', name, signature, docstring, summary, file_path) FROM nodes_fts",
        "SELECT json_array('edge', src_id, dst_id, kind, provenance, confidence) FROM edges",
        "SELECT json_array('cluster', id, name, parent_id, level, node_count) FROM communities",
        "SELECT json_array('note', target_id, kind, author, body) FROM annotations",
        "SELECT json_array('link', id, node_id, provider, external_id, title, status, url, metadata_json) FROM external_links",
        "SELECT json_array('file', path, lang, content_hash) FROM files",
    ]
    .iter()
    .flat_map(|sql| rows(&store, sql))
    .collect()
}

fn assert_stored(database: &Path, expected: &BTreeSet<String>) {
    let difference = difference(expected, &stored(database));
    assert!(difference.is_empty(), "{difference}");
    let stamps = rows(&GraphStore::open(database).unwrap(), "SELECT value FROM meta WHERE key LIKE 'enrichment_%'");
    let folder = database.parent().unwrap().file_name().unwrap().to_str().unwrap();
    assert!(stamps.iter().filter(|stamp| stamp.contains(".yaml")).all(|stamp| stamp.starts_with(folder)), "{stamps:?}");
}

fn under_the_new_name(values: &BTreeSet<String>) -> BTreeSet<String> {
    values.iter().map(|value| value.replace(".codegraph", ".cartographer")).collect()
}

fn exclude_file(root: &Path) -> PathBuf {
    root.join(".git/info/exclude")
}

fn registry(device: &Device) -> Value {
    serde_json::from_str::<Value>(&ok(device, &device.path(""), &["repos", "list"])).unwrap()["repos"][0].take()
}

#[test]
fn an_old_project_is_used_in_place_and_stores_what_it_always_did() {
    let (old_device, new_device) = (Device::new(), Device::new());
    let old = demo(&old_device, ".codegraph");
    let new = demo(&new_device, ".cartographer");

    assert_eq!(old_device.databases(), ["demo/.codegraph/graph.db"]);
    assert_eq!(new_device.databases(), ["demo/.cartographer/graph.db"]);
    let values = stored(&old.join(".codegraph/graph.db"));
    assert!(values.iter().any(|value| value.contains(".codegraph/tickets.lark_bitable")), "a ticket is stored in the folder in use");
    assert!(!values.iter().any(|value| value.contains(".cartographer")));
    assert_stored(&new.join(".cartographer/graph.db"), &under_the_new_name(&values));

    let exclude = fs::read_to_string(exclude_file(&old)).unwrap();
    assert!(exclude.contains("\n.codegraph/graph.db*\n") && !exclude.contains(".cartographer"));
    let doctor = ok(&old_device, &old, &["doctor"]);
    fs::write(old.join(".codegraph/product.yaml"), "[").unwrap();
    assert_ne!(ok(&old_device, &old, &["doctor"]), doctor, "problems of its files are reported");
}

#[test]
fn a_new_project_gets_the_new_folder_and_it_comes_first() {
    let device = Device::new();
    let new = device.project("new");
    ok(&device, &new, &["index"]);
    assert_eq!(device.databases(), ["new/.cartographer/graph.db"]);

    let both = device.project("both");
    let feature = |name: &str| format!("version: 1\nfeatures:\n  - {{ id: f, name: {name}, selectors: {{ symbols: [x] }} }}\n");
    write(&both, ".codegraph/product.yaml", feature("Old"));
    write(&both, ".cartographer/product.yaml", feature("New"));
    let product = ok(&device, &both, &["product"]);
    assert!(product.contains("New") && !product.contains("Old"), "{product}");
    assert!(both.join(".cartographer/graph.db").is_file() && !both.join(".codegraph/graph.db").exists());
}

#[test]
fn both_ignore_files_count() {
    let mut project = Project::new(&[
        ("a.ts", "export function a() {}\n"),
        ("b.ts", "export function b() {}\n"),
        ("c.ts", "export function c() {}\n"),
        (".codegraphignore", "a.ts\n"),
        (".cartographerignore", "b.ts\n"),
    ]);
    assert_eq!(rows(&project.store(), "SELECT path FROM files"), set(&["c.ts"]));
}

#[test]
fn an_old_home_folder_is_used_until_there_is_a_new_one() {
    let device = Device::new();
    let repo = device.project("repo");
    let home = |env: &[(&str, &Path)]| {
        let out = device.command(&repo, &["repos", "list"]).env_remove("CARTOGRAPHER_HOME").envs(env.iter().copied()).output().unwrap();
        let list: Value = serde_json::from_slice(&out.stdout).unwrap();
        PathBuf::from(list["cartographer_home"].as_str().unwrap())
    };
    let [old, new] = ["home/.codegraph", "home/.cartographer"].map(|folder| device.path(folder));
    assert_eq!(home(&[]), new);
    fs::create_dir(&old).unwrap();
    assert_eq!(home(&[]), old);
    fs::create_dir(&new).unwrap();
    assert_eq!(home(&[]), new);

    let [a, b] = ["a", "b"].map(|folder| device.path(folder));
    assert_eq!(home(&[("CODEGRAPH_HOME", &a)]), a);
    assert_eq!(home(&[("CODEGRAPH_HOME", &a), ("CARTOGRAPHER_HOME", &b)]), b);
    assert_eq!(home(&[("CODEGRAPH_HOME", &a), ("CARTOGRAPHER_HOME", Path::new(""))]), a, "an empty one is not set");
}

#[test]
fn old_variables_count_where_the_new_ones_are_not_set() {
    let device = Device::new();
    let [a, b] = ["a", "b"].map(|name| device.project(name));
    let indexed = |env: &[(&str, &str)]| {
        let out = device.command(&device.path(""), &["index"]).envs(env.iter().copied()).output().unwrap();
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        (PathBuf::from(report["repo_root"].as_str().unwrap()), report["storage_mode"].as_str().unwrap().to_string())
    };
    let (a_text, b_text) = (a.to_str().unwrap(), b.to_str().unwrap());
    let old = [("CODEGRAPH_REPO", a_text), ("CODEGRAPH_STORAGE", "central")];
    assert_eq!(indexed(&old), (a.clone(), "central".to_string()));
    let new = [("CARTOGRAPHER_REPO", b_text), ("CARTOGRAPHER_STORAGE", "local")];
    assert_eq!(indexed(&[old, new].concat()), (b.clone(), "local".to_string()));
}

#[test]
fn migrate_renames_a_project_and_says_what_it_did() {
    let device = Device::new();
    let root = demo(&device, ".codegraph");
    let values = stored(&root.join(".codegraph/graph.db"));
    write(&root, ".codegraphignore", "dist/\n");
    write(&root, ".gitignore", "node_modules/\n.codegraph/graph.db*\n# .codegraph is ours\n");
    let excluded = fs::read_to_string(exclude_file(&root)).unwrap();
    fs::write(exclude_file(&root), format!("{excluded}\n# mine\n.codegraph/graph.db*\n.codegraph-notes\n")).unwrap();

    // From a folder inside the project
    let report = migrate(&device, &root.join("web"));
    let place = root.display();
    let changed = [
        &format!("Renamed .codegraph to .cartographer in {place}."),
        &format!("Renamed .codegraphignore to .cartographerignore in {place}."),
        "Updated .gitignore.",
        "Updated .git/info/exclude.",
        "Rewrote 4 stored paths in the graph.",
        "Updated the list of projects.",
    ];
    assert_eq!(report, json!({ "migrated": true, "changed": changed, "next": NEXT }));
    assert!(!root.join(".codegraph").exists() && !root.join(".codegraphignore").exists());
    assert_eq!(fs::read_to_string(root.join(".gitignore")).unwrap(), "node_modules/\n.cartographer/graph.db*\n# .codegraph is ours\n");
    let excluded = fs::read_to_string(exclude_file(&root)).unwrap();
    assert!(excluded.ends_with("\n# mine\n.codegraph/graph.db*\n.codegraph-notes\n# The Cartographer local SQLite WAL database\n.cartographer/graph.db*\n"), "{excluded}");
    assert_eq!(excluded.matches("\n.codegraph/graph.db*\n").count(), 1, "only the line of somebody else is left: {excluded}");
    let database = root.join(".cartographer").join("graph.db");
    assert_eq!(registry(&device)["db_path"], database.to_str().unwrap());

    assert_eq!(migrate(&device, &root), nothing_to_migrate());
    assert_eq!(ok(&device, &root, &["migrate", "--compact"]), "{\"migrated\":false,\"changed\":[]}\n");
    let out = device.run(&root, &["arch"]);
    assert!(out.status.success() && out.stderr.is_empty());
    assert_stored(&database, &under_the_new_name(&values));
}

#[test]
fn migrate_refuses_when_both_folders_exist() {
    let device = Device::new();
    let root = device.project("repo");
    for (old, new) in [(".codegraph/config.yaml", ".cartographer/config.yaml"), (".codegraphignore", ".cartographerignore")] {
        for folder in [".codegraph", ".cartographer"] {
            let _ = fs::remove_dir_all(root.join(folder));
        }
        write(&root, old, "");
        write(&root, new, "");
        write(&root, ".gitignore", ".codegraph/\n");
        let [old, new] = [old, new].map(|path| path.split('/').next().unwrap());
        let expected = format!(
            "Error: {} has both {old} and {new}. Nothing was changed. Move what you still need from {old} to {new}, \
             delete {old}, and run this again.\n",
            root.display()
        );
        assert_eq!(refused(&device, &root, &["migrate"]), expected);
        assert!(root.join(old).exists() && root.join(new).exists());
        assert_eq!(fs::read_to_string(root.join(".gitignore")).unwrap(), ".codegraph/\n");
    }
}

#[test]
fn a_second_migrate_finishes_an_interrupted_one() {
    let device = Device::new();
    let root = demo(&device, ".codegraph");
    let values = stored(&root.join(".codegraph/graph.db"));
    // Where the first one stopped
    fs::rename(root.join(".codegraph"), root.join(".cartographer")).unwrap();

    let changed = ["Updated .git/info/exclude.", "Rewrote 4 stored paths in the graph.", "Updated the list of projects."];
    assert_eq!(migrate(&device, &root), json!({ "migrated": true, "changed": changed, "next": NEXT }));
    ok(&device, &root, &["index"]);
    assert_stored(&root.join(".cartographer/graph.db"), &under_the_new_name(&values));
}

#[test]
fn a_folder_that_was_renamed_by_hand_is_right_after_the_next_index() {
    let device = Device::new();
    let root = demo(&device, ".codegraph");
    let values = stored(&root.join(".codegraph/graph.db"));
    fs::rename(root.join(".codegraph"), root.join(".cartographer")).unwrap();
    ok(&device, &root, &["index"]);
    let database = root.join(".cartographer").join("graph.db");
    assert_stored(&database, &under_the_new_name(&values));
    assert_eq!(registry(&device)["db_path"], database.to_str().unwrap());

    // And back again
    fs::rename(root.join(".cartographer"), root.join(".codegraph")).unwrap();
    ok(&device, &root, &["index"]);
    assert_stored(&root.join(".codegraph/graph.db"), &values);
}

#[test]
fn notes_about_project_files_survive_a_rename() {
    let mut project = Project::fixture("product-demo");
    fs::rename(project.root.join(".cartographer"), project.root.join(".codegraph")).unwrap();
    project.git(&["init", "-q"]);
    let commit = project.commit("start");
    let file = ".codegraph/product.yaml";
    let concept = json!({ "name": "Flags", "summary": "Every feature has one.", "source_file": file, "line": 8, "verified_commit": commit });
    project.ask("upsert_concept", concept).unwrap();
    let link = json!({ "src_id": "function::web/CheckoutPage.tsx::handlePay", "dst_id": "table::orders", "why": "One order", "source_file": file, "line": 3, "verified_commit": commit });
    project.ask("link_nodes", link).unwrap();
    project.ask("annotate", json!({ "target_id": "dom::.codegraph", "body": "Owned by payments" })).unwrap();

    // Release the cached SQLite connection before renaming the folder (Windows locks open DB files)
    project.session = project.second_session(false);
    fs::rename(project.root.join(".codegraph"), project.root.join(".cartographer")).unwrap();
    let store = project.store();
    let notes = rows(&store, "SELECT target_id || ' ' || body FROM annotations JOIN communities ON communities.id = target_id");
    assert_eq!(notes, set(&["dom::.cartographer Owned by payments"]));
    let concepts = rows(&store, "SELECT file_path || ' ' || json_extract(metrics_json, '$.stale') FROM nodes WHERE kind = 'concept'");
    assert_eq!(concepts, set(&[".cartographer/product.yaml 0"]));
    let freshness = project.data("capabilities", json!({}));
    assert!(!freshness.to_string().contains("\"stale_links\":1"), "{freshness}");

    // Also where the graph is built from the files alone
    let mut fresh = fresh_index(&project.root);
    sync_annotations(&project.root, &mut fresh).unwrap();
    assert_eq!(rows(&fresh, "SELECT target_id FROM annotations"), set(&["dom::.cartographer"]));
}

/// Stops the program when the test ends, also when it fails
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn migrate_refuses_while_somebody_uses_the_project() {
    let device = Device::new();
    let root = demo(&device, ".codegraph");
    let database = root.join(".codegraph").join("graph.db");
    let values = stored(&database);
    let in_use = format!(
        "Error: {} is in use, by a coding tool or by `the-cartographer serve`. Nothing was changed. Close it, and run this again.\n",
        database.display()
    );
    let start = |args: &[&str]| Running(device.command(&root, args).stdin(Stdio::piped()).spawn().unwrap());

    let mut mcp = start(&["mcp"]);
    writeln!(mcp.0.stdin.as_mut().unwrap(), "{}", capabilities(None)).unwrap();
    let mut answer = String::new();
    BufReader::new(mcp.0.stdout.as_mut().unwrap()).read_line(&mut answer).unwrap();
    assert_eq!(refused(&device, &root, &["migrate"]), in_use);
    drop(mcp);

    let mut server = start(&["serve", "--port", "0"]);
    let mut line = String::new();
    BufReader::new(server.0.stderr.as_mut().unwrap()).read_line(&mut line).unwrap();
    // Also between two of its refreshes, however long that takes on a slow machine
    #[cfg(unix)]
    assert!(std::process::Command::new("kill").args(["-STOP", &server.0.id().to_string()]).status().unwrap().success());
    assert_eq!(refused(&device, &root, &["migrate"]), in_use);
    drop(server);

    assert!(root.join(".codegraph").is_dir() && !root.join(".cartographer").exists());
    assert_stored(&database, &values);
    assert_eq!(migrate(&device, &root)["migrated"], true);
}

#[test]
fn migrate_renames_the_home_folder() {
    let device = Device::new();
    let root = device.project("repo");
    let run = |args: &[&str]| {
        let out = device.command(&root, args).env_remove("CARTOGRAPHER_HOME").output().unwrap();
        (out.status.success(), String::from_utf8(if out.status.success() { out.stdout } else { out.stderr }).unwrap())
    };
    let home = device.path("home");
    write(&home, ".codegraph/bin/v0.2.0/codegraph", "");
    assert!(run(&["index", "--central-store"]).0);
    assert!(device.databases()[0].starts_with("home/.codegraph/repos/"));

    let migrate = || {
        let (is_done, said) = run(&["migrate", "--home"]);
        assert!(is_done, "{said}");
        serde_json::from_str::<Value>(&said).unwrap()
    };
    let changed = [&format!("Renamed .codegraph to .cartographer in {}.", home.display()), "Updated the list of projects."];
    let next = "Run `the-cartographer setup --scope global`, because coding tools may still start the program from the old folder.";
    assert_eq!(migrate(), json!({ "migrated": true, "changed": changed, "next": next }));
    let list: Value = serde_json::from_str(&run(&["repos", "list"]).1).unwrap();
    assert!(Path::new(list["repos"][0]["db_path"].as_str().unwrap()).is_file(), "{list}");
    assert_eq!(migrate(), nothing_to_migrate());

    fs::create_dir(home.join(".codegraph")).unwrap();
    let (is_done, said) = run(&["migrate", "--home"]);
    assert!(!is_done && said.contains("has both .codegraph and .cartographer. Nothing was changed."), "{said}");
}

#[test]
fn only_index_and_setup_point_to_migrate_and_only_on_stderr() {
    let device = Device::new();
    let root = device.project("repo");
    write(&root, ".codegraph/config.yaml", "");
    let output = |args: &[&str]| {
        let out = device.run(&root, args);
        assert!(out.status.success(), "{args:?}");
        [out.stdout, out.stderr].map(|bytes| String::from_utf8(bytes).unwrap())
    };
    for args in [&["index"][..], &["setup", "--harness", "generic-mcp", "--scope", "project"]] {
        let [stdout, stderr] = output(args);
        serde_json::from_str::<Value>(&stdout).unwrap();
        assert!(!stdout.contains("migrate"), "{stdout}");
        assert_eq!(stderr, POINTER, "{args:?}");
    }
    assert_eq!(output(&["arch"])[1], "");

    let messages = [message("initialize", json!({})), message("tools/list", json!({})), capabilities(None)];
    let answers = device.mcp(&root, &[], &messages);
    assert_eq!(answers.len(), 3);
    assert!(!json!(answers).to_string().contains("migrate"));

    ok(&device, &root, &["migrate"]);
    assert_eq!(output(&["index"])[1], "");
}

/// Settings of coding tools go on naming the old command, which the installer keeps as a link.
#[cfg(unix)]
#[test]
fn the_program_works_under_its_old_name() {
    let device = Device::new();
    let root = device.project("repo");
    let link = device.path("codegraph");
    std::os::unix::fs::symlink(program(), &link).unwrap();
    let mut child = std::process::Command::new(&link)
        .arg("mcp")
        .current_dir(&root)
        .env("HOME", device.path("home"))
        .env("CARTOGRAPHER_HOME", device.home())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{}\n{}", message("initialize", json!({})), capabilities(None)).unwrap();
    let out = child.wait_with_output().unwrap();
    let answers: Vec<Value> = String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(answers[0]["result"]["serverInfo"]["name"], "the-cartographer");
    assert_eq!(answered_for(&answers[1]), root);
}

/// A `curl` that hands out a program of ours, and nothing from the network
#[cfg(unix)]
#[test]
fn the_installer_replaces_an_old_program_only_if_it_is_ours() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let device = Device::new();
    let program = |path: &str, text: &str| {
        write(&device.path(""), path, format!("#!/bin/sh\n{text}\n"));
        fs::set_permissions(device.path(path), fs::Permissions::from_mode(0o755)).unwrap();
    };
    // How both installers know the program, which must stay in its help
    let script = fs::read_to_string(workspace_root().join("install.sh")).unwrap();
    let help_line = script.split_once("HELP_LINE=\"").unwrap().1.split_once('"').unwrap().0;
    assert!(ok(&device, &device.path(""), &["--help"]).contains(help_line));
    assert!(fs::read_to_string(workspace_root().join("install.ps1")).unwrap().contains(help_line));

    program("release/the-cartographer", &format!("echo new # {help_line}"));
    let archive = device.path("release/archive.tar.gz");
    assert!(std::process::Command::new("tar")
        .args(["-czf", archive.to_str().unwrap(), "-C", device.path("release").to_str().unwrap(), "the-cartographer"])
        .status()
        .unwrap()
        .success());
    let sha_out = std::process::Command::new("sh")
        .args(["-c", r#"if command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1"; else sha256sum "$1"; fi"#, "sh", archive.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(sha_out.status.success());
    let valid_sha = String::from_utf8(sha_out.stdout).unwrap();
    write(&device.path(""), "release/archive.tar.gz.sha256", &valid_sha);
    program(
        "fake/curl",
        r#"for last; do :; done; case "$2" in
          *.sha256)
            case "${FAKE_SHA_MODE:-valid}" in
              missing) exit 22 ;;
              malformed) printf 'not-a-valid-sha256\n' > "$last" ;;
              mismatch) printf '%064d  the-cartographer.tar.gz\n' 0 > "$last" ;;
              *) cp "$RELEASE/archive.tar.gz.sha256" "$last" ;;
            esac
            ;;
          *) cp "$RELEASE/archive.tar.gz" "$last" ;;
        esac"#,
    );
    let path = format!("{}:{}", device.path("fake").display(), std::env::var("PATH").unwrap());
    let install = |variables: &[(&str, &str)]| {
        let out = std::process::Command::new("sh")
            .arg(workspace_root().join("install.sh"))
            .env("PATH", &path)
            .env("HOME", device.path("home"))
            .env("RELEASE", device.path("release"))
            .env_remove("CARTOGRAPHER_INSTALL_DIR")
            .env_remove("CARTOGRAPHER_VERSION")
            .env_remove("CODEGRAPH_INSTALL_DIR")
            .env_remove("CODEGRAPH_VERSION")
            .envs(variables.iter().copied())
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (out.status.success(), text(out.stdout), text(out.stderr))
    };
    let install_into = |variable: &str, bin: &Path| {
        let (is_done, said, error) = install(&[(variable, bin.to_str().unwrap())]);
        assert!(is_done, "{error}");
        said
    };
    let says = |path: PathBuf| String::from_utf8(std::process::Command::new(path).output().unwrap().stdout).unwrap();

    let fresh = device.path("fresh");
    let said = install_into("CARTOGRAPHER_INSTALL_DIR", &fresh);
    assert!(!said.contains("codegraph"), "{said}");
    assert_eq!(says(fresh.join("the-cartographer")), "new\n");
    assert_eq!(fs::read_dir(&fresh).unwrap().count(), 1, "a new user gets no old name");

    program("used/codegraph", &format!("echo old # {help_line}"));
    let used = device.path("used");
    for _ in 0..2 {
        let said = install_into("CODEGRAPH_INSTALL_DIR", &used);
        assert!(said.contains(&format!("\nReplaced {}/codegraph with a link to it\n", used.display())), "{said}");
        assert_eq!(says(used.join("codegraph")), "new\n");
        assert_eq!(fs::read_link(used.join("codegraph")).unwrap(), Path::new("the-cartographer"));
    }

    // One that must not even be started
    program("shared/codegraph", "touch \"$0.started\"; sleep 60 # codegraph 0.2.0");
    program("linked/tool", "echo theirs");
    symlink("tool", device.path("linked/codegraph")).unwrap();
    fs::create_dir(device.path("broken")).unwrap();
    symlink("nowhere", device.path("broken/codegraph")).unwrap();
    for folder in ["shared", "linked", "broken"] {
        let bin = device.path(folder);
        let state = || (fs::read(bin.join("codegraph")).ok(), fs::read_link(bin.join("codegraph")).ok());
        let before = state();
        let said = install_into("CARTOGRAPHER_INSTALL_DIR", &bin);
        assert!(said.contains(&format!("\nLeft {}/codegraph alone, because it is not a program that this script installed\n", bin.display())), "{said}");
        assert_eq!(state(), before);
        assert_eq!(says(bin.join("the-cartographer")), "new\n");
        assert!(!bin.join("codegraph.started").exists());
    }

    for version in ["v0.2.0", "0.2.0"] {
        let bin = device.path("early");
        let (is_done, said, error) = install(&[("CODEGRAPH_VERSION", version), ("CARTOGRAPHER_INSTALL_DIR", bin.to_str().unwrap())]);
        assert!(!is_done && said.is_empty() && !bin.exists(), "{said}");
        assert_eq!(error, "Versions before 0.3.0 are installed with their own script: https://raw.githubusercontent.com/y-wenbin/the-cartographer/v0.2.0/install.sh\n");
    }
    for version in ["v0.3.0", "v0.20.0", "v1.0.2"] {
        assert!(install(&[("CARTOGRAPHER_VERSION", version)]).0, "{version}");
    }

    for (mode, expected_err) in [
        ("missing", ""),
        ("malformed", "Invalid SHA-256 checksum file format"),
        ("mismatch", "SHA-256 checksum mismatch"),
    ] {
        let bin = device.path(&format!("bad-sha-{mode}"));
        let (is_done, _, error) = install(&[
            ("FAKE_SHA_MODE", mode),
            ("CARTOGRAPHER_INSTALL_DIR", bin.to_str().unwrap()),
        ]);
        assert!(!is_done, "install.sh must fail closed when checksum is {mode}");
        assert!(!bin.exists(), "install.sh must not install anything when checksum is {mode}");
        if !expected_err.is_empty() {
            assert!(error.contains(expected_err), "mode={mode}, stderr={error}");
        }
    }
}

//! How harnesses start The Cartographer, and careful edits to config files that belong to the user.
use crate::setup::InstallScope;
use anyhow::Result;
use cartographer_store::names::{COMMAND, OLD_NAME};
use indexmap::IndexMap;
use serde_json::value::RawValue;
use serde_json::{json, Value};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

/// What `setup` writes. `@latest`, because no marketplace updates these configs later.
pub const NPM_PACKAGE: &str = "@y-wenbin/the-cartographer@latest";

/// A program plus the arguments that come before the subcommand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchCommand {
    pub command: String,
    pub args: Vec<String>,
}

impl From<&str> for LaunchCommand {
    fn from(binary: &str) -> Self {
        Self { command: binary.to_string(), args: Vec::new() }
    }
}

impl LaunchCommand {
    pub fn npx() -> Self {
        let mut words = vec!["npx", "-y", NPM_PACKAGE];
        // Windows installs npx as a script, which programs can only start through cmd.exe
        if cfg!(windows) {
            words.splice(0..0, ["cmd", "/c"]);
        }
        Self {
            command: words[0].to_string(),
            args: words[1..].iter().map(|w| w.to_string()).collect(),
        }
    }

    /// Picks what to write into harness configs. In order: `--binary`, `--npx`, `the-cartographer` on `PATH`,
    /// this very executable (the one the npm launcher cached), and finally `npx`.
    pub fn resolve(
        binary: Option<&str>,
        use_npx: bool,
        scope: InstallScope,
        path_var: Option<&OsStr>,
        current_exe: Option<PathBuf>,
    ) -> Self {
        if let Some(binary) = binary {
            return binary.into();
        }
        if !use_npx {
            if path_var.is_some_and(is_cartographer_on_path) {
                return COMMAND.into();
            }
            // Project configs are committed, and teammates don't have this machine's paths
            if let (InstallScope::Global, Some(exe)) = (scope, current_exe) {
                return exe.to_string_lossy().as_ref().into();
            }
        }
        Self::npx()
    }

    pub fn uses_npx(&self) -> bool {
        self.args.iter().any(|a| a == NPM_PACKAGE)
    }

    pub fn mcp_args(&self) -> Vec<String> {
        self.args.iter().cloned().chain(["mcp".to_string()]).collect()
    }

    pub fn mcp_server(&self) -> Value {
        json!({ "command": self.command, "args": self.mcp_args() })
    }

    /// The command as typed in a shell.
    pub fn shell_line(&self) -> String {
        let is_plain =
            |c: char| c.is_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '@' | ':' | '+' | ',');
        let quote = |word: &String| {
            if !word.is_empty() && word.chars().all(is_plain) {
                word.clone()
            } else if cfg!(windows) {
                format!("\"{}\"", word.replace('"', "\\\""))
            } else {
                format!("'{}'", word.replace('\'', "'\\''"))
            }
        };
        std::iter::once(&self.command).chain(&self.args).map(quote).collect::<Vec<_>>().join(" ")
    }
}

fn is_cartographer_on_path(path_var: &OsStr) -> bool {
    let names: &[&str] =
        if cfg!(windows) { &["the-cartographer.exe", "the-cartographer.cmd"] } else { &["the-cartographer"] };
    std::env::split_paths(path_var)
        // `npx` puts its own temporary folder on PATH; what is in there is gone once setup exits
        .filter(|dir| !dir.ends_with("node_modules/.bin"))
        .any(|dir| names.iter().any(|name| is_executable(&dir.join(name))))
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// Whether `setup` wrote a server entry before the rename: it starts the old program, or `npx` with the old package,
/// and its last argument is `mcp`.
fn is_old_launch(words: &[String]) -> bool {
    let [.., program, mcp] = words else { return false };
    let name = match program.strip_prefix("@y-wenbin/") {
        Some(package) => package.split('@').next().unwrap_or(package),
        // Somebody else's package
        None if program.starts_with('@') => return false,
        None => {
            let file = program.rsplit(['/', '\\']).next().unwrap_or(program);
            file.trim_end_matches(".exe").trim_end_matches(".cmd")
        }
    };
    mcp == "mcp" && name == OLD_NAME
}

/// The command line in a server entry, which has the program apart from its arguments or in front of them.
fn words_of(entry: &Value) -> Vec<String> {
    let texts = |value: &Value| match value {
        Value::Array(words) => words.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        word => word.as_str().map(str::to_string).into_iter().collect::<Vec<_>>(),
    };
    [texts(&entry["command"]), texts(&entry["args"])].concat()
}

pub(crate) fn is_old_server(entry: &Value) -> bool {
    is_old_launch(&words_of(entry))
}

/// What happened to a config file. `Skipped` means it was left exactly as it was, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Merged {
    Written,
    /// There is also a server under our old name, which `setup` did not write
    WrittenBesideOldName,
    Skipped(String),
}

type JsonObject = IndexMap<String, Box<RawValue>>;

/// Sets `fields` on the object at `keys` inside the JSON file at `path`, creating what is missing. An entry that `setup`
/// wrote beside it under the old name becomes that object, or goes if there is one already.
/// Everything else keeps its order and its exact text. A file that is not plain JSON, for example one
/// with comments, is left alone: rewriting it would lose the user's other servers.
pub fn merge_json(path: &Path, keys: &[&str], fields: &Value, dry_run: bool) -> Result<Merged> {
    let existing = read_if_exists(path)?;
    let text = existing.trim_start_matches('\u{feff}');
    let indent: String = match text.lines().nth(1) {
        Some(line) if line.starts_with([' ', '\t']) => {
            line.chars().take_while(|c| c.is_whitespace()).collect()
        }
        _ => "  ".to_string(),
    };
    let current = (!text.trim().is_empty()).then_some(text);
    let mut is_old_name_taken = false;
    match set_json_fields(current, keys, fields, &indent, 0, &mut is_old_name_taken) {
        Ok(updated) => {
            write_if_changed(path, &existing, &(updated + "\n"), dry_run)?;
            Ok(written(is_old_name_taken))
        }
        Err(e) => Ok(Merged::Skipped(format!("not plain JSON ({e})"))),
    }
}

fn written(is_old_name_taken: bool) -> Merged {
    if is_old_name_taken { Merged::WrittenBesideOldName } else { Merged::Written }
}

fn set_json_fields(
    current: Option<&str>,
    keys: &[&str],
    fields: &Value,
    indent: &str,
    depth: usize,
    is_old_name_taken: &mut bool,
) -> serde_json::Result<String> {
    let mut object: JsonObject = match current {
        Some(text) => serde_json::from_str(text)?,
        None => JsonObject::new(),
    };
    let inner = indent.repeat(depth + 1);
    match keys.split_first() {
        Some((key, rest)) => {
            if rest.is_empty() {
                *is_old_name_taken = !take_over_old_entry(&mut object, key);
            }
            let child = object.get(*key).map(|v| v.get()).filter(|v| *v != "null");
            let updated = set_json_fields(child, rest, fields, indent, depth + 1, is_old_name_taken)?;
            object.insert(key.to_string(), RawValue::from_string(updated)?);
        }
        None => {
            for (name, value) in fields.as_object().into_iter().flatten() {
                object.insert(name.clone(), RawValue::from_string(value.to_string())?);
            }
        }
    }
    let mut lines = Vec::with_capacity(object.len());
    for (name, value) in &object {
        lines.push(format!("{inner}{}: {}", serde_json::to_string(name)?, value.get()));
    }
    Ok(format!("{{\n{}\n{}}}", lines.join(",\n"), indent.repeat(depth)))
}

/// Moves our entry from the old name to `key`, with what the user added to it. False when the entry is not ours.
fn take_over_old_entry(servers: &mut JsonObject, key: &str) -> bool {
    let Some((at, _, old)) = servers.get_full(OLD_NAME) else { return true };
    if !serde_json::from_str(old.get()).is_ok_and(|entry| is_old_server(&entry)) {
        return false;
    }
    let old = servers.shift_remove(OLD_NAME);
    if let Some(old) = old.filter(|_| !servers.contains_key(key)) {
        servers.shift_insert(at, key.to_string(), old);
    }
    true
}

/// As [`take_over_old_entry`], for the section of a Codex config and those below it.
fn take_over_old_section(text: &str) -> (String, bool) {
    if !text.lines().any(|line| defines_server(line, OLD_NAME)) {
        return (text.to_string(), true);
    }
    let [old, new] = [OLD_NAME, COMMAND].map(|name| format!("[mcp_servers.{name}"));
    if !is_old_launch(&section_words(text, &format!("{old}]"))) {
        return (text.to_string(), false);
    }
    let has_new = text.lines().any(|line| defines_server(line, COMMAND));
    let mut is_dropped = false;
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        let ours = line.trim_start().strip_prefix(&old).filter(|rest| rest.starts_with([']', '.']));
        if line.starts_with('[') || ours.is_some() {
            is_dropped = has_new && ours.is_some();
        }
        match ours {
            _ if is_dropped => {}
            Some(rest) => out.extend([&new, rest]),
            None => out.push_str(line),
        }
    }
    (out, true)
}

/// The `command` and the `args` of a section, or less when they are not written as `setup` writes them.
fn section_words(text: &str, header: &str) -> Vec<String> {
    let mut entry = json!({});
    let mut lines = text.lines().map(code_of).skip_while(|code| *code != header).skip(1);
    while let Some(code) = lines.next().filter(|code| !code.starts_with('[')) {
        let Some((key, value)) = code.split_once('=') else { continue };
        let mut value = value.trim().to_string();
        while bracket_balance(&value) > 0 {
            let Some(more) = lines.next() else { break };
            value.push_str(more);
        }
        // TOML allows a comma after the last element
        entry[key.trim()] = serde_json::from_str(&value.replace(",]", "]")).unwrap_or_default();
    }
    words_of(&entry)
}

fn code_of(line: &str) -> &str {
    line.split('#').next().unwrap_or("").trim()
}

/// Whether a line of a Codex config defines the server `name`, or a part of it, in one of the spellings of TOML.
fn defines_server(line: &str, name: &str) -> bool {
    let plain: String = code_of(line).chars().filter(|c| !matches!(c, '"' | '\'' | ' ')).collect();
    let key = plain.trim_start_matches('[');
    let rest = key.strip_prefix("mcp_servers.").and_then(|key| key.strip_prefix(name));
    rest.is_some_and(|rest| rest.starts_with([']', '.', '='])) || plain.starts_with(&format!("{name}={{"))
}

/// Sets `command` and `args` in `[mcp_servers.the-cartographer]` and keeps every other line, including the
/// user's own settings in that section.
pub fn merge_codex_toml(path: &Path, launch: &LaunchCommand, dry_run: bool) -> Result<Merged> {
    const SECTION: &str = "[mcp_servers.the-cartographer]";
    // JSON strings and string arrays are valid TOML too
    let mut ours = vec![
        format!("command = {}", json!(launch.command)),
        format!("args = {}", json!(launch.mcp_args())),
    ];

    let original = read_if_exists(path)?;
    let (existing, is_old_name_free) = take_over_old_section(&original);
    let mut out: Vec<String> = Vec::new();
    let mut inside = false;
    let mut insert_at = None;
    let mut open_brackets = 0i32;
    let mut has_timeout = false;
    for line in existing.lines() {
        let code = code_of(line);
        if open_brackets > 0 {
            open_brackets += bracket_balance(code);
            continue;
        }
        if code.starts_with('[') {
            inside = code == SECTION;
            if inside {
                out.push(line.to_string());
                insert_at = Some(out.len());
                continue;
            }
        }
        let key = code.split('=').next().unwrap_or("").trim();
        if inside && matches!(key, "command" | "args") {
            open_brackets = bracket_balance(code);
            continue;
        }
        has_timeout |= inside && key == "startup_timeout_sec";
        let is_other_spelling = !inside && !code.starts_with("[mcp_servers.the-cartographer.") && defines_server(line, COMMAND);
        if is_other_spelling {
            return Ok(Merged::Skipped(format!("it already defines The Cartographer as `{code}`")));
        }
        out.push(line.to_string());
    }

    if launch.uses_npx() && !has_timeout {
        // The first start downloads the binary; Codex gives up after 10 seconds by default
        ours.push("startup_timeout_sec = 60".to_string());
    }
    match insert_at {
        Some(at) => drop(out.splice(at..at, ours)),
        None => {
            if out.last().is_some_and(|l| !l.trim().is_empty()) {
                out.push(String::new());
            }
            out.push(SECTION.to_string());
            out.extend(ours);
        }
    }
    write_if_changed(path, &original, &(out.join("\n") + "\n"), dry_run)?;
    Ok(written(!is_old_name_free))
}

fn bracket_balance(code: &str) -> i32 {
    code.matches('[').count() as i32 - code.matches(']').count() as i32
}

fn read_if_exists(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}

fn write_if_changed(path: &Path, old: &str, new: &str, dry_run: bool) -> Result<()> {
    if dry_run || old == new {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, new)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn merged(before: &str, keys: &[&str]) -> (Merged, String) {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, before).unwrap();
        let result = merge_json(&path, keys, &json!({ "command": "the-cartographer" }), false).unwrap();
        (result, fs::read_to_string(&path).unwrap())
    }

    #[test]
    fn json_merge_keeps_order_formatting_and_the_users_own_fields() {
        let before = "{\n    \"zeta\": 1.0,\n    \"mcpServers\": {\n        \"linear\": { \"url\": \"https://x\" },\n        \"the-cartographer\": {\"env\": {\"A\": \"1\"}, \"command\": \"old\"}\n    },\n    \"alpha\": [1,2]\n}\n";
        let (result, after) = merged(before, &["mcpServers", "the-cartographer"]);
        assert_eq!(result, Merged::Written);
        let expected = "{\n    \"zeta\": 1.0,\n    \"mcpServers\": {\n        \"linear\": { \"url\": \"https://x\" },\n        \"the-cartographer\": {\n            \"env\": {\"A\": \"1\"},\n            \"command\": \"the-cartographer\"\n        }\n    },\n    \"alpha\": [1,2]\n}\n";
        assert_eq!(after, expected);
        assert_eq!(merged(&after, &["mcpServers", "the-cartographer"]).1, after, "running twice changes nothing");
    }

    #[test]
    fn json_merge_never_touches_a_file_it_cannot_read() {
        for before in [
            "{\n  // my servers\n  \"mcpServers\": {\"github\": {}}\n}\n",
            "{\"mcpServers\": {\"github\": {},}}",
            "{\"mcpServers\": [\"github\"]}",
        ] {
            let (result, after) = merged(before, &["mcpServers", "the-cartographer"]);
            assert!(matches!(result, Merged::Skipped(_)), "{before}");
            assert_eq!(after, before);
        }
        assert_eq!(merged("", &["mcpServers", "the-cartographer"]).0, Merged::Written);
    }

    #[test]
    fn codex_merge_replaces_only_our_two_keys() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let toml = |before: &str, launch: &LaunchCommand| {
            fs::write(&path, before).unwrap();
            let result = merge_codex_toml(&path, launch, false).unwrap();
            (result, fs::read_to_string(&path).unwrap())
        };
        let before = "model = \"x\" # keep\n\n[mcp_servers.the-cartographer] # mine\ncommand = \"old\"\nargs = [\n  \"mcp\",\n]\nenabled = false\n\n[mcp_servers.the-cartographer.env]\nA = \"1\"\n";
        let (_, after) = toml(before, &"the-cartographer".into());
        assert_eq!(after, "model = \"x\" # keep\n\n[mcp_servers.the-cartographer] # mine\ncommand = \"the-cartographer\"\nargs = [\"mcp\"]\nenabled = false\n\n[mcp_servers.the-cartographer.env]\nA = \"1\"\n");

        let (_, npx) = toml("", &LaunchCommand::npx());
        assert!(npx.contains("startup_timeout_sec = 60"));
        assert!(npx.contains("@y-wenbin/the-cartographer@latest"));
        assert_eq!(toml(&npx, &LaunchCommand::npx()).1, npx, "running twice changes nothing");

        let inline = "[mcp_servers]\nthe-cartographer = { command = \"x\" }\n";
        let (result, after) = toml(inline, &"the-cartographer".into());
        assert!(matches!(result, Merged::Skipped(_)));
        assert_eq!(after, inline);
    }

    #[cfg(unix)]
    #[test]
    fn launch_command_ignores_the_temporary_npx_folder() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let place = |rel: &str| {
            let bin = dir.path().join(rel);
            fs::create_dir_all(&bin).unwrap();
            fs::write(bin.join("the-cartographer"), "").unwrap();
            fs::set_permissions(bin.join("the-cartographer"), fs::Permissions::from_mode(0o755)).unwrap();
            bin.into_os_string()
        };
        let npx_bin = place("_npx/abc/node_modules/.bin");
        let real_bin = place("local/bin");
        let cached = Some(PathBuf::from("/home/me/.cartographer/bin/v1/the-cartographer"));
        let pick = |binary, npx, scope, path: &OsStr| {
            LaunchCommand::resolve(binary, npx, scope, Some(path), cached.clone())
        };
        use InstallScope::{Global, Project};
        assert_eq!(pick(None, false, Global, &real_bin), "the-cartographer".into());
        assert_eq!(pick(None, false, Global, &npx_bin).command, "/home/me/.cartographer/bin/v1/the-cartographer");
        assert_eq!(pick(None, false, Project, &npx_bin), LaunchCommand::npx());
        assert_eq!(pick(None, true, Global, &real_bin), LaunchCommand::npx());
        assert_eq!(pick(Some("/opt/cg"), true, Global, &real_bin), "/opt/cg".into());
    }
}

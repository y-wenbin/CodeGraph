//! The names of The Cartographer on disk and in the environment, and those from when it was called CodeGraph.
//! What was set up under the old name keeps working in place, until somebody runs `migrate`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The command, which is also the name of the MCP server and of the plugin.
pub const COMMAND: &str = "the-cartographer";
/// [`COMMAND`], and the start of every skill name, before the rename.
pub const OLD_NAME: &str = "codegraph";

/// The folder with the files of a project, and in the home folder, with those of the device.
pub const DIR: &str = ".cartographer";
pub const OLD_DIR: &str = ".codegraph";
pub const IGNORE_FILE: &str = ".cartographerignore";
pub const OLD_IGNORE_FILE: &str = ".codegraphignore";

/// Where nodes are that only the product manifest mentions
pub const PRODUCT_MANIFEST: &str = "product.yaml";
/// Where designs are that come from a synced snapshot
pub const SYNCED_DESIGNS: &str = "design.json";
pub const CONFIG: &str = "config.yaml";

/// The name of the folder in use in `parent`: the old one only where the new one is missing.
pub fn dir_in(parent: &Path) -> &'static str {
    if !parent.join(DIR).is_dir() && parent.join(OLD_DIR).is_dir() { OLD_DIR } else { DIR }
}

/// Where a file of the project folder is, relative to the project.
pub fn project_file(repo_root: &Path, name: &str) -> String {
    format!("{}/{name}", dir_in(repo_root))
}

pub fn project_path(repo_root: &Path, name: &str) -> PathBuf {
    repo_root.join(dir_in(repo_root)).join(name)
}

/// Whether `path`, relative to a project, is the file `name` of the project folder.
pub fn is_project_file(path: &str, name: &str) -> bool {
    path.split_once('/').is_some_and(|(dir, file)| [DIR, OLD_DIR].contains(&dir) && file == name)
}

/// A path that was written down before the project folder was renamed, as it is in `dir`. It can follow the `dom::`
/// or `mod::` of a cluster. `None` for all others.
pub fn moved_path(path: &str, dir: &str) -> Option<String> {
    let start = ["dom::", "mod::"].iter().find(|kind| path.starts_with(**kind)).map_or(0, |kind| kind.len());
    let rest = path[start..].strip_prefix(other_dir(dir))?;
    (rest.is_empty() || rest.starts_with('/')).then(|| format!("{}{dir}{rest}", &path[..start]))
}

pub(crate) fn other_dir(dir: &str) -> &'static str {
    if dir == DIR { OLD_DIR } else { DIR }
}

/// The variable `CARTOGRAPHER_<name>`, or when it is not set, `CODEGRAPH_<name>`. An empty one counts as not set.
pub fn env_var(name: &str) -> Option<OsString> {
    ["CARTOGRAPHER", "CODEGRAPH"]
        .iter()
        .filter_map(|product| std::env::var_os(format!("{product}_{name}")))
        .find(|value| !value.is_empty())
}

//! Which module a Rust path such as `crate::cart::price` means.

use crate::imports::join;
use crate::symbols::{parent_folder, strip_ext, Scope};
use std::collections::HashMap;

/// The folders that Cargo looks into for programs of their own: each file in them is a crate
const CRATE_FOLDERS: [&str; 4] = ["bin", "examples", "tests", "benches"];

pub(crate) struct RustModules<'a> {
    /// The source files of all crates by module: `crates/shop/src/cart` for `cart.rs` and for `cart/mod.rs`, and
    /// `crates/shop/src` for `lib.rs`
    files: HashMap<String, &'a str>,
    /// The folder of the root module by the name that other crates use, which is that of the crate's folder
    crates: HashMap<String, &'a str>,
    /// Modules that are written in the file of another one: `outer::inner` by `src/cart.rs::outer::inner`
    inline: HashMap<String, &'a str>,
}

/// A module on the way through a path
struct Position<'a> {
    /// Where the files of its modules are
    folder: String,
    /// `None` for a crate root that is not among the sources
    file: Option<&'a str>,
    /// `outer::inner` for a module in the text of `file`
    inline: &'a str,
}

impl<'a> RustModules<'a> {
    pub fn new(paths: impl Iterator<Item = &'a str>, modules: impl Iterator<Item = Scope<'a>>) -> Self {
        let mut files = HashMap::new();
        let mut crates = HashMap::new();
        for path in paths {
            let (folder, module) = (parent_folder(path), strip_ext(path));
            match module.rsplit('/').next() {
                Some("lib") => {
                    files.insert(folder.to_string(), path);
                    let root = folder.strip_suffix("/src").unwrap_or(folder);
                    crates.insert(root.rsplit('/').next().unwrap_or(root).replace('-', "_"), folder);
                }
                // A crate can have both, and the paths go to the library
                Some("main") => {
                    files.entry(folder.to_string()).or_insert(path);
                }
                Some("mod") => {
                    files.insert(folder.to_string(), path);
                }
                _ => {
                    files.insert(module.to_string(), path);
                }
            }
        }
        let inline = modules.map(|m| (format!("{}::{}", m.file, m.path), m.path)).collect();
        Self { files, crates, inline }
    }

    /// The innermost module in `path`, as it reads in the module `from`, and what is left of the path: `price.rs`
    /// and `total` for `crate::cart::price::total`.
    pub fn find<'p>(&self, from: Scope<'a>, path: &'p str) -> Option<(Scope<'a>, Vec<&'p str>)> {
        let steps: Vec<&str> = path.split("::").filter(|step| !step.is_empty()).collect();
        let here = || Position { folder: own_folder(from.file).to_string(), file: Some(from.file), inline: from.path };
        let (mut at, mut steps) = match steps.as_slice() {
            ["crate", rest @ ..] => (self.root(from.file)?, rest),
            ["self", rest @ ..] => (here(), rest),
            ["super", ..] => (here(), steps.as_slice()),
            [first, rest @ ..] => match self.inside(&here(), first) {
                Some(module) => (module, rest),
                None => (self.at_folder(self.crates.get(*first)?.to_string()), rest),
            },
            [] => return None,
        };
        while let Some((step, rest)) = steps.split_first() {
            let next = match *step {
                "super" => Some(self.outside(&at)),
                step => self.inside(&at, step),
            };
            let Some(next) = next else { break };
            (at, steps) = (next, rest);
        }
        Some((Scope { file: at.file?, path: at.inline }, steps.to_vec()))
    }

    fn at_folder(&self, folder: String) -> Position<'a> {
        Position { file: self.files.get(&folder).copied(), folder, inline: "" }
    }

    fn outside(&self, at: &Position<'a>) -> Position<'a> {
        match at.inline {
            "" => self.at_folder(parent_folder(&at.folder).to_string()),
            inline => Position { folder: at.folder.clone(), file: at.file, inline: inline.rsplit_once("::").map_or("", |(outer, _)| outer) },
        }
    }

    fn inside(&self, at: &Position<'a>, name: &str) -> Option<Position<'a>> {
        // A crate root such as `tests/cart.rs` has its modules beside it
        let beside = at.file.map(parent_folder).filter(|folder| !self.files.contains_key(*folder));
        let folders = [Some(at.folder.as_str()), beside].into_iter().flatten();
        let mut modules = folders.map(|folder| join(&join(folder, &at.inline.replace("::", "/")), name));
        if let Some(module) = modules.find(|module| self.files.contains_key(module)) {
            return Some(self.at_folder(module));
        }
        let around = if at.inline.is_empty() { "" } else { "::" };
        let inline = self.inline.get(&format!("{}{around}{}::{name}", at.file?, at.inline))?;
        Some(Position { folder: at.folder.clone(), file: at.file, inline })
    }

    /// The root of the crate that `file` belongs to. `None` for a module that several tests share.
    fn root(&self, file: &'a str) -> Option<Position<'a>> {
        let folder = parent_folder(file);
        let is_crate_folder = |folder: &str| {
            CRATE_FOLDERS.contains(&folder.rsplit('/').next().unwrap_or(folder)) && !self.files.contains_key(folder)
        };
        if is_crate_folder(folder) {
            return Some(Position { folder: own_folder(file).to_string(), file: Some(file), inline: "" });
        }
        let around = || std::iter::successors(Some(folder), |f| (!f.is_empty()).then(|| parent_folder(f)));
        let is_root = |folder: &&str| self.files.get(*folder).is_some_and(|f| f.ends_with("lib.rs") || f.ends_with("main.rs"));
        let root = around().find(|folder| is_crate_folder(folder) || is_root(folder));
        let root = root.or_else(|| around().find(|f| f.rsplit('/').next() == Some("src"))).unwrap_or(folder);
        // `main.rs` and `lib.rs` can be in one folder
        let is_own = own_folder(file) == root;
        (!is_crate_folder(root)).then(|| if is_own { Position { folder: root.to_string(), file: Some(file), inline: "" } } else { self.at_folder(root.to_string()) })
    }
}

/// The folder with the modules of the module `file`.
fn own_folder(file: &str) -> &str {
    let module = strip_ext(file);
    match module.rsplit('/').next() {
        Some("lib" | "main" | "mod") => parent_folder(file),
        _ => module,
    }
}

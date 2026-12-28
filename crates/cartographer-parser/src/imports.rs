//! Which files an import means. Rust's modules are in [`crate::rust_modules`].

use crate::lang::{family_of, Language};
use crate::refs::of_kind;
use crate::symbols::{ends_in, last_step, parent_folder, strip_ext};
use cartographer_store::{FileRefRecord, Node, NodeKind};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// Files, and whether the import certainly means them. Ordered, so the same sources always give the same graph.
pub(crate) type Matches<'a> = BTreeMap<&'a str, bool>;

struct SourceFile<'a> {
    path: &'a str,
    /// Lowercase and without the extension, like an import would spell it
    module_path: String,
}

/// The source files of a project, as imports name them.
pub(crate) struct SourceFiles<'a> {
    files: Vec<SourceFile<'a>>,
    /// By language family, and by the last part of the path or of its folder
    by_last_part: HashMap<(Language, String), Vec<usize>>,
    by_folder: BTreeMap<&'a str, Vec<&'a str>>,
    /// By path without extension
    by_stem: HashMap<&'a str, Vec<&'a str>>,
    /// The names of all folders and files, in lowercase and without extensions
    path_names: HashSet<String>,
    /// The files that declare a namespace
    namespaces: HashMap<&'a str, Vec<&'a str>>,
    /// The folder and the path of each Go module
    go_modules: Vec<(&'a str, &'a str)>,
}

impl<'a> SourceFiles<'a> {
    pub fn new(all_nodes: &'a [Node], refs: &'a [FileRefRecord]) -> Self {
        // Design tokens and prototypes are not sources, although their nodes have a path too
        let paths = all_nodes.iter().filter(|n| n.kind == NodeKind::File).map(|n| n.file_path.as_str());
        let files: Vec<SourceFile> =
            paths.map(|path| SourceFile { path, module_path: strip_ext(path).to_ascii_lowercase() }).collect();
        let mut by_last_part: HashMap<_, Vec<usize>> = HashMap::new();
        let mut by_stem: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut by_folder: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (i, file) in files.iter().enumerate() {
            by_folder.entry(parent_folder(file.path)).or_default().push(file.path);
            by_stem.entry(strip_ext(file.path)).or_default().push(file.path);
            if let Some(family) = family_of(file.path) {
                let parts: HashSet<&str> = file.module_path.rsplit('/').take(2).collect();
                for part in parts {
                    by_last_part.entry((family, part.to_string())).or_default().push(i);
                }
            }
        }
        let mut namespaces: HashMap<&str, Vec<&str>> = HashMap::new();
        for n in all_nodes.iter().filter(|n| n.kind == NodeKind::Module) {
            namespaces.entry(&n.name).or_default().push(&n.file_path);
        }
        Self {
            path_names: files.iter().flat_map(|f| f.module_path.split('/')).map(str::to_string).collect(),
            files,
            by_last_part,
            by_folder,
            by_stem,
            namespaces,
            go_modules: of_kind(refs, "module").map(|r| (parent_folder(&r.file_path), r.target_name.as_str())).collect(),
        }
    }

    pub fn paths(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.files.iter().map(|f| f.path)
    }

    /// The files that declare the namespace `name` in the language of `from_file`
    fn in_namespace(&self, from_file: &str, name: &str) -> impl Iterator<Item = &'a str> + '_ {
        let family = family_of(from_file);
        self.namespaces.get(name).into_iter().flatten().copied().filter(move |file| family_of(file) == family)
    }

    /// Whether both files declare the same namespace
    pub fn share_namespace(&self, one: &str, other: &str) -> bool {
        self.namespaces.values().any(|files| files.contains(&one) && files.contains(&other))
    }

    /// The files that `spec` means in `from_file`. It is certain where the language's own rule leads to the file,
    /// and a guess where only the end of a path fits.
    pub fn find(&self, from_file: &str, spec: &str) -> Matches<'a> {
        let Some(family) = family_of(from_file) else { return Matches::new() };
        let certain = |found: Vec<&'a str>| found.into_iter().map(|file| (file, true)).collect::<Matches>();
        match family {
            Language::TypeScript => {
                if spec.starts_with('.') {
                    return certain(self.relative(from_file, spec, family).into_iter().collect());
                }
                // Every app of a monorepo has its own `@/util`
                match spec.strip_prefix("@/").or_else(|| spec.strip_prefix("~/")) {
                    Some(path) => closest(self.ending_in(family, path), from_file),
                    None => all_uncertain(self.sharing_an_end(family, spec)),
                }
            }
            Language::Python => {
                if spec.starts_with('.') {
                    return certain(self.relative(from_file, spec, family).into_iter().collect());
                }
                let path = spec.replace('.', "/");
                let from_root = self.python_roots(from_file).find_map(|root| self.module(&join(root, &path), family));
                match from_root {
                    Some(file) => certain(vec![file]),
                    None => all_uncertain(self.ending_in(family, &path)),
                }
            }
            Language::Go => {
                if self.go_modules.is_empty() {
                    return all_uncertain(self.sharing_an_end(family, spec));
                }
                let folders = self.go_folders(spec);
                certain(self.in_folders(family, |folder| folders.iter().any(|f| f == folder)))
            }
            // A folder says nothing about the namespaces in it
            Language::CSharp => certain(self.in_namespace(from_file, spec).collect()),
            Language::Php => {
                let (namespace, name) = spec.rsplit_once('/').unwrap_or(("", spec));
                let declaring = self.in_namespace(from_file, &namespace.replace('/', "\\"));
                let declared: Vec<&str> = declaring.filter(|file| ends_in(strip_ext(file), name, "/")).collect();
                match declared.is_empty() {
                    true if family_of(spec) == Some(family) => closest(self.ending_in(family, spec), from_file),
                    true => all_uncertain(self.sharing_an_end(family, spec)),
                    false => certain(declared),
                }
            }
            Language::Java => {
                // `import a.b.*` means the folder
                let (package, is_whole_package) = spec.strip_suffix(".*").map_or((spec, false), |package| (package, true));
                let path = package.replace('.', "/");
                if is_whole_package {
                    return certain(self.in_folders(family, |folder| ends_in(folder, &path, "/")));
                }
                // Kotlin's `import a.Util.tally` and `import a.tally` name something in the file or the package
                let whole = self.ending_in(family, &path);
                let holder = || self.ending_in(family, parent_folder(&path));
                let found = [whole].into_iter().chain([holder()]).find(|found| !found.is_empty());
                found.map_or_else(|| all_uncertain(self.sharing_an_end(family, &path)), |found| closest(found, from_file))
            }
            Language::C => {
                if let Some(header) = spec.strip_prefix('<') {
                    // The system's `time.h` comes from elsewhere
                    return all_uncertain(self.with_path(family, header.trim_end_matches('>')));
                }
                match self.relative(from_file, spec, family) {
                    Some(beside) => certain(vec![beside]),
                    None => closest(self.with_path(family, spec), from_file),
                }
            }
            Language::Ruby => {
                let beside = self.relative(from_file, spec, family).filter(|_| spec.starts_with('.'));
                match beside.or_else(|| self.module(&join("lib", spec), family)) {
                    Some(file) => certain(vec![file]),
                    None => all_uncertain(self.ending_in(family, spec)),
                }
            }
            Language::Swift => {
                let is_target = |folder: &str| folder.strip_prefix("Sources/").unwrap_or(folder).split('/').next() == Some(spec);
                certain(self.in_folders(family, is_target))
            }
            // R's `source("R/stats.R")`, and `library(stats)`, which is hardly the file `stats.R`
            _ => match self.with_path(family, spec) {
                found if !found.is_empty() => closest(found, from_file),
                _ => all_uncertain(self.sharing_an_end(family, &spec.replace('.', "/"))),
            },
        }
    }

    /// Whether an import that fits no project file certainly names a library. Imports of generated files,
    /// path aliases and other packages of a monorepo fit no file either. `declares` tells whether the project
    /// has a symbol of that name.
    pub fn is_library(&self, from_file: &str, import: &FileRefRecord, declares: impl Fn(&str) -> bool) -> bool {
        let spec = import.target_name.as_str();
        let is_known = |part: &str| self.path_names.contains(&part.to_ascii_lowercase());
        match family_of(from_file) {
            Some(Language::TypeScript) => {
                let is_local = spec.starts_with(['.', '/', '~', '#', '$']) || spec.starts_with("@/");
                spec.starts_with("node:") || !(is_local || spec.split('/').any(is_known))
            }
            Some(Language::Python) => !spec.starts_with('.') && !spec.split('.').next().is_some_and(is_known),
            // Only the standard library has no domain. Without a `go.mod`, any other path can be this module's own.
            Some(Language::Go) => {
                let is_standard = spec.split('/').next().is_some_and(|first| !first.contains('.') && !is_known(first));
                self.go_folders(spec).is_empty() && (is_standard || !self.go_modules.is_empty())
            }
            Some(Language::Rust) => {
                let (krate, item) = (spec.split("::").next().unwrap_or(spec), last_step(spec));
                // A crate can have another name than its folder, but then the project declares the item
                let is_foreign = !matches!(krate, "crate" | "self" | "super")
                    && !is_known(krate)
                    && !is_known(&krate.replace('_', "-"))
                    && !declares(item);
                matches!(krate, "std" | "core" | "alloc") || is_foreign
            }
            Some(Language::Java | Language::Php) => {
                let last = spec.rsplit(['.', '/']).next().unwrap_or(spec);
                let is_type = last.starts_with(char::is_uppercase);
                ["java.", "javax.", "kotlin.", "kotlinx."].iter().any(|p| spec.starts_with(p)) || (is_type && !declares(last))
            }
            _ => false,
        }
    }

    /// The folder that `spec` means in each of the project's own modules that it can belong to
    fn go_folders(&self, spec: &str) -> Vec<String> {
        let of_module = self.go_modules.iter().filter_map(|(folder, module)| {
            let rest = spec.strip_prefix(module)?;
            (rest.is_empty() || rest.starts_with('/')).then(|| join(folder, rest.trim_start_matches('/')))
        });
        of_module.collect()
    }

    /// The file that a path from `from_file` leads to. Python's `..pkg.mod` has a dot for each folder.
    fn relative(&self, from_file: &str, spec: &str, family: Language) -> Option<&'a str> {
        let relative = if family == Language::Python {
            let module = spec.trim_start_matches('.');
            "../".repeat(spec.len() - module.len() - 1) + &module.replace('.', "/")
        } else {
            spec.to_string()
        };
        self.module(&normalize_path(&Path::new(parent_folder(from_file)).join(relative)), family)
    }

    /// In this order: the file itself, one with another extension, the entry file of a folder. `./a.js` can mean
    /// `a.ts`, but the end of `./user.service` is no extension.
    fn module(&self, path: &str, family: Language) -> Option<&'a str> {
        let with_stem = |stem: &str| {
            self.by_stem.get(stem).into_iter().flatten().copied().filter(|file| family_of(file) == Some(family))
        };
        if let Some(file) = with_stem(strip_ext(path)).find(|file| *file == path) {
            return Some(file);
        }
        if family == Language::C {
            return None;
        }
        let stem = if family_of(path).is_some() { strip_ext(path) } else { path };
        // The source comes before what is compiled from it
        let source = with_stem(stem).min_by_key(|file| (file.ends_with("js") || file.contains(".d."), *file));
        source.or_else(|| ["index", "__init__"].iter().find_map(|entry| with_stem(&join(path, entry)).min()))
    }

    /// Where Python looks for modules: the root of the repository, `src`, and every folder around the file that
    /// is no package itself.
    fn python_roots<'f>(&'f self, from_file: &'f str) -> impl Iterator<Item = &'f str> {
        let around = std::iter::successors(Some(parent_folder(from_file)), |folder| {
            (!folder.is_empty()).then(|| parent_folder(folder))
        });
        let is_package = |folder: &&str| !folder.is_empty() && self.by_stem.contains_key(join(folder, "__init__").as_str());
        around.filter(move |folder| !is_package(folder)).chain(["src"])
    }

    /// Files whose path ends in `end`, with the extension
    fn with_path(&self, family: Language, end: &str) -> Vec<&'a str> {
        let end = end.replace('\\', "/");
        let last = strip_ext(&end).rsplit('/').next().unwrap_or("").to_ascii_lowercase();
        self.sharing(family, last).map(|f| f.path).filter(|path| ends_in(path, &end, "/")).collect()
    }

    /// Files whose path ends in `end`, and folders that do and have an entry file
    fn ending_in(&self, family: Language, end: &str) -> Vec<&'a str> {
        let end = if family_of(end).is_some() { strip_ext(end) } else { end }.to_ascii_lowercase();
        if end.is_empty() {
            return Vec::new();
        }
        let last = end.rsplit('/').next().unwrap_or("").to_string();
        let fits = |f: &&SourceFile| {
            let is_entry = || ["__init__", "index"].contains(&f.module_path.rsplit('/').next().unwrap_or(""));
            ends_in(&f.module_path, &end, "/") || (is_entry() && ends_in(parent_folder(&f.module_path), &end, "/"))
        };
        self.sharing(family, last).filter(fits).map(|f| f.path).collect()
    }

    /// Files that share at least the last part of their path or folder with `spec`: `web/store/` for
    /// `github.com/me/shop/store`
    fn sharing_an_end(&self, family: Language, spec: &str) -> Vec<&'a str> {
        let last = spec.rsplit('/').next().unwrap_or(spec).to_ascii_lowercase();
        self.sharing(family, last).map(|f| f.path).collect()
    }

    fn in_folders(&self, family: Language, fits: impl Fn(&str) -> bool) -> Vec<&'a str> {
        let files = self.by_folder.iter().filter(|(folder, _)| fits(folder)).flat_map(|(_, files)| files);
        files.copied().filter(|file| family_of(file) == Some(family)).collect()
    }

    fn sharing(&self, family: Language, last: String) -> impl Iterator<Item = &SourceFile<'a>> {
        self.by_last_part.get(&(family, last)).into_iter().flatten().map(|i| &self.files[*i])
    }
}

fn all_uncertain(files: Vec<&str>) -> Matches<'_> {
    files.into_iter().map(|file| (file, false)).collect()
}

/// Of the files that an import can mean, the one next to the importing file. If several are as near, none is
/// certain.
fn closest<'a>(files: Vec<&'a str>, from_file: &str) -> Matches<'a> {
    let shared = |file: &str| {
        let folders = parent_folder(file).split('/').zip(parent_folder(from_file).split('/'));
        folders.take_while(|(a, b)| a == b).count()
    };
    let nearest = files.iter().map(|file| shared(file)).max();
    let near: Vec<&str> = files.into_iter().filter(|file| Some(shared(file)) == nearest).collect();
    let is_certain = near.len() == 1;
    near.into_iter().map(|file| (file, is_certain)).collect()
}

pub(crate) fn join(folder: &str, name: &str) -> String {
    match (folder, name) {
        ("", _) => name.to_string(),
        (_, "") => folder.to_string(),
        _ => format!("{folder}/{name}"),
    }
}

fn normalize_path(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                parts.pop();
            }
            std::path::Component::Normal(name) => parts.push(name.to_string_lossy().to_string()),
            _ => {}
        }
    }
    parts.join("/")
}

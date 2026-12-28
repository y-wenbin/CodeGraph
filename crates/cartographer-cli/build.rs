//! Embeds the built Explorer UI, so that the binary needs no files next to it.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn collect_files(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn main() {
    let dist = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../packages/explorer-ui/dist");
    // Cargo looks through the whole folder for changes
    println!("cargo:rerun-if-changed={}", dist.display());

    let mut files = Vec::new();
    collect_files(&dist, &mut files);
    files.sort();

    let mut assets = String::from("pub static EMBEDDED_UI_ASSETS: &[(&str, &[u8])] = &[\n");
    for file in &files {
        let name = file.strip_prefix(&dist).unwrap().to_string_lossy().replace('\\', "/");
        writeln!(assets, "    ({name:?}, include_bytes!({file:?})),").unwrap();
    }
    assets.push_str("];\n");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("embedded_ui_assets.rs");
    fs::write(out, assets).unwrap();
}

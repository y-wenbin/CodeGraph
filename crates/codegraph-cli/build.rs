use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn collect_files(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files(base, &p, out);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(base) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                out.push((rel_str, p));
            }
        }
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dist_dir = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(|root| root.join("packages/explorer-ui/dist"))
        .unwrap_or_else(|| manifest_dir.join("dist"));

    println!("cargo:rerun-if-changed={}", dist_dir.display());
    println!(
        "cargo:rerun-if-changed={}",
        dist_dir.join("index.html").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        dist_dir.join("assets").display()
    );

    let mut files: Vec<(String, PathBuf)> = Vec::new();
    if dist_dir.is_dir() {
        collect_files(&dist_dir, &dist_dir, &mut files);
        files.sort_by(|a, b| a.0.cmp(&b.0));
        for (_, abs) in &files {
            println!("cargo:rerun-if-changed={}", abs.display());
        }
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dest = out_dir.join("embedded_ui_assets.rs");

    let mut code = String::new();
    code.push_str("pub fn embedded_ui_asset(rel_path: &str) -> Option<&'static [u8]> {\n");
    code.push_str("    match rel_path {\n");
    for (rel, abs) in &files {
        let abs_str = abs.to_string_lossy().replace('\\', "/");
        code.push_str(&format!(
            "        {:?} => Some(include_bytes!({:?})),\n",
            rel, abs_str
        ));
    }
    code.push_str("        _ => None,\n");
    code.push_str("    }\n");
    code.push_str("}\n\n");

    code.push_str("pub fn embedded_ui_paths() -> &'static [&'static str] {\n");
    code.push_str("    &[\n");
    for (rel, _) in &files {
        code.push_str(&format!("        {:?},\n", rel));
    }
    code.push_str("    ]\n");
    code.push_str("}\n");

    fs::write(&dest, code).expect("failed writing embedded_ui_assets.rs");
}

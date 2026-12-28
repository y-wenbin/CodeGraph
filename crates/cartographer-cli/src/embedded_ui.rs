//! The files of the Explorer, which are part of the binary, or of the folder that replaces them in development.

use crate::http::Reply;
use anyhow::Result;
use cartographer_parser::is_path_inside;
use serde_json::json;
use std::borrow::Cow;
use std::path::Path;

include!(concat!(env!("OUT_DIR"), "/embedded_ui_assets.rs"));

fn embedded_ui_asset(path: &str) -> Option<&'static [u8]> {
    EMBEDDED_UI_ASSETS.iter().find(|(name, _)| *name == path).map(|(_, bytes)| *bytes)
}

/// False for a binary that was built before the UI was.
pub fn has_embedded_ui() -> bool {
    embedded_ui_asset("index.html").is_some()
}

/// Every path that is not a file is a view of the Explorer, which `index.html` opens.
pub(crate) fn serve_ui(reply: &mut Reply, path: &str, ui_dist: Option<&Path>) -> Result<()> {
    let path = match path.trim_start_matches('/') {
        "" => "index.html",
        path => path,
    };
    if path.contains("..") || !is_path_inside(path) {
        return reply.send_json(403, &json!({ "error": "forbidden" }));
    }
    if ui_dist.is_none() && !has_embedded_ui() {
        return reply.send_json(200, &json!({
            "service": "cartographer-explorer-api",
            "message": "UI bundle not provided; run Vite dev server or pass --ui-dist packages/explorer-ui/dist"
        }));
    }

    let read = |path: &str| match ui_dist {
        Some(dist) => std::fs::read(dist.join(path)).ok().map(Cow::Owned),
        None => embedded_ui_asset(path).map(Cow::Borrowed),
    };
    let is_hashed_asset = path.starts_with("assets/");
    let (path, bytes) = match read(path) {
        Some(bytes) => (path, bytes),
        None if is_hashed_asset => return reply.send_json(404, &json!({ "error": "asset not found" })),
        None => match read("index.html") {
            Some(bytes) => ("index.html", bytes),
            None => return reply.send_json(404, &json!({ "error": "UI index.html not found" })),
        },
    };
    let cache: &[(&str, &str)] =
        if is_hashed_asset { &[("Cache-Control", "public, max-age=31536000, immutable")] } else { &[] };
    reply.send(200, content_type(path), cache, &bytes)
}

fn content_type(path: &str) -> &'static str {
    match Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        "png" => "image/png",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

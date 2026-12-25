include!(concat!(env!("OUT_DIR"), "/embedded_ui_assets.rs"));

/// Returns true when the production Explorer UI bundle was embedded at compile time.
pub fn has_embedded_ui() -> bool {
    embedded_ui_asset("index.html").is_some()
}

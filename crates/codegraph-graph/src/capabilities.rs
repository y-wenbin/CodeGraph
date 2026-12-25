use crate::scip_bridge::detect_available_scip_indexers;
use anyhow::Result;
use codegraph_store::{CapabilityProfile, GraphStore, NodeKind};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

/// Dynamically probes what languages, git history, UI surfaces, ticket trackers,
/// design/prototype tools, manifests, and SCIP indexers are present for this repository.
/// Persists the snapshot in SQLite `meta('capabilities_json')`.
pub fn probe_capabilities(repo_root: &Path, store: &GraphStore) -> Result<CapabilityProfile> {
    let files = store.list_files()?;
    let stats = store.stats()?;

    let mut langs = BTreeSet::new();
    let mut ui_frameworks = BTreeSet::new();
    let mut design_sources = BTreeSet::new();
    let mut ticket_sources = BTreeSet::new();

    for f in &files {
        langs.insert(f.lang.clone());
        let low = f.path.to_ascii_lowercase();
        if low.ends_with(".tsx") {
            ui_frameworks.insert("react_tsx".to_string());
        } else if low.ends_with(".jsx") {
            ui_frameworks.insert("react_jsx".to_string());
        } else if low.ends_with(".html") || low.ends_with(".htm") {
            ui_frameworks.insert("html".to_string());
        }
        if low.contains(".figma.") {
            design_sources.insert("figma_code_connect".to_string());
        }
        if low.contains(".stories.") {
            design_sources.insert("storybook_design".to_string());
        }
        if low.starts_with("prototypes/")
            || low.starts_with("designs/")
            || low.starts_with("mockups/")
            || low.contains(".artifact.")
        {
            design_sources.insert("local_prototype_artifacts".to_string());
        }
    }

    // Check prototype directories directly on disk (e.g., HTML Claude Artifacts not in 10 code langs)
    for proto_dir in ["prototypes", "designs", "mockups"] {
        if repo_root.join(proto_dir).is_dir() {
            design_sources.insert("local_prototype_artifacts".to_string());
        }
    }
    if repo_root.join("tokens.json").is_file() || repo_root.join("design-tokens.json").is_file() {
        design_sources.insert("design_tokens".to_string());
    }
    if repo_root.join(".codegraph/design.json").is_file() {
        design_sources.insert("design_snapshot".to_string());
    }

    let has_git = repo_root.join(".git").exists();
    if has_git {
        ticket_sources.insert("git_diff_hunks".to_string());
    }

    // Check ticket snapshots (JSON/YAML/CSV)
    for f in [
        ".codegraph/tickets.json",
        ".codegraph/tickets.yaml",
        ".codegraph/tickets.csv",
    ] {
        if repo_root.join(f).is_file() {
            ticket_sources.insert("tickets_snapshot".to_string());
        }
    }

    // Check local `gh` CLI availability without making any network call
    let gh_probe = if cfg!(windows) { "where" } else { "which" };
    if Command::new(gh_probe)
        .arg("gh")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        ticket_sources.insert("github_cli_available".to_string());
    }

    // Inspect persisted external_links & node kinds for active providers
    for link in store.list_external_links(None)? {
        match link.provider.as_str() {
            "figma" | "framer" | "claude_artifact" | "penpot" | "storybook" | "local_prototype" => {
                design_sources.insert(link.provider);
            }
            "github" | "linear" | "jira" | "lark_bitable" | "csv" | "custom" => {
                ticket_sources.insert(link.provider);
            }
            _ => {}
        }
    }

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for kind in [
        NodeKind::Feature,
        NodeKind::Prototype,
        NodeKind::DesignComponent,
        NodeKind::UiSurface,
        NodeKind::UiElement,
        NodeKind::Ticket,
        NodeKind::FeatureFlag,
        NodeKind::Route,
        NodeKind::Table,
        NodeKind::Test,
    ] {
        let c = stats.by_node_kind.get(kind.as_str()).copied().unwrap_or(0);
        if c > 0 {
            counts.insert(kind.as_str().to_string(), c);
        }
    }

    if counts.get("ui_surface").copied().unwrap_or(0) > 0
        || counts.get("ui_element").copied().unwrap_or(0) > 0
    {
        ui_frameworks.insert("extracted_ui".to_string());
    }
    if counts.get("prototype").copied().unwrap_or(0) > 0
        || counts.get("design_component").copied().unwrap_or(0) > 0
    {
        design_sources.insert("graph_prototypes".to_string());
    }
    if counts.get("ticket").copied().unwrap_or(0) > 0 {
        ticket_sources.insert("graph_tickets".to_string());
    }

    let has_product_manifest = repo_root.join(".codegraph/product.yaml").is_file();
    let has_custom_config = repo_root.join(".codegraph/config.yaml").is_file();

    let profile = CapabilityProfile {
        languages: langs.into_iter().collect(),
        has_git,
        has_ui_layer: !ui_frameworks.is_empty(),
        ui_frameworks: ui_frameworks.into_iter().collect(),
        has_product_manifest,
        has_custom_config,
        ticket_sources: ticket_sources.into_iter().collect(),
        design_sources: design_sources.into_iter().collect(),
        available_scip_indexers: detect_available_scip_indexers(),
        counts,
    };

    if let Ok(serialized) = serde_json::to_string(&profile) {
        let _ = store.set_meta("capabilities_json", &serialized);
    }

    Ok(profile)
}

pub fn load_capabilities(store: &GraphStore) -> Result<Option<CapabilityProfile>> {
    if let Some(raw) = store.get_meta("capabilities_json")? {
        if let Ok(parsed) = serde_json::from_str::<CapabilityProfile>(&raw) {
            return Ok(Some(parsed));
        }
    }
    Ok(None)
}

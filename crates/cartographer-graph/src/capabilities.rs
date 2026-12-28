//! `capabilities`: what The Cartographer can say about this repository.

use crate::scip_bridge::{detect_available_scip_indexers, is_installed};
use anyhow::Result;
use cartographer_store::names::{self, project_path};
use cartographer_store::{CallLinks, CapabilityProfile, EdgeKind, GraphStore, NodeKind, UnresolvedReason};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Finds out what there is to work with: languages, git history, screens, ticket trackers, design tools, project
/// files and SCIP indexers, and how complete the call links are.
pub fn probe_capabilities(repo_root: &Path, store: &GraphStore) -> Result<CapabilityProfile> {
    let files = store.list_files()?;
    let stats = store.stats()?;
    let has = |name: &str| project_path(repo_root, name).is_file();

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

    // Prototypes can be HTML files, which are not indexed as source
    for proto_dir in ["prototypes", "designs", "mockups"] {
        if repo_root.join(proto_dir).is_dir() {
            design_sources.insert("local_prototype_artifacts".to_string());
        }
    }
    if repo_root.join("tokens.json").is_file() || repo_root.join("design-tokens.json").is_file() {
        design_sources.insert("design_tokens".to_string());
    }
    if has(names::SYNCED_DESIGNS) {
        design_sources.insert("design_snapshot".to_string());
    }

    let has_git = repo_root.join(".git").exists();
    if has_git {
        ticket_sources.insert("git_diff_hunks".to_string());
    }

    if ["tickets.json", "tickets.yaml", "tickets.csv"].into_iter().any(has) {
        ticket_sources.insert("tickets_snapshot".to_string());
    }

    if is_installed("gh") {
        ticket_sources.insert("github_cli_available".to_string());
    }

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

    let has_product_manifest = has(names::PRODUCT_MANIFEST);
    let has_custom_config = has(names::CONFIG);

    let unresolved_by_reason = store.count_unresolved_calls_by_reason()?;
    let unresolved = unresolved_by_reason.values().sum();
    let library_calls =
        unresolved_by_reason.iter().filter(|(why, _)| UnresolvedReason::parse(why).is_library()).map(|(_, count)| count).sum();
    let call_links = CallLinks {
        linked: stats.by_edge_kind.get(EdgeKind::Calls.as_str()).copied().unwrap_or(0),
        unresolved,
        unresolved_in_project: unresolved - library_calls,
        library_calls,
        unresolved_by_reason,
    };

    Ok(CapabilityProfile {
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
        call_links,
    })
}

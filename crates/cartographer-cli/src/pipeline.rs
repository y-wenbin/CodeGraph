//! What is added to the graph after the source files: frameworks, UI, designs, tickets, notes and domains.

use anyhow::Result;
use cartographer_graph::{
    apply_knowledge_manifest, apply_product_manifest, build_hierarchical_clusters,
    extract_framework_boundaries, generate_deterministic_summaries, load_config,
    probe_capabilities, sync_design_from_file, upgrade_with_scip_json, ClusterReport,
    DesignSyncReport, FrameworkReport, KnowledgeApplyReport, ProductManifestReport,
    ScipUpgradeReport, SummaryReport,
};
use cartographer_parser::{
    extract_design_layer, extract_ui_layer, mine_inline_ticket_tags, CustomDesignPattern,
    DesignExtractConfig, DesignExtractReport, UiExtractReport,
};
use cartographer_store::names::{project_path, SYNCED_DESIGNS};
use cartographer_store::{CapabilityProfile, GraphStore};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct EnrichmentBundle {
    pub framework: FrameworkReport,
    pub ui: UiExtractReport,
    pub design: DesignExtractReport,
    pub inline_ticket_links: usize,
    pub product_manifest: ProductManifestReport,
    pub knowledge: KnowledgeApplyReport,
    pub design_snapshot: DesignSyncReport,
    pub scip: ScipUpgradeReport,
    pub clusters: ClusterReport,
    pub summaries: SummaryReport,
    pub capabilities: CapabilityProfile,
}

/// Why the last enrichment failed. It is not repeated until something changes, so later answers need it.
pub const ENRICHMENT_ERROR: &str = "enrichment_error";

/// Runs the full capability-adaptive enrichment pass:
/// framework wiring -> UI affordances -> tier-adaptive prototypes -> inline ticket tags
/// -> product.yaml manifest -> design.json snapshot -> SCIP upgrade -> clustering -> deterministic summaries -> capability probe.
pub fn run_adaptive_enrichment(
    repo_root: &Path,
    store: &mut GraphStore,
    scip_override: Option<&Path>,
) -> Result<EnrichmentBundle> {
    let result = enrich(repo_root, store, scip_override);
    match &result {
        Ok(_) => store.delete_meta(ENRICHMENT_ERROR)?,
        Err(e) => store.set_meta(ENRICHMENT_ERROR, &format!("{e:#}"))?,
    }
    result
}

fn enrich(repo_root: &Path, store: &mut GraphStore, scip_override: Option<&Path>) -> Result<EnrichmentBundle> {
    let pending = store.pending_enrichment()?;
    let config = load_config(repo_root);
    let designs = config.as_ref().map(|c| c.designs.clone()).unwrap_or_default();
    let framework = extract_framework_boundaries(repo_root, store)?;
    let ui = extract_ui_layer(repo_root, store)?;

    let design_cfg = DesignExtractConfig {
        prototype_dirs: designs.prototype_dirs,
        custom_url_patterns: designs
            .custom_url_patterns
            .into_iter()
            .map(|r| CustomDesignPattern {
                provider: r.provider,
                host_contains: r.host_contains,
            })
            .collect(),
    };
    let design = extract_design_layer(repo_root, store, &design_cfg)?;
    let inline_ticket_links = mine_inline_ticket_tags(repo_root, store)?;

    let default_design_snapshot = project_path(repo_root, SYNCED_DESIGNS);
    let default_scip = project_path(repo_root, "scip.json");
    let scip_path = scip_override.or_else(|| default_scip.is_file().then_some(default_scip.as_path()));
    let bundle: Result<EnrichmentBundle> = (|| {
        Ok(EnrichmentBundle {
            framework,
            ui,
            design,
            inline_ticket_links,
            product_manifest: apply_product_manifest(repo_root, store)?,
            knowledge: apply_knowledge_manifest(repo_root, store)?,
            design_snapshot: if default_design_snapshot.is_file() {
                sync_design_from_file(repo_root, store, &default_design_snapshot)?
            } else {
                DesignSyncReport { prototypes_synced: 0, links_added: 0 }
            },
            scip: upgrade_with_scip_json(repo_root, store, scip_path)?,
            clusters: build_hierarchical_clusters(store)?,
            summaries: generate_deterministic_summaries(store)?,
            capabilities: probe_capabilities(repo_root, store)?,
        })
    })();
    // Last, so that an interrupted run is repeated. After an error too: a broken `product.yaml` or
    // `config.yaml` would otherwise repeat the whole enrichment on every query.
    store.finish_enrichment(&pending)?;
    config?;
    let bundle = bundle?;
    store.mark_changed()?;
    Ok(bundle)
}

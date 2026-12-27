use anyhow::Result;
use codegraph_graph::{
    apply_knowledge_manifest, apply_product_manifest, build_hierarchical_clusters,
    extract_framework_boundaries, generate_deterministic_summaries, load_config,
    probe_capabilities, sync_design_from_file, upgrade_with_scip_json, ClusterReport,
    DesignSyncReport, FrameworkReport, KnowledgeApplyReport, ProductManifestReport,
    ScipUpgradeReport, SummaryReport,
};
use codegraph_parser::{
    extract_design_layer, extract_ui_layer, mine_inline_ticket_tags, CustomDesignPattern,
    DesignExtractConfig, DesignExtractReport, UiExtractReport,
};
use codegraph_store::{CapabilityProfile, GraphStore};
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

/// Runs the full capability-adaptive enrichment pass:
/// framework wiring -> UI affordances -> tier-adaptive prototypes -> inline ticket tags
/// -> product.yaml manifest -> design.json snapshot -> SCIP upgrade -> clustering -> deterministic summaries -> capability probe.
pub fn run_adaptive_enrichment(
    repo_root: &Path,
    store: &mut GraphStore,
    scip_override: Option<&Path>,
) -> Result<EnrichmentBundle> {
    let pending = store.pending_enrichment()?;
    let cfg = load_config(repo_root).unwrap_or_default();
    let framework = extract_framework_boundaries(repo_root, store)?;
    let ui = extract_ui_layer(repo_root, store)?;

    let design_cfg = DesignExtractConfig {
        prototype_dirs: cfg.designs.prototype_dirs,
        custom_url_patterns: cfg
            .designs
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

    let rest = apply_manifests_and_summarize(repo_root, store, scip_override);
    // Last, so that an interrupted run is repeated. After an error too: a broken `product.yaml` would
    // otherwise repeat the whole enrichment on every query.
    store.finish_enrichment(&pending)?;
    let rest = rest?;
    store.mark_changed()?;

    Ok(EnrichmentBundle {
        framework,
        ui,
        design,
        inline_ticket_links,
        product_manifest: rest.product_manifest,
        knowledge: rest.knowledge,
        design_snapshot: rest.design_snapshot,
        scip: rest.scip,
        clusters: rest.clusters,
        summaries: rest.summaries,
        capabilities: rest.capabilities,
    })
}

struct WholeGraphReports {
    product_manifest: ProductManifestReport,
    knowledge: KnowledgeApplyReport,
    design_snapshot: DesignSyncReport,
    scip: ScipUpgradeReport,
    clusters: ClusterReport,
    summaries: SummaryReport,
    capabilities: CapabilityProfile,
}

fn apply_manifests_and_summarize(
    repo_root: &Path,
    store: &mut GraphStore,
    scip_override: Option<&Path>,
) -> Result<WholeGraphReports> {
    let product_manifest = apply_product_manifest(repo_root, store)?;
    let knowledge = apply_knowledge_manifest(repo_root, store)?;

    let default_design_snap = repo_root.join(".codegraph/design.json");
    let design_snapshot = if default_design_snap.is_file() {
        sync_design_from_file(store, &default_design_snap)?
    } else {
        DesignSyncReport {
            prototypes_synced: 0,
            links_added: 0,
        }
    };

    let default_scip = repo_root.join(".codegraph/scip.json");
    let scip_path = scip_override.or_else(|| default_scip.is_file().then_some(default_scip.as_path()));
    let scip = upgrade_with_scip_json(store, scip_path)?;

    let clusters = build_hierarchical_clusters(store)?;
    let summaries = generate_deterministic_summaries(store)?;
    let capabilities = probe_capabilities(repo_root, store)?;

    Ok(WholeGraphReports {
        product_manifest,
        knowledge,
        design_snapshot,
        scip,
        clusters,
        summaries,
        capabilities,
    })
}

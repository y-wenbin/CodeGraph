pub mod capabilities;
pub mod cluster;
pub mod config;
pub mod design_sync;
pub mod export_html;
pub mod framework;
pub mod knowledge;
pub mod lenses;
pub mod policy;
pub mod product_manifest;
pub mod product_queries;
pub mod queries;
mod route_match;
pub mod report;
pub mod scip_bridge;
mod sql_tables;
pub mod summaries;
pub mod tickets;

pub use capabilities::{load_capabilities, probe_capabilities};
pub use cluster::{build_hierarchical_clusters, detect_utility_hubs, ClusterReport};
pub use config::{load_config, CodeGraphConfig, CustomUrlRule, TicketFieldMapping};
pub use design_sync::{
    compute_design_drift, sync_design_from_file, DesignDriftReport, DesignSyncReport,
    StaleImplementation,
};
pub use export_html::{export_offline_html_to_path, render_offline_html, HtmlExportReport};
pub use framework::{extract_framework_boundaries, FrameworkReport};
pub use knowledge::{
    apply_knowledge_manifest, knowledge_for_node, load_knowledge_manifest, review_knowledge_item,
    save_knowledge_manifest, upsert_agent_concept, upsert_agent_link, validate_anchor,
    AgentConcept, AgentLink, KnowledgeApplyReport, KnowledgeManifest, NodeKnowledgeView,
};
pub use lenses::{
    data_erd_map, full_graph_overview, sequence_trace, DataAccessorRef, DataErdMap, DataEventEntry,
    DataTableEntry, FullGraphOverview, OverviewDomainSummary, OverviewEdge, OverviewNode,
    SequenceLifeline, SequenceMessage, SequenceTraceResult,
};
pub use policy::{
    evaluate_policy, load_policy, ForbidPathRule, PolicyCheckReport, PolicyConfig, PolicySummary,
    PolicyViolation,
};
pub use product_manifest::{
    append_product_link, apply_product_manifest, FeatureSpec, ProductManifest,
    ProductManifestReport,
};
pub use product_queries::{
    collect_product_context_for_node, feature_coverage, product_map, ticket_context, trace_ux,
    FeatureCoverageEntry, FeatureCoverageReport, NodeProductContext, ProductMapFeature,
    ProductMapResult, ProductRef, TicketContextResult, UxTraceResult,
};
pub use tickets::{
    sync_tickets_from_custom_cmd, sync_tickets_from_file, sync_tickets_from_github_cli,
    TicketRecord, TicketSyncReport,
};
pub use queries::{
    arch_map, architecture_health, context_pack, detect_file_cycles, ego_graph, full_graph,
    graph_diff_with_health, impact_analysis, module_detail, node_is_hub, resolve_annotation_target,
    resolve_target_node, trace_flow, ArchDomainEntry, ArchMapResult, ArchitectureHealth, ChartFile, ChartNode,
    ChurnHotspot, CoChangeWarning, ContextIntent, ContextItem, ContextPack, EgoGraph, FlowStep,
    FullGraph, GraphDiffHealth, ImpactEntry, ImpactReport, ModuleDetail, TraceFlowResult,
};
pub use report::generate_bounded_markdown_report;
pub use scip_bridge::{
    detect_available_scip_indexers, upgrade_with_scip_json, ScipDocument, ScipIndexJson,
    ScipOccurrence, ScipRelationship, ScipSymbolInfo, ScipUpgradeReport,
};
pub use summaries::{generate_deterministic_summaries, SummaryReport};

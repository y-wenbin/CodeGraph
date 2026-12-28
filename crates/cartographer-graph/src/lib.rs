//! The answers The Cartographer gives about a repository, and the project files and notes that feed them.

mod answer;
mod arch_map;
mod capabilities;
mod cluster;
mod config;
mod context_pack;
mod cycles;
mod data_erd;
mod design_sync;
mod explorer;
mod export_html;
mod framework;
mod health;
mod impact;
pub mod knowledge;
mod markdown;
mod overview;
pub mod policy;
mod product_context;
pub mod product_manifest;
mod product_queries;
mod project_files;
mod report;
mod route_match;
mod scip_bridge;
mod sequence;
mod sql_tables;
mod summaries;
mod targets;
mod tickets;
mod trace;
mod unresolved;
mod yaml_edit;

pub use answer::{
    by_file, clip, drop_empty_fields, fit, json_len, AnswerReason, AnswerStatus, ByFile, LeftOut, ListedSymbol, CHARS_PER_TOKEN,
    MAX_ANSWER_CHARS, MAX_ANSWER_TOKENS,
};
pub use arch_map::{arch_map, ArchDomainEntry, ArchMapResult};
pub use capabilities::probe_capabilities;
pub use cluster::{build_hierarchical_clusters, detect_utility_hubs, node_is_hub, ClusterReport};
pub use config::{config_warning, load_config, CartographerConfig, CustomUrlRule, TicketFieldMapping};
pub use context_pack::{context_pack, ContextIntent, ContextItem, ContextPack, MIN_CONTEXT_TOKENS};
pub use cycles::detect_file_cycles;
pub use data_erd::{data_erd_map, DataAccessorRef, DataErdMap, DataEventEntry, DataTableEntry};
pub use design_sync::{
    compute_design_drift, sync_design_from_file, DesignDriftReport, DesignSyncReport,
    StaleImplementation,
};
pub use explorer::{ego_graph, full_graph, module_detail, ChartFile, ChartNode, EgoGraph, FullGraph, ModuleDetail, MAX_EGO_DEPTH};
pub use export_html::{export_offline_html_to_path, render_offline_html, HtmlExportReport};
pub use framework::{extract_framework_boundaries, FrameworkReport};
pub use health::{architecture_health, graph_diff_with_health, ArchitectureHealth, ChurnHotspot, GraphDiffHealth};
pub use impact::{impact_analysis, CoChangeWarning, ImpactEntry, ImpactReport, DEFAULT_IMPACT_LIMIT};
pub use knowledge::{
    anchored_outside_symbols, apply_knowledge_manifest, knowledge_for_node, load_knowledge_manifest, pin_annotation, review_knowledge_item,
    save_knowledge_manifest, sync_annotations, upsert_agent_concept, upsert_agent_link, validate_anchor,
    AgentConcept, AgentLink, Anchor, Evidence, KnowledgeApplyReport, KnowledgeManifest, NewConcept, NewLink,
    NodeKnowledgeView, NoteStatus, PinnedNote, Reason,
};
pub use markdown::{markdown_code, markdown_text};
pub use overview::{
    full_graph_overview, FullGraphOverview, OverviewDomainSummary, OverviewEdge, OverviewNode, MAX_OVERVIEW_NODES,
    MIN_OVERVIEW_NODES,
};
pub use policy::{
    evaluate_policy, load_policy, ForbidPathCheck, ForbidPathRule, PolicyCheckReport, PolicyConfig, PolicySummary,
    PolicyViolation,
};
pub use product_context::{collect_product_context, collect_product_context_for_node, NodeProductContext, ProductRef};
pub use product_manifest::{
    append_product_link, apply_product_manifest, FeatureSpec, ProductManifest,
    ProductManifestReport,
};
pub use product_queries::{
    feature_coverage, product_map, ticket_context, trace_ux,
    FeatureCoverageEntry, FeatureCoverageReport, ProductMapFeature,
    ProductMapResult, TicketContextResult, UxTraceResult,
};
pub use project_files::{lock_file, lock_project_files, project_file_problems, replace_file, with_suffix};
pub use report::generate_bounded_markdown_report;
pub use scip_bridge::{
    detect_available_scip_indexers, upgrade_with_scip_json, ScipDocument, ScipIndexJson,
    ScipOccurrence, ScipRelationship, ScipSymbolInfo, ScipUpgradeReport,
};
pub use sequence::{sequence_trace, SequenceLifeline, SequenceMessage, SequenceParticipant, SequenceTraceResult};
pub use summaries::{generate_deterministic_summaries, SummaryReport};
pub use targets::{
    locate, resolve_target, Located, MatchedBy, ResolvedTarget, SearchHit, TargetCandidate, TargetMatch, UnresolvedStatus, UnresolvedTarget,
};
pub use tickets::{
    sync_tickets_from_custom_cmd, sync_tickets_from_file, sync_tickets_from_github_cli,
    TicketRecord, TicketSyncReport,
};
pub use trace::{trace_flow, FlowStep, TraceCoverage, TraceFlowResult};
pub use unresolved::UnresolvedCalls;

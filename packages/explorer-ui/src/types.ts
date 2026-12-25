export interface GraphNode {
  id: string;
  kind: string;
  name: string;
  qualified_name: string;
  file_path: string;
  start_line: number;
  end_line: number;
  signature: string;
  docstring: string;
  summary: string;
  community_id: string | null;
  metrics_json: string;
}

export interface GraphEdge {
  src_id: string;
  dst_id: string;
  kind: string;
  provenance: string;
  confidence: number;
  line: number;
  metadata_json: string;
}

export interface Community {
  id: string;
  parent_id: string | null;
  level: number;
  name: string;
  summary: string;
  cohesion: number;
  node_count: number;
}

export interface Annotation {
  id: string;
  target_id: string;
  author: string;
  kind: string;
  body: string;
  updated_at: number;
}

export interface ArchDomainEntry {
  id: string;
  name: string;
  level: number;
  node_count: number;
  cohesion: number;
  summary: string;
  entry_points: string[];
}

export interface InterDomainEdge {
  from: string;
  to: string;
  count: number;
}

export interface ArchMapResult {
  level: string;
  total_files: number;
  total_nodes: number;
  total_edges: number;
  domains: ArchDomainEntry[];
  inter_domain_edges: InterDomainEdge[];
  utility_hubs: string[];
  circular_dependencies: string[][];
}

export interface ModuleDetail {
  community: Community;
  child_modules: Community[];
  nodes: GraphNode[];
  edges: GraphEdge[];
}

export interface ProductRef {
  id: string;
  name: string;
  kind: string;
  provider?: string;
  url?: string;
  status?: string;
}

export interface NodeProductContext {
  features?: ProductRef[];
  prototypes?: ProductRef[];
  ui_elements?: ProductRef[];
  tickets?: ProductRef[];
  feature_flags?: ProductRef[];
}

export interface CapabilityProfile {
  languages: string[];
  has_git: boolean;
  has_ui_layer: boolean;
  ui_frameworks: string[];
  has_product_manifest: boolean;
  has_custom_config: boolean;
  ticket_sources: string[];
  design_sources: string[];
  available_scip_indexers: string[];
  counts: Record<string, number>;
}

export interface ProductMapFeature {
  id: string;
  name: string;
  summary: string;
  prototypes: ProductRef[];
  ui_elements: ProductRef[];
  tickets: ProductRef[];
  flags: string[];
  code_node_count: number;
}

export interface ProductMapResult {
  status: string;
  features: ProductMapFeature[];
  prototypes: ProductRef[];
  ui_surfaces: ProductRef[];
  tickets: ProductRef[];
}

export interface UxTraceResult {
  entry_id: string;
  entry_name: string;
  entry_kind: string;
  entry_location: string;
  linked_prototypes: ProductRef[];
  linked_features: ProductRef[];
  e2e_tests: ProductRef[];
  steps: FlowStep[];
}

export interface StaleImplementation {
  prototype_id: string;
  prototype_name: string;
  provider: string;
  prototype_updated_ts: number;
  code_node_id: string;
  code_file: string;
  code_last_modified_ts: number;
}

export interface DesignDriftReport {
  status: string;
  stale_implementations: StaleImplementation[];
  unlinked_ui_surfaces: string[];
  unimplemented_prototypes: string[];
}

export interface AgentConcept {
  id: string;
  kind: string;
  name: string;
  summary: string;
  rationale: string;
  source_file: string;
  line: number;
  verified_commit: string;
  author: string;
  approved: boolean;
  stale: boolean;
  stale_reason: string;
  updated_at: number;
}

export interface AgentLink {
  id: string;
  src_id: string;
  dst_id: string;
  kind: string;
  rationale: string;
  source_file: string;
  line: number;
  verified_commit: string;
  author: string;
  approved: boolean;
  stale: boolean;
  stale_reason: string;
  updated_at: number;
}

export interface NodeKnowledgeView {
  concepts: AgentConcept[];
  links: AgentLink[];
}

export interface KnowledgeManifest {
  version: number;
  concepts: AgentConcept[];
  links: AgentLink[];
}

export interface EgoGraphResponse {
  center: GraphNode;
  nodes: GraphNode[];
  edges: GraphEdge[];
  annotations: Annotation[];
  product_context?: NodeProductContext | null;
  agent_knowledge?: NodeKnowledgeView | null;
}

export interface LocateHit {
  node: GraphNode;
  score: number;
}

export interface ImpactEntry {
  node_id: string;
  name: string;
  kind: string;
  location: string;
  depth: number;
  via_kind: string;
}

export interface CoChangeWarning {
  source_file: string;
  coupled_file: string;
  confidence: number;
  metadata_json: string;
}

export interface ImpactReport {
  targets: string[];
  max_depth: number;
  affected_symbols: ImpactEntry[];
  affected_files: string[];
  tests_to_run: ImpactEntry[];
  git_co_change_warnings: CoChangeWarning[];
}

export interface FlowStep {
  depth: number;
  from_id: string;
  to_id: string;
  to_name: string;
  to_kind: string;
  to_location: string;
  edge_kind: string;
  provenance: string;
}

export interface TraceFlowResult {
  entry_id: string;
  entry_name: string;
  entry_location: string;
  steps: FlowStep[];
}

export interface ChurnHotspot {
  file_path: string;
  lang: string;
  loc: number;
  git_churn: number;
  symbol_count: number;
}

export interface ArchitectureHealth {
  circular_dependencies: string[][];
  utility_hubs: string[];
  untested_symbols: GraphNode[];
  churn_hotspots: ChurnHotspot[];
}

export interface SourceLine {
  num: number;
  text: string;
}

export interface SourceSlice {
  path: string;
  total_lines: number;
  start_line: number;
  end_line: number;
  lines: SourceLine[];
}

export interface StatsResponse {
  stats: {
    files: number;
    nodes: number;
    edges: number;
    communities: number;
    annotations: number;
    journal_mode: string;
    by_provenance: Record<string, number>;
  };
  git_head: string;
  revision: number;
  repo: string;
}

export interface FullGraph {
  communities: Community[];
  nodes: Array<{
    id: string;
    kind: string;
    name: string;
    file: string;
    line: number;
    end: number;
    module: string | null;
    hub: boolean;
  }>;
  /** `[source index, target index, kind, provenance]` */
  edges: Array<[number, number, string, string]>;
  files: Array<{ path: string; lang: string; loc: number; churn: number }>;
}

export interface RepoEntry {
  repo_id: string;
  repo_name: string;
  repo_root: string;
  files_count: number;
  nodes_count: number;
  last_indexed_at: number;
}

export interface ReposResponse {
  active_repo_id: string;
  active_repo_root: string;
  repos: RepoEntry[];
}

export interface Snapshot {
  name: string;
  git_head: string;
  created_at: number;
}

export interface GitRefEntry {
  name: string;
  sha: string;
  label: string;
}

export interface SnapshotEdge {
  src_id: string;
  dst_id: string;
  kind: string;
  provenance: string;
}

export interface PrWalkthroughSummary {
  base_ref: string;
  head_ref: string;
  changed_files: string[];
  added_files: string[];
  deleted_files: string[];
  new_cycles: string[][];
  resolved_cycles: string[][];
  tests_to_run: ImpactEntry[];
  affected_ui_elements: ProductRef[];
  affected_prototypes: ProductRef[];
  affected_features: ProductRef[];
  related_tickets: ProductRef[];
  git_co_change_warnings: CoChangeWarning[];
}

export interface GraphDiff {
  diff: {
    base: string;
    head: string;
    added_edges: SnapshotEdge[];
    removed_edges: SnapshotEdge[];
  };
  circular_dependencies: string[][];
  walkthrough?: PrWalkthroughSummary;
}

export interface FeatureCoverage {
  status: string;
  features: Array<{
    feature_id: string;
    feature_name: string;
    code_symbols: number;
    ui_elements: number;
    prototypes: number;
    tickets: number;
    flags: string[];
    unit_tests: number;
    e2e_tests: number;
  }>;
  orphaned_feature_flags: string[];
  unmapped_ui_elements: string[];
}

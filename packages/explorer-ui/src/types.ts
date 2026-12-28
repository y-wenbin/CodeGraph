/** The answers of the HTTP API, with the fields that the Explorer reads. `api.ts` has already flattened their lists by file. */

import type { Listed } from "./lists";

export interface GraphNode {
  id: string;
  kind: string;
  name: string;
  file_path: string;
  start_line: number;
  end_line: number;
  signature: string;
  docstring: string;
  summary: string;
}

export interface GraphEdge {
  src_id: string;
  dst_id: string;
  kind: string;
  provenance: string;
  confidence: number;
  line: number;
}

export interface Community {
  id: string;
  parent_id: string | null;
  level: number;
  name: string;
  summary: string;
}

export interface Annotation {
  id: string;
  target_id: string;
  author: string;
  kind: string;
  body: string;
  updated_at: number;
}

export interface ProductRef {
  id: string;
  name: string;
  kind: string;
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
  has_git: boolean;
  counts: Record<string, number>;
}

export interface ProductMapResult {
  prototypes: ProductRef[];
}

export interface UxTraceResult extends Completeness {
  entry_id: string;
  entry_name: string;
  entry_location: string;
  linked_prototypes: ProductRef[];
  e2e_tests: ProductRef[];
  steps: FlowStep[];
}

export interface StaleImplementation {
  prototype_id: string;
}

export interface DesignDriftReport {
  status: string;
  stale_implementations: StaleImplementation[];
}

/** What an agent wrote down, and whether the code still reads as it did then. */
export interface AgentNote {
  id: string;
  kind: string;
  why?: string;
  rejected?: string;
  if_broken?: string;
  /** Where the reason comes from, such as a ticket. */
  source?: string;
  source_file: string;
  line: number;
  verified_commit: string;
  author: string;
  approved: boolean;
  stale: boolean;
  stale_reason: string;
  updated_at: number;
}

export interface AgentConcept extends AgentNote {
  name: string;
  summary: string;
}

export interface AgentLink extends AgentNote {
  src_id: string;
  dst_id: string;
}

export interface NodeKnowledgeView {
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

/** What the server says when a name stands for no symbol, or for more than one. */
export interface Unresolved {
  status: "not_found" | "ambiguous";
  requested: string;
  candidates: Array<{ id: string; name: string; kind: string; location: string }>;
  candidates_total: number;
}

export interface LocateHit extends Listed {
  score: number;
}

export interface ImpactEntry extends Listed {
  depth: number;
  via_kind: string;
  /** For tests: the names between the subject and the test, nearest to the subject first. */
  path?: string[];
}

export interface CoChangeWarning {
  source_file: string;
  coupled_file: string;
  confidence: number;
}

export interface AnswerReason {
  code: string;
  /** A full sentence. */
  message: string;
}

/** What a report says about its own gaps. */
export interface Completeness {
  status: string;
  /** Why `status` is `partial`. */
  reasons?: AnswerReason[];
  /** Entries a limit left out, by list. */
  omitted?: Record<string, number>;
}

export interface ImpactReport extends Completeness {
  targets: string[];
  /** Symbols inside the targets, such as the methods of a class, that count as targets too. */
  members_included?: number;
  max_depth: number;
  /** How far tests were searched, which can be further than `max_depth`. */
  tests_max_depth?: number;
  affected_symbols: ImpactEntry[];
  affected_files: string[];
  tests_to_run: ImpactEntry[];
  /** Set whenever `tests_to_run` is empty. */
  no_tests_reason?: AnswerReason;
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

export interface TraceFlowResult extends Completeness {
  entry_id: string;
  entry_name: string;
  entry_location: string;
  steps: FlowStep[];
}

export interface ChurnHotspot {
  file_path: string;
  loc: number;
  git_churn: number;
  symbol_count: number;
}

export interface ArchitectureHealth {
  circular_dependencies: string[][];
  churn_hotspots: ChurnHotspot[];
}

export interface SourceLine {
  num: number;
  text: string;
}

export interface SourceSlice {
  path: string;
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
}

export interface ReposResponse {
  active_repo_id: string;
  repos: RepoEntry[];
}

export interface Snapshot {
  name: string;
  git_head: string;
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

export interface PrWalkthroughSummary extends Completeness {
  changed_files: string[];
  new_cycles: string[][];
  resolved_cycles: string[][];
  tests_to_run: ImpactEntry[];
  affected_ui_elements: ProductRef[];
  affected_prototypes: ProductRef[];
  affected_features: ProductRef[];
  related_tickets: ProductRef[];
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

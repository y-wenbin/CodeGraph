import type { Community, FullGraph } from "./types";

/** Five families. Colour and shape both carry the family, so neither is needed alone. */
export type Group = "code" | "interface" | "contract" | "product" | "data" | "test";

const GROUPS: Record<string, Group> = {
  function: "code",
  method: "code",
  class: "code",
  struct: "code",
  interface: "code",
  trait: "code",
  enum: "code",
  concept: "code",
  file: "code",
  module: "code",
  domain: "code",
  ui_surface: "interface",
  ui_element: "interface",
  prototype: "interface",
  design_component: "interface",
  route: "contract",
  event: "contract",
  feature: "product",
  ticket: "product",
  feature_flag: "product",
  requirement: "product",
  table: "data",
  test: "test",
};

export const GROUP_LABEL: Record<Group, string> = {
  code: "Code",
  interface: "Interface and design",
  contract: "Routes and events",
  product: "Features and tickets",
  data: "Tables",
  test: "Tests",
};

export const groupOf = (kind: string): Group => GROUPS[kind] ?? "code";

const KIND_LABEL: Record<string, string> = {
  ui_surface: "Screen",
  ui_element: "Control",
  design_component: "Design component",
  feature_flag: "Feature flag",
};

export function kindLabel(kind: string): string {
  return KIND_LABEL[kind] ?? kind.charAt(0).toUpperCase() + kind.slice(1).replace(/_/g, " ");
}

/** Reads as a sentence: "<source> calls <target>" and "<target> is called by <source>". */
const VERBS: Record<string, [out: string, into: string]> = {
  CALLS: ["Calls", "Called by"],
  CONTAINS: ["Contains", "Inside"],
  IMPORTS: ["Imports", "Imported by"],
  EXTENDS: ["Extends", "Extended by"],
  IMPLEMENTS: ["Implements", "Implemented by"],
  USES: ["Uses", "Used by"],
  TESTS: ["Tests", "Tested by"],
  CO_CHANGES_WITH: ["Changes with", "Changes with"],
  EXPOSES_ROUTE: ["Exposes", "Exposed by"],
  CALLS_ROUTE: ["Requests", "Requested by"],
  HANDLED_BY: ["Handled by", "Handles"],
  READS_TABLE: ["Reads", "Read by"],
  WRITES_TABLE: ["Writes", "Written by"],
  PUBLISHES_EVENT: ["Publishes", "Published by"],
  SUBSCRIBES_EVENT: ["Listens to", "Heard by"],
  RATIONALE_FOR: ["Explains", "Explained by"],
  IMPLEMENTS_FEATURE: ["Part of", "Built from"],
  DESIGNED_IN: ["Designed in", "Design for"],
  TOKENS_FROM: ["Styled by", "Styles"],
  CONTAINS_UI: ["Shows", "Shown on"],
  TRIGGERS: ["Triggers", "Triggered by"],
  TRACKED_BY: ["Tracked by", "Tracks"],
  GATED_BY: ["Gated by", "Gates"],
  SPECIFIED_BY: ["Specified by", "Specifies"],
  VERIFIED_BY_E2E: ["Checks", "Checked by"],
  RELATED: ["Related to", "Related to"],
};

export function verb(kind: string, direction: "out" | "in" = "out"): string {
  const pair = VERBS[kind];
  if (!pair) return kind.toLowerCase().replace(/_/g, " ");
  return direction === "out" ? pair[0] : pair[1];
}

/** Solid lines are facts read from source; dashed lines are CodeGraph's best guess or agent-authored links. */
export const isInferred = (provenance: string | undefined): boolean =>
  provenance === "INFERRED" ||
  provenance === "AMBIGUOUS" ||
  provenance === "GIT_OBSERVED" ||
  provenance === "AGENT_INFERRED";

export type ProvenanceLayer = "compiler" | "ast" | "framework" | "product" | "agent";

export const PROVENANCE_LAYERS: ProvenanceLayer[] = [
  "compiler",
  "ast",
  "framework",
  "product",
  "agent",
];

export const PROVENANCE_LAYER_LABEL: Record<ProvenanceLayer, string> = {
  compiler: "Compiler",
  ast: "AST",
  framework: "Framework",
  product: "Product",
  agent: "Agent",
};

export function provenanceLayerOf(provenance: string): ProvenanceLayer {
  switch (provenance) {
    case "COMPILER_VERIFIED":
      return "compiler";
    case "FRAMEWORK_RULE":
      return "framework";
    case "PRODUCT_MANIFEST":
    case "DESIGN_SYNC":
    case "TICKET_SYNC":
    case "HUMAN_ANNOTATED":
      return "product";
    case "AGENT_INFERRED":
      return "agent";
    default:
      return "ast";
  }
}

export function provenanceBit(layer: ProvenanceLayer): number {
  return 1 << PROVENANCE_LAYERS.indexOf(layer);
}

export function provenanceLabel(provenance: string): string {
  switch (provenance) {
    case "COMPILER_VERIFIED":
      return "Verified by the compiler";
    case "AST_EXTRACTED":
    case "UI_EXTRACTED":
      return "Read from source";
    case "FRAMEWORK_RULE":
      return "Matched a framework rule";
    case "DESIGN_SYNC":
      return "Linked from design";
    case "TICKET_SYNC":
      return "Linked from a ticket";
    case "PRODUCT_MANIFEST":
      return "Declared in product.yaml";
    case "GIT_OBSERVED":
      return "Seen changing together in git";
    case "AGENT_INFERRED":
      return "Added by an agent (commit-verified)";
    case "HUMAN_ANNOTATED":
      return "Added or approved by a person";
    default:
      return "Inferred, not confirmed";
  }
}

export interface ModelNode {
  index: number;
  id: string;
  kind: string;
  group: Group;
  name: string;
  file: string;
  line: number;
  module: string | null;
  hub: boolean;
  /** Links in, not counting tests or the file that contains it. */
  fanIn: number;
  fanOut: number;
  tests: number;
  churn: number;
  loc: number;
}

export interface ModelEdge {
  src: number;
  dst: number;
  kind: string;
  provenance: string;
}

export interface Model {
  nodes: ModelNode[];
  edges: ModelEdge[];
  byId: Map<string, ModelNode>;
  out: number[][];
  into: number[][];
  domains: Community[];
  modules: Map<string, Community>;
  files: FullGraph["files"];
  /** Domain id of a node, or null if it was never clustered. */
  domainOf: (node: ModelNode) => string | null;
}

/** Files and modules are drawn as land, not as marks. */
export const isMark = (n: { kind: string }): boolean => n.kind !== "file" && n.kind !== "module";

export function buildModel(graph: FullGraph): Model {
  const churn = new Map(graph.files.map((f) => [f.path, f.churn]));
  const nodes: ModelNode[] = graph.nodes.map((n, index) => ({
    index,
    id: n.id,
    kind: n.kind,
    group: groupOf(n.kind),
    name: n.name,
    file: n.file,
    line: n.line,
    module: n.module,
    hub: n.hub,
    fanIn: 0,
    fanOut: 0,
    tests: 0,
    churn: churn.get(n.file) ?? 0,
    loc: Math.max(1, n.end - n.line + 1),
  }));
  const out: number[][] = nodes.map(() => []);
  const into: number[][] = nodes.map(() => []);
  const edges: ModelEdge[] = [];
  for (const [src, dst, kind, provenance] of graph.edges) {
    const i = edges.length;
    edges.push({ src, dst, kind, provenance });
    out[src].push(i);
    into[dst].push(i);
    if (kind === "CONTAINS" || src === dst) continue;
    if (kind === "TESTS" || kind === "VERIFIED_BY_E2E") {
      // Both run from the test to the thing it exercises.
      nodes[dst].tests++;
    } else {
      nodes[src].fanOut++;
      nodes[dst].fanIn++;
    }
  }
  const modules = new Map(graph.communities.filter((c) => c.level > 0).map((c) => [c.id, c]));
  const domains = graph.communities.filter((c) => c.level === 0);
  const domainIds = new Set(domains.map((d) => d.id));
  return {
    nodes,
    edges,
    byId: new Map(nodes.map((n) => [n.id, n])),
    out,
    into,
    domains,
    modules,
    files: graph.files,
    domainOf: (n) => {
      if (n.module === null) return null;
      if (domainIds.has(n.module)) return n.module;
      return modules.get(n.module)?.parent_id ?? null;
    },
  };
}

/** `crates/codegraph-store` reads as `codegraph-store` on the map; the full path is in the inspector. */
export function shortName(name: string): string {
  const parts = name.split("/").filter(Boolean);
  return parts[parts.length - 1] ?? name;
}

const TESTABLE = new Set(["function", "method", "class", "struct"]);

/** Mirrors `architecture_health` in Rust, without its 50-row cap, so counts are the real totals. */
export function untested(model: Model): ModelNode[] {
  return model.nodes
    .filter((n) => TESTABLE.has(n.kind) && n.tests === 0 && !n.hub)
    .sort((a, b) => b.fanIn - a.fanIn || a.name.localeCompare(b.name));
}

/** Good places to start when nothing is selected: the symbols that reach furthest. */
/** The parser falls back to the tag when a control has no label. That tells a newcomer nothing. */
const UNNAMED = /^(a|button|dialog|div|form|input|select|textarea)$/;

export function suggestions(model: Model, limit = 6): ModelNode[] {
  const rank = (n: ModelNode) =>
    n.group === "interface" || n.kind === "route" ? 1000 + n.fanOut : n.fanOut * 2 + n.fanIn;
  return model.nodes
    .filter((n) => isMark(n) && n.group !== "test" && n.group !== "product" && n.fanOut > 0 && !UNNAMED.test(n.name))
    .sort((a, b) => rank(b) - rank(a) || a.name.localeCompare(b.name))
    .slice(0, limit);
}

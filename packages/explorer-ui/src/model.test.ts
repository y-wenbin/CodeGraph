import { describe, expect, it } from "vitest";
import { elevationOf } from "./chart/elevation";
import { buildModel, dataStores, isInferred, mostUsed, partsOf, provenanceLayerOf, restingOnInference, suggestions, untested, untestedByModule, verb } from "./model";
import type { FullGraph } from "./types";

const node = (id: string, kind: string) => ({ id, kind, name: id, file: "a.ts", line: 1, end: 9, module: null, hub: false });
const graph: FullGraph = {
  communities: [],
  files: [],
  nodes: [node("save", "function"), node("pay", "ui_element"), node("unit", "test"), node("e2e", "test"), node("bare", "function")],
  edges: [
    [2, 0, "TESTS", "AST_EXTRACTED"],
    [3, 1, "VERIFIED_BY_E2E", "UI_EXTRACTED"],
    [1, 0, "CALLS", "AST_EXTRACTED"],
    [4, 0, "CALLS", "AST_EXTRACTED"],
  ],
};

describe("model", () => {
  const model = buildModel(graph);
  const at = (id: string) => model.byId.get(id)!;

  it("credits unit and end-to-end tests to what they exercise, not to the test", () => {
    expect([at("save").tests, at("pay").tests, at("unit").tests, at("e2e").tests]).toEqual([1, 1, 0, 0]);
  });

  it("keeps tests out of the count of dependents", () => {
    expect(at("save").fanIn).toBe(2);
    expect(at("pay").fanIn).toBe(0);
  });

  it("lists only code that no test calls", () => {
    expect(untested(model).map((n) => n.id)).toEqual(["bare"]);
  });

  it("counts per module how much code no test calls", () => {
    const nodes = graph.nodes.map((n) => ({ ...n, module: n.kind === "function" ? "m" : null }));
    expect(untestedByModule(buildModel({ ...graph, nodes }))).toEqual([{ id: "m", name: "m", bare: 1, total: 2 }]);
  });

  it("lists who writes and reads each table and event once, the busiest first", () => {
    const stores = dataStores(buildModel({
      ...graph,
      nodes: [node("save", "function"), node("quiet", "table"), node("orders", "table"), node("paid", "event")],
      edges: [
        [0, 2, "WRITES_TABLE", "AST_EXTRACTED"],
        [0, 2, "WRITES_TABLE", "INFERRED"],
        [0, 2, "READS_TABLE", "AST_EXTRACTED"],
        [0, 3, "SUBSCRIBES_EVENT", "AST_EXTRACTED"],
        [0, 1, "RELATED", "AST_EXTRACTED"],
      ],
    }));
    expect(stores.map((s) => [s.id, s.writers, s.readers])).toEqual([["orders", ["save"], ["save"]], ["paid", [], ["save"]], ["quiet", [], []]]);
  });

  it("suggests starting points with real names", () => {
    const nodes = [...graph.nodes, node("button", "ui_element")];
    const more = buildModel({ ...graph, nodes, edges: [...graph.edges, [5, 0, "CALLS", "AST_EXTRACTED"]] });
    expect(suggestions(more).map((n) => n.id)).toEqual(["pay", "bare"]);
  });

  it("ranks the most used code, counting neither tests nor guesses", () => {
    const more = buildModel({ ...graph, edges: [...graph.edges, [0, 4, "CALLS", "INFERRED"]] });
    expect(mostUsed(more, 3).map((u) => [u.node.id, u.users])).toEqual([["save", 2]]);
  });

  it("carries doubt outward from an inferred link, unless a solid path also exists", () => {
    const chain = buildModel({
      ...graph,
      nodes: ["subject", "guess", "behind", "both"].map((id) => node(id, "function")),
      edges: [
        [1, 0, "CALLS", "INFERRED"],
        [2, 1, "CALLS", "AST_EXTRACTED"],
        [3, 1, "CALLS", "AST_EXTRACTED"],
        [3, 0, "CALLS", "AST_EXTRACTED"],
      ],
    });
    const reached = [{ node_id: "behind", depth: 2 }, { node_id: "both", depth: 1 }, { node_id: "guess", depth: 1 }, { node_id: "unknown", depth: 1 }];
    expect([...restingOnInference(chain, "subject", reached)].sort()).toEqual(["behind", "guess"]);
  });

  it("follows a route to the code behind it", () => {
    const routed = buildModel({
      ...graph,
      nodes: [node("handler", "function"), node("route", "route"), node("caller", "function"), node("note", "concept")],
      edges: [[0, 1, "EXPOSES_ROUTE", "INFERRED"], [2, 1, "CALLS_ROUTE", "FRAMEWORK_RULE"], [3, 0, "RATIONALE_FOR", "AGENT_INFERRED"]],
    });
    expect([...restingOnInference(routed, "handler", [{ node_id: "route", depth: 1 }, { node_id: "caller", depth: 2 }])]).toEqual(["route", "caller"]);
    expect(routed.byId.get("handler")!.fanIn).toBe(0);
  });

  it("finds the code a feature is built from", () => {
    const feature = buildModel({ ...graph, nodes: [...graph.nodes, node("checkout", "feature")], edges: [[0, 5, "IMPLEMENTS_FEATURE", "PRODUCT_MANIFEST"], [1, 5, "IMPLEMENTS_FEATURE", "PRODUCT_MANIFEST"]] });
    expect(partsOf(feature, "checkout").map((n) => n.id)).toEqual(["pay", "save"]);
    expect(partsOf(feature, "save")).toEqual([]);
  });

  it("reads correctly from both ends of a link", () => {
    expect(verb("VERIFIED_BY_E2E", "in")).toBe("Checked by");
    expect(verb("CALLS", "out")).toBe("Calls");
    expect(verb("CONSTRUCTED_BY", "in")).toBe("Constructs");
    expect(verb("SOMETHING_NEW")).toBe("something new");
  });

  it("classifies AGENT_INFERRED as agent provenance layer and inferred", () => {
    expect(provenanceLayerOf("AGENT_INFERRED")).toBe("agent");
    expect(isInferred("AGENT_INFERRED")).toBe(true);
    expect(provenanceLayerOf("COMPILER_VERIFIED")).toBe("compiler");
    expect(provenanceLayerOf("FRAMEWORK_RULE")).toBe("framework");
  });

  it("weighs dependents, churn, untested risk, and hub dampening in elevationOf", () => {
    const base = {
      index: 0,
      id: "fn::a",
      kind: "function",
      group: "code" as const,
      name: "a",
      file: "a.ts",
      line: 1,
      module: null,
      hub: false,
      fanIn: 8,
      fanOut: 2,
      tests: 2,
      churn: 0,
      loc: 20,
    };
    const tested = elevationOf(base);
    const untestedSym = elevationOf({ ...base, tests: 0 });
    const hubSym = elevationOf({ ...base, hub: true });
    const highChurn = elevationOf({ ...base, churn: 20 });
    const flat = elevationOf({ ...base, fanIn: 0, churn: 0 });
    expect(flat).toBe(0);
    expect(untestedSym).toBeGreaterThan(tested);
    expect(highChurn).toBeGreaterThan(tested);
    expect(hubSym).toBeLessThan(tested);
  });
});

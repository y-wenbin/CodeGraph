import { describe, expect, it } from "vitest";
import { elevationOf } from "./chart/elevation";
import { buildModel, isInferred, provenanceLayerOf, suggestions, untested, verb } from "./model";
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

  it("suggests starting points with real names", () => {
    const nodes = [...graph.nodes, node("button", "ui_element")];
    const more = buildModel({ ...graph, nodes, edges: [...graph.edges, [5, 0, "CALLS", "AST_EXTRACTED"]] });
    expect(suggestions(more).map((n) => n.id)).toEqual(["pay", "bare"]);
  });

  it("reads correctly from both ends of a link", () => {
    expect(verb("VERIFIED_BY_E2E", "in")).toBe("Checked by");
    expect(verb("CALLS", "out")).toBe("Calls");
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

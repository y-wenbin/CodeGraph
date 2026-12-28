import { describe, expect, it } from "vitest";
import { changesConclusion, flowConclusion, impactConclusion, reachedBy, unresolvedConclusion } from "./conclusions";
import type { FlowStep, ImpactEntry, SnapshotEdge } from "./types";

const step = (to: string, to_kind: string, edge_kind: string, more: Partial<FlowStep> = {}): FlowStep => ({
  depth: 1, from_id: "pay", to_id: to, to_name: to, to_kind, to_location: "a.ts:1", edge_kind, provenance: "AST_EXTRACTED", ...more,
});
const calls = (to: string, more?: Partial<FlowStep>) => step(to, "function", "CALLS", more);
const flow = (steps: FlowStep[], more: Partial<Parameters<typeof flowConclusion>[0]> = {}) =>
  flowConclusion({ entry: { id: "pay", name: "Pay Now" }, steps, packageOf: (id) => (id.startsWith("web") ? "web" : "api"), ...more });

describe("flow", () => {
  it("counts what runs and names what it touches", () => {
    expect(flow([
      calls("webPay"),
      step("POST /orders", "route", "CALLS_ROUTE"),
      calls("save"),
      step("orders", "table", "WRITES_TABLE"),
      step("stock", "table", "READS_TABLE"),
    ])).toBe("`Pay Now` reaches 2 functions across 2 packages, requests `POST /orders`, writes to `orders` and reads `stock`.");
  });

  it("counts a symbol once however many paths lead to it, and never itself", () => {
    expect(flow([calls("save"), calls("save", { from_id: "retry" }), calls("pay")])).toBe("`Pay Now` reaches 1 function.");
  });

  it("only calls them functions when they all are", () => {
    expect(flow([calls("save"), step("Cart", "class", "CALLS")])).toBe("`Pay Now` reaches 2 symbols.");
  });

  it("does not count packages it cannot place", () => {
    expect(flow([calls("webPay"), calls("lost")], { packageOf: (id) => (id === "lost" ? null : "web") })).toBe("`Pay Now` reaches 2 functions.");
  });

  it("names up to three things, then counts the rest", () => {
    const writes = (n: number) => flow(["a", "b", "c", "d"].slice(0, n).map((t) => step(t, "table", "WRITES_TABLE")));
    expect(writes(3)).toBe("`Pay Now` writes to `a`, `b` and `c`.");
    expect(flow([step("x1", "ui_element", "CONTAINS_UI", { to_name: "Approve" }), step("x2", "ui_element", "CONTAINS_UI", { to_name: "Approve" })])).toBe("`Pay Now` shows `Approve`.");
    expect(writes(4)).toBe("`Pay Now` writes to `a`, `b` and 2 more.");
  });

  it("keeps a list inside a list readable", () => {
    expect(flow([step("a", "table", "WRITES_TABLE"), step("b", "table", "WRITES_TABLE"), step("c", "table", "READS_TABLE")])).toBe("`Pay Now` writes to `a` and `b`, and reads `c`.");
  });

  it("says when links are inferred, and gives the reasons of a partial trace after what it found", () => {
    const steps = [calls("a", { provenance: "INFERRED" }), calls("b", { depth: 6 })];
    const found = "`Pay Now` reaches 2 functions. 1 of 2 links is inferred, not read from source.";
    expect(flow(steps, { gaps: { status: "complete" } })).toBe(found);
    const reasons = [
      { code: "depth_limit_reached", message: "More steps lie beyond depth 6." },
      { code: "shared_helpers_skipped", message: "Widely used functions on the way are left out, with what they lead to: 1." },
    ];
    expect(flow(steps, { gaps: { status: "partial", reasons } })).toBe(`${found} ${reasons[0].message} ${reasons[1].message}`);
    expect(flow([], { gaps: { status: "partial", reasons } })).toBe(`No step to show from \`Pay Now\`. ${reasons[0].message} ${reasons[1].message}`);
  });

  it("speaks for the index, not the code, when it finds nothing", () => {
    expect(flow([])).toBe("The index holds nothing that `Pay Now` calls or uses.");
    expect(flow([], { gaps: { status: "partial" } })).toBe("No step to show from `Pay Now`. This result is partial, so there may be more.");
    const reasons = [{ code: "scope_matches_nothing", message: "Nothing is called `Pay Now`." }];
    expect(flow([], { gaps: { status: "not_found", reasons } })).toBe("The graph has no flow for `Pay Now`. Nothing is called `Pay Now`.");
  });

  it("still says something about links it has no words for", () => {
    expect(flow([step("x", "ticket", "SOMETHING_NEW")])).toBe("`Pay Now` leads to 1 linked item.");
  });

  it("keeps a backtick in a name from breaking the sentence", () => {
    expect(flow([calls("save")], { entry: { id: "pay", name: "GET `/a`" } })).toBe("`GET /a` reaches 1 function.");
  });
});

const entry = (node_id: string, via_kind = "CALLS"): ImpactEntry => ({ node_id, name: node_id, kind: "function", location: "a.ts:1", depth: 1, via_kind });
const impact = (more: Partial<Parameters<typeof impactConclusion>[0]>) =>
  impactConclusion({ name: "save", depth: 3, reached: [], tests: 0, unsure: 0, moduleOf: (id) => id[0], ...more });

describe("impact", () => {
  it("counts symbols and tests apart, without the subject and files", () => {
    const affected = [entry("save"), entry("a1"), entry("b1"), { ...entry("t1"), kind: "test" }, { ...entry("f1"), kind: "file" }];
    const { symbols, tests } = reachedBy("save", affected);
    expect([symbols, tests].map((list) => list.map((a) => a.node_id))).toEqual([["a1", "b1"], ["t1"]]);
  });

  it("counts callers, modules and tests", () => {
    expect(impact({ reached: [entry("a1"), entry("a2"), entry("b1")], tests: 1 })).toBe("Within 3 steps, changing `save` reaches 3 callers in 2 modules; 1 test reaches it.");
    expect(impact({ reached: [entry("a1")], tests: 2, depth: 1 })).toBe("Within 1 step, changing `save` reaches 1 caller in 1 module; 2 tests reach it.");
  });

  it("does not call something a caller when it is linked another way", () => {
    expect(impact({ reached: [entry("a1"), entry("b1", "USES")] })).toBe("Within 3 steps, changing `save` reaches 2 dependent symbols in 2 modules; no test was found that reaches it.");
  });

  it("leaves modules out when one is unknown", () => {
    expect(impact({ reached: [entry("a1")], tests: 1, moduleOf: () => null })).toBe("Within 3 steps, changing `save` reaches 1 caller; 1 test reaches it.");
  });

  it("says when dependents rest on inferred links or the report is partial", () => {
    expect(impact({ reached: [entry("a1"), entry("a2")], tests: 1, unsure: 1, gaps: { status: "partial", omitted: { affected_symbols: 9 }, reasons: [{ code: "depth_limit_reached", message: "More dependents lie beyond depth 3." }] } })).toBe(
      "Within 3 steps, changing `save` reaches at least 2 callers in 1 module; 1 test reaches it. 1 of 2 callers rests on an inferred link. " +
      "More dependents lie beyond depth 3."
    );
  });

  it("gives every reason of a partial report once, also when it found nothing", () => {
    const reasons = ["One.", "Two", "3 from affected_files."].map((message, i) => ({ code: `r${i}`, message }));
    expect(impact({ gaps: { status: "partial", reasons } })).toBe(
      "Within 3 steps, nothing else in the index depends on `save`; no test was found that reaches it. One. Two. 3 from affected_files."
    );
  });

  it("says `at least` only for a list that was cut", () => {
    const cut = { status: "partial", tests_to_run: [{ ...entry("t1"), kind: "test" }], tests_max_depth: 9, omitted: { tests_to_run: 4 } };
    expect(impact({ reached: [entry("a1")], tests: 5, gaps: cut })).toMatch(/reaches 1 caller in 1 module\. 5 tests reach it in up to 9 steps/);
  });

  it("adds no reasons to a complete report", () => {
    expect(impact({ reached: [entry("a1")], tests: 1, gaps: { status: "complete", reasons: [] } })).toBe("Within 3 steps, changing `save` reaches 1 caller in 1 module; 1 test reaches it.");
  });

  it("gives tests beyond the depth a distance of their own, and names the members", () => {
    const test = { ...entry("t1"), depth: 7, kind: "test" };
    expect(impact({ reached: [entry("a1")], tests: 1, gaps: { members_included: 4, tests_to_run: [test] } })).toBe("Within 3 steps, changing `save` or its 4 members reaches 1 caller in 1 module. 1 test reaches it in up to 7 steps.");
    expect(impact({ tests: 5, gaps: { members_included: 1, tests_to_run: [{ ...test, depth: 2 }], tests_max_depth: 10, omitted: { tests_to_run: 4 } } })).toBe("Within 3 steps, nothing else in the index depends on `save` or its member. 5 tests reach it in up to 10 steps.");
  });

  it("limits a zero to the index and the distance it looked", () => {
    expect(impact({})).toBe("Within 3 steps, nothing else in the index depends on `save`; no test was found that reaches it.");
  });
});

const link = (src_id: string, dst_id: string, provenance = "AST_EXTRACTED"): SnapshotEdge => ({ src_id, dst_id, kind: "CALLS", provenance });
const changes = (more: Partial<Parameters<typeof changesConclusion>[0]>) =>
  changesConclusion({ base: "main", added: [], removed: [], moduleOf: (id) => (id === "gone" ? null : id[0]), ...more });

describe("changes", () => {
  it("counts files, links and the links that cross modules", () => {
    expect(changes({ files: 5, added: [link("a1", "b1"), link("a1", "a2")], removed: [link("a1", "gone")] })).toBe(
      "Compared with `main`, 5 files changed, 2 links were added (1 between modules) and 1 link was removed."
    );
  });

  it("does not guess at files when only a snapshot is known", () => {
    expect(changes({ base: "baseline", added: [link("a1", "a2")] })).toBe("Compared with `baseline`, 1 link was added.");
    expect(changes({ base: "baseline" })).toBe("Compared with `baseline`, no links were added or removed.");
  });

  it("reports files that changed without changing a link", () => {
    expect(changes({ files: 1 })).toBe("Compared with `main`, 1 file changed and no links were added or removed.");
    expect(changes({ files: 0 })).toBe("Compared with `main`, no files changed and no links were added or removed.");
  });

  it("does not claim a link crosses modules when an end is unknown", () => {
    expect(changes({ added: [link("a1", "gone")] })).toBe("Compared with `main`, 1 link was added.");
  });

  it("says when links are inferred or the comparison is partial", () => {
    expect(changes({ files: 2, added: [link("a1", "a2", "INFERRED")], gaps: { status: "partial" } })).toBe(
      "Compared with `main`, 2 files changed and 1 link was added. 1 of 1 link is inferred, not read from source. " +
      "This result is partial, so there may be more."
    );
    const reasons = [{ code: "entries_truncated", message: "The limit left out 3 from tests_to_run." }];
    expect(changes({ files: 1, gaps: { status: "partial", reasons } })).toBe(
      "Compared with `main`, 1 file changed and no links were added or removed. The limit left out 3 from tests_to_run."
    );
  });
});

describe("a name without one symbol", () => {
  it("says that it is not there, or how many it can mean", () => {
    const answer = { requested: "pay", candidates: [], candidates_total: 0 };
    expect(unresolvedConclusion({ ...answer, status: "not_found" })).toBe("The graph has nothing called `pay`.");
    expect(unresolvedConclusion({ ...answer, status: "not_found", candidates_total: 1 })).toBe("The graph has nothing called `pay`. 1 name is close to it.");
    expect(unresolvedConclusion({ ...answer, status: "ambiguous", candidates_total: 3 })).toBe("`pay` can mean 3 symbols.");
  });
});

describe("a function that calls itself", () => {
  it("is said to when it does nothing else", () => {
    expect(flow([calls("pay")])).toBe("`Pay Now` only calls itself.");
  });
});

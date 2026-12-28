import { describe, expect, it } from "vitest";
import { flatten, nearestFirst, stepsOf, type ByFile, type SentStep } from "./lists";
import type { ImpactEntry } from "./types";

describe("a list by file", () => {
  const list: ByFile<ImpactEntry> = [
    {
      file: "shop.ts", kind: "method", via_kind: "CALLS", depth: 1,
      symbols: [{ name: "run", scope: "Shop", line: 3 }, { name: "help", kind: "function", line: 9, depth: 2 }, { name: "pick", kind: "function", line: 20, id: "function::shop.ts::pick@L20" }],
    },
    { file: "a.sql", symbols: [{ name: "orders", kind: "table", line: 1, depth: 2, via_kind: "READS_TABLE" }, { name: "a.sql", kind: "file", line: 1, depth: 1, via_kind: "IMPORTS" }] },
  ];

  it("gives each symbol its own fields and those it shares", () => {
    expect(flatten(list)[0]).toEqual({ node_id: "method::shop.ts::Shop::run", name: "run", kind: "method", location: "shop.ts:3", depth: 1, via_kind: "CALLS" });
    expect(flatten(list)[1]).toMatchObject({ kind: "function", depth: 2, via_kind: "CALLS" });
  });

  it("puts the ids together", () => {
    expect(flatten(list).map((e) => e.node_id)).toEqual([
      "method::shop.ts::Shop::run", "function::shop.ts::help", "function::shop.ts::pick@L20", "table::orders", "file::a.sql",
    ]);
  });

  it("can be read nearest first across files", () => {
    expect(nearestFirst(flatten(list)).map((e) => e.name)).toEqual(["run", "pick", "a.sql", "help", "orders"]);
  });
});

describe("the steps of a trace", () => {
  const step = (name: string, line: number, depth: number, from: string) => ({ name, line, depth, from });
  const shared = { kind: "function", edge_kind: "CALLS", provenance: "AST_EXTRACTED" };
  const steps: ByFile<SentStep> = [
    { file: "a.ts", ...shared, symbols: [step("first", 5, 1, "start"), step("deep", 9, 2, "function::c.ts::save")] },
    { file: "b.ts", ...shared, symbols: [step("save", 1, 1, "start"), step("next", 2, 2, "first")] },
    { file: "c.ts", ...shared, symbols: [step("save", 1, 1, "start")] },
  ];

  it("go level by level, and lead from symbol to symbol", () => {
    const links = stepsOf({ entry_id: "function::a.ts::start", entry_name: "start", steps }).map((s) => `${s.from_id} > ${s.to_id}`);
    expect(links).toEqual([
      "function::a.ts::start > function::a.ts::first",
      "function::a.ts::start > function::b.ts::save",
      "function::a.ts::start > function::c.ts::save",
      "function::a.ts::first > function::b.ts::next",
      "function::c.ts::save > function::a.ts::deep",
    ]);
  });
});

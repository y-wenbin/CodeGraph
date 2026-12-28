import { describe, expect, it } from "vitest";
import { parseRoute, routeHash, VIEWS } from "./shell";

describe("the address", () => {
  it("opens Start only when it names nothing", () => {
    for (const hash of ["", "#", "#/", "#/start"]) expect(parseRoute(hash).view).toBe("start");
  });

  it("keeps every link that worked before Start existed", () => {
    expect(parseRoute("#/map")).toEqual({ view: "map", id: null, base: null });
    expect(parseRoute("#/flow/function%3A%3Aa.ts%3A%3Apay")).toEqual({ view: "flow", id: "function::a.ts::pay", base: null });
    expect(parseRoute("#/gone/x")).toEqual({ view: "map", id: "x", base: null });
    expect(parseRoute("#//x")).toEqual({ view: "map", id: "x", base: null });
  });

  it("reads back what it writes", () => {
    const routes = [
      { view: "start", id: null, base: null },
      { view: "impact", id: "function::a/b.ts::save", base: null },
      { view: "changes", id: null, base: "git:feature/refund" },
      { view: "changes", id: "table::orders", base: "snapshot:baseline" },
    ] as const;
    for (const route of routes) expect(parseRoute(routeHash(route))).toEqual(route);
  });

  it("drops what a view has no use for", () => {
    expect(routeHash({ view: "map", id: null, base: "git:main" })).toBe("#/map");
    expect(routeHash({ view: "start", id: "x", base: null })).toBe("#/");
  });

  it("leaves 1 to 8 on the views they have always opened", () => {
    expect(VIEWS.slice(1).map((v) => v.id)).toEqual(["map", "data", "product", "health", "changes", "links", "flow", "impact"]);
  });
});

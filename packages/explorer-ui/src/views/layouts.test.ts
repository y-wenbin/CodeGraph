import { describe, expect, it } from "vitest";
import { dataLayout, laneLayout, ringLayout, type Box } from "./layouts";

function collisions(boxes: Box[]): number {
  let n = 0;
  boxes.forEach((a, i) =>
    boxes.slice(i + 1).forEach((b) => {
      if (a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h) n++;
    })
  );
  return n;
}
const ids = (n: number, p: string) => Array.from({ length: n }, (_, i) => `${p}${i}`);

describe("view layouts", () => {
  it("impact rings place every card without overlap, however crowded", () => {
    for (const counts of [[1], [3, 0, 2], [6, 14, 20], [40, 2, 25]]) {
      const { boxes, rings } = ringLayout("c", counts.map((n, i) => ids(n, `r${i}_`)));
      expect(boxes).toHaveLength(1 + counts.reduce((a, b) => a + b, 0));
      expect(collisions(boxes)).toBe(0);
      for (let i = 1; i < rings.length; i++) expect(rings[i].rx).toBeGreaterThan(rings[i - 1].rx);
    }
  });

  it("flow lanes keep each layer in its own row and time running left to right", () => {
    const { boxes, lanes } = laneLayout([
      { id: "btn", depth: 0, group: "interface" },
      { id: "fn", depth: 1, group: "code" },
      { id: "route", depth: 2, group: "contract" },
      { id: "save", depth: 3, group: "code" },
      { id: "orders", depth: 4, group: "data" },
      { id: "stock", depth: 4, group: "data" },
    ]);
    expect(collisions(boxes)).toBe(0);
    expect(lanes.map((l) => l.group)).toEqual(["interface", "contract", "code", "data"]);
    const x = (id: string) => boxes.find((b) => b.id === id)!.x;
    expect(x("btn")).toBeLessThan(x("fn"));
    expect(x("save")).toBeLessThan(x("orders"));
  });

  it("data map draws a shared writer once", () => {
    const boxes = dataLayout([
      { id: "orders", writers: ["save"], readers: ["list", "audit"] },
      { id: "stock", writers: ["save", "restock"], readers: [] },
    ]);
    expect(boxes.filter((b) => b.id === "w:save")).toHaveLength(1);
    expect(collisions(boxes)).toBe(0);
  });
});

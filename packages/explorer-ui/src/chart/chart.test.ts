import { describe, expect, it } from "vitest";
import { buildModel } from "../model";
import type { FullGraph } from "../types";
import { buildAtlas, TONES } from "./atlas";
import { layoutRing, RING, threadCurve } from "./ring";
import { layersOf, layoutTree, project, restsOn, trunkOf } from "./tree";
import { settleWeb } from "./web";

function sample(domains = 6, perModule = 24): FullGraph {
  const graph: FullGraph = { communities: [], nodes: [], edges: [], files: [] };
  for (let d = 0; d < domains; d++) {
    graph.communities.push({ id: `d${d}`, parent_id: null, level: 0, name: `pkg/d${d}`, summary: "", cohesion: 0, node_count: 0 });
    for (let m = 0; m < 3; m++) {
      const mod = `d${d}m${m}`;
      graph.communities.push({ id: mod, parent_id: `d${d}`, level: 1, name: mod, summary: "", cohesion: 0.5, node_count: 0 });
      for (let i = 0; i < perModule; i++) {
        graph.nodes.push({ id: `${mod}_${i}`, kind: "function", name: `f${i}`, file: `${mod}.ts`, line: i, end: i + 4, module: mod, hub: false });
      }
    }
  }
  const n = graph.nodes.length;
  for (let i = 0; i < n * 3; i++) graph.edges.push([(i * 7) % n, (i * i) % n, "CALLS", i % 5 ? "AST_EXTRACTED" : "INFERRED"]);
  return graph;
}

const settled = (graph: FullGraph) => {
  const model = buildModel(graph);
  const atlas = buildAtlas(model);
  const run = settleWeb(model, atlas, layoutRing(atlas));
  let step = run.next();
  while (!step.done) step = run.next();
  return step.value;
};
const EMPTY: FullGraph = { communities: [], nodes: [], edges: [], files: [] };

describe("the atlas", () => {
  const model = buildModel(sample());
  const atlas = buildAtlas(model);

  it("holds every symbol once", () => {
    expect(atlas.syms).toHaveLength(model.nodes.length);
    expect(new Set(atlas.syms.map((s) => s.node.id)).size).toBe(model.nodes.length);
    atlas.syms.forEach((s, i) => expect(atlas.slot[s.node.index]).toBe(i));
  });

  it("keeps each file, module and package in one unbroken run", () => {
    for (const key of ["file", "section", "group"] as const) {
      const runs = atlas.syms.filter((s, i) => i === 0 || atlas.syms[i - 1][key] !== s[key]).map((s) => s[key]);
      expect(new Set(runs).size).toBe(runs.length);
    }
  });

  it("never gives two packages the same colour", () => {
    const many = buildAtlas(buildModel(sample(12, 2)));
    const tones = many.groups.map((g) => g.tone).filter((t) => t > 0);
    expect(tones).toHaveLength(TONES);
    expect(new Set(tones).size).toBe(TONES);
  });

  it("uses modules as the groups when there is only one package", () => {
    const one = buildAtlas(buildModel(sample(1, 5)));
    expect(one.groupWord).toBe("module");
    expect(one.groups).toHaveLength(3);
  });

  it("measures reliance by how much is used, not how often", () => {
    const graph = sample(2, 4);
    const id = (i: number) => graph.nodes.findIndex((n) => n.id === `d1m0_${i}`);
    graph.edges = [0, 1, 2].flatMap((from) => [[from, id(0), "CALLS", "AST_EXTRACTED"]] as FullGraph["edges"]);
    const once = buildAtlas(buildModel(graph));
    const total = (a: ReturnType<typeof buildAtlas>) => a.reach.reduce((t, m) => t + [...m.values()].reduce((x, y) => x + y, 0), 0);
    expect(total(once)).toBe(1);
    // A lone helper that everything calls is no sign of structure.
    graph.nodes[id(0)].hub = true;
    expect(total(buildAtlas(buildModel(graph)))).toBe(0);
  });

  it("adds up the same links in both directions", () => {
    const sum = (k: "uses" | "usedBy") => atlas.groups.reduce((t, g) => t + g[k], 0);
    expect(sum("uses")).toBe(sum("usedBy"));
    expect(sum("uses")).toBeGreaterThan(0);
  });
});

describe("the ring", () => {
  const atlas = buildAtlas(buildModel(sample()));
  const ring = layoutRing(atlas);

  it("goes round once without overlapping", () => {
    for (let i = 1; i < ring.angle.length; i++) expect(ring.angle[i]).toBeGreaterThan(ring.angle[i - 1]);
    expect(ring.angle[ring.angle.length - 1]).toBeLessThan(Math.PI * 2);
  });

  it("gives every symbol the same width, so arcs compare fairly", () => {
    const widths = atlas.files.map((f, i) => (ring.files[i].a1 - ring.files[i].a0) / (f.end - f.start));
    expect(Math.max(...widths) - Math.min(...widths)).toBeLessThan(1e-9);
  });

  it("makes taller symbols longer spikes, inside the outer arc", () => {
    atlas.syms.forEach((s, i) => expect(Math.hypot(ring.x[i], ring.y[i])).toBeCloseTo(RING.foot + 6 + RING.spike * s.height, 2));
    expect(RING.foot + 6 + RING.spike).toBeLessThan(RING.arc);
  });

  it("keeps threads inside the circle", () => {
    const c = threadCurve(0.2, 3.9, 0.4, 3.6);
    for (let i = 0; i < 8; i += 2) expect(Math.hypot(c[i], c[i + 1])).toBeLessThan(RING.inner);
  });
});

describe("the web", () => {
  it("settles the same way every time", () => {
    const [a, b] = [settled(sample()), settled(sample())];
    expect([...a.x]).toEqual([...b.x]);
    expect([...a.x, ...a.y].every(Number.isFinite)).toBe(true);
  });

  it("brings linked symbols closer than strangers", () => {
    const web = settled(sample());
    const gap = (a: number, b: number) => Math.hypot(web.x[a] - web.x[b], web.y[a] - web.y[b]);
    const linked = web.pairs.reduce((t, [a, b]) => t + gap(a, b), 0) / web.pairs.length;
    let all = 0;
    let n = 0;
    for (let i = 0; i < web.x.length; i += 3) for (let j = i + 1; j < web.x.length; j += 5, n++) all += gap(i, j);
    expect(linked).toBeLessThan((all / n) * 0.9);
  });
});

describe("the tree", () => {
  const atlas = buildAtlas(buildModel(sample()));
  const tree = layoutTree(atlas);

  it("puts each module above everything it rests on, except inside a loop", () => {
    const chain = [new Map([[1, 1]]), new Map([[2, 1], [3, 1]]), new Map([[3, 1]]), new Map<number, number>()];
    expect([...layersOf(chain)]).toEqual([3, 2, 1, 0]);
    const loop = [new Map([[1, 1]]), new Map([[0, 1], [2, 1]]), new Map<number, number>()];
    expect([...layersOf(loop)]).toEqual([1, 1, 0]);
  });

  it("copes with a very long chain", () => {
    const n = 20000;
    const long = Array.from({ length: n }, (_, i) => (i + 1 < n ? new Map([[i + 1, 1]]) : new Map<number, number>()));
    expect(layersOf(long)[0]).toBe(n - 1);
  });

  it("only grows branches upward", () => {
    for (const b of tree.branches) if (b.from >= 0) expect(tree.layer[b.to]).toBeGreaterThan(tree.layer[b.from]);
  });

  it("prefers a trunk that many need a little over one that a single module needs a lot", () => {
    expect(trunkOf([new Map([[3, 9]]), new Map([[4, 2]]), new Map([[4, 2]]), new Map([[4, 2]]), new Map()])).toBe(4);
    expect(tree.trunk).toBe(trunkOf(restsOn(atlas)));
  });

  it("brings near things forward", () => {
    const lens = { yaw: 0, pitch: 0 };
    expect(project(0, 0, 100, lens, 0)[2]).toBeGreaterThan(1);
    expect(project(0, 0, -100, lens, 0)[2]).toBeLessThan(1);
  });
});

describe("every arrangement", () => {
  it("copes with an empty repository", () => {
    const atlas = buildAtlas(buildModel(EMPTY));
    expect(atlas.syms).toHaveLength(0);
    expect(() => [layoutRing(atlas), layoutTree(atlas), settled(EMPTY)]).not.toThrow();
  });

  it("copes with one symbol that links to nothing", () => {
    const one: FullGraph = { ...EMPTY, nodes: [{ id: "a", kind: "function", name: "a", file: "a.ts", line: 1, end: 2, module: null, hub: false }] };
    const web = settled(one);
    expect(Number.isFinite(web.x[0]) && Number.isFinite(web.y[0])).toBe(true);
    expect(layoutTree(buildAtlas(buildModel(one))).layers).toBe(1);
  });

  it("lays out 9,000 symbols quickly enough to wait for", () => {
    const model = buildModel(sample(30, 100));
    let t0 = performance.now();
    const atlas = buildAtlas(model);
    const ring = layoutRing(atlas);
    layoutTree(atlas);
    expect(performance.now() - t0).toBeLessThan(700);
    // The web settles in the background, a slice at a time, so it may take longer in total.
    t0 = performance.now();
    let slowest = 0;
    let last = t0;
    for (const _ of settleWeb(model, atlas, ring)) {
      slowest = Math.max(slowest, performance.now() - last);
      last = performance.now();
    }
    expect(slowest).toBeLessThan(150);
    expect(performance.now() - t0).toBeLessThan(4000);
  });
});

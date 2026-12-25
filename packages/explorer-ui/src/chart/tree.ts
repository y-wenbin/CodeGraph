import type { Atlas } from "./atlas";

export interface Branch {
  /** Section at the end of the branch, and the one it grows from; -1 grows from the ground. */
  to: number;
  from: number;
  links: number;
  /** x, y, z triples along the branch, base to tip. y points up. */
  path: Float32Array;
}

export interface TreeLayout {
  x: Float32Array;
  /** Height above the ground. */
  y: Float32Array;
  z: Float32Array;
  r: Float32Array;
  /** Dependency layer of each section: 0 needs nothing, and every other rests on the ones below. */
  layer: Int32Array;
  layers: number;
  layerHeight: number;
  trunk: number;
  /** Centre and radius of each section's cloud. */
  at: Array<{ x: number; y: number; z: number; r: number }>;
  branches: Branch[];
  radius: number;
}

const GOLDEN = Math.PI * (3 - Math.sqrt(5));

/** Where two sections use each other, only the stronger direction counts as "rests on". */
export function restsOn(atlas: Atlas): Array<Map<number, number>> {
  return atlas.reach.map((uses, a) => {
    const net = new Map<number, number>();
    for (const [b, w] of uses) {
      const back = atlas.reach[b].get(a) ?? 0;
      if (w > back || (w === back && a > b)) net.set(b, w - back || 1);
    }
    return net;
  });
}

/** The section most others rest on. Many who need a little outweigh one who needs a lot. */
export function trunkOf(uses: Array<Map<number, number>>): number {
  const usedBy = new Float64Array(uses.length);
  uses.forEach((m) => m.forEach((w, b) => (usedBy[b] += Math.sqrt(w))));
  return usedBy.reduce((best, v, i) => (v > usedBy[best] ? i : best), 0);
}

/** Longest path down to something that needs nothing. Loops are treated as one step. */
export function layersOf(uses: Array<Map<number, number>>): Int32Array {
  const n = uses.length;
  const index = new Int32Array(n).fill(-1);
  const low = new Int32Array(n);
  const loop = new Int32Array(n).fill(-1);
  const stack: number[] = [];
  const height: number[] = [];
  let clock = 0;
  // Tarjan, without recursion: a long import chain must not overflow the stack.
  for (let root = 0; root < n; root++) {
    if (index[root] >= 0) continue;
    const work: Array<{ v: number; next: number[] }> = [{ v: root, next: [...uses[root].keys()] }];
    index[root] = low[root] = clock++;
    stack.push(root);
    while (work.length > 0) {
      const top = work[work.length - 1];
      const w = top.next.pop();
      if (w !== undefined) {
        if (index[w] < 0) {
          index[w] = low[w] = clock++;
          stack.push(w);
          work.push({ v: w, next: [...uses[w].keys()] });
        } else if (loop[w] < 0) low[top.v] = Math.min(low[top.v], index[w]);
        continue;
      }
      work.pop();
      if (work.length > 0) low[work[work.length - 1].v] = Math.min(low[work[work.length - 1].v], low[top.v]);
      if (low[top.v] !== index[top.v]) continue;
      const members: number[] = [];
      let m: number;
      do {
        m = stack.pop()!;
        loop[m] = height.length;
        members.push(m);
      } while (m !== top.v);
      // Everything below is already finished, so its height is known.
      let h = 0;
      for (const v of members) for (const u of uses[v].keys()) if (loop[u] !== height.length) h = Math.max(h, height[loop[u]] + 1);
      height.push(h);
    }
  }
  return Int32Array.from(loop, (l) => height[l]);
}

function bezier(p: number[][], steps: number): Float32Array {
  const out = new Float32Array((steps + 1) * 3);
  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    const u = 1 - t;
    for (let k = 0; k < 3; k++) out[i * 3 + k] = u * u * u * p[0][k] + 3 * u * u * t * p[1][k] + 3 * u * t * t * p[2][k] + t * t * t * p[3][k];
  }
  return out;
}

/** Grows the repository as a tree. The trunk is the section most others depend on. */
export function layoutTree(atlas: Atlas): TreeLayout {
  const { syms, sections, files } = atlas;
  const count = sections.length;
  const uses = restsOn(atlas);
  const layer = layersOf(uses);
  const layers = count > 0 ? Math.max(...layer) + 1 : 1;
  const layerHeight = Math.min(150, 620 / Math.max(3, layers));

  const trunk = trunkOf(uses);

  // Each section grows from what it leans on most among those that sit lower.
  const parent = new Int32Array(count).fill(-1);
  const links = new Int32Array(count);
  for (let s = 0; s < count; s++) {
    if (s === trunk) continue;
    let best = 0;
    for (const [b, w] of uses[s]) {
      // The trunk wins ties: a branch should reach it by the shortest way.
      const score = w * (b === trunk ? 1.6 : 1);
      if (layer[b] < layer[s] && score > best) {
        best = score;
        parent[s] = b;
        links[s] = (atlas.sectionLinks[s].get(b) ?? 0) + (atlas.sectionLinks[b].get(s) ?? 0);
      }
    }
  }
  const kids: number[][] = Array.from({ length: count }, () => []);
  const ground: number[] = [];
  for (let s = 0; s < count; s++) {
    if (parent[s] >= 0) kids[parent[s]].push(s);
    else if (s !== trunk) ground.push(s);
  }
  const cloud = (s: number) => 7 + 6 * Math.cbrt(sections[s].count);
  const weigh = (s: number): number => Math.sqrt(sections[s].count) + 2 + kids[s].reduce((t, k) => t + weigh(k), 0);

  const at = sections.map(() => ({ x: 0, y: 0, z: 0, r: 0 }));
  const spread = (list: number[], from: number, a0: number, a1: number, reach: number) => {
    const order = [...list].sort((a, b) => weigh(b) - weigh(a) || a - b);
    // Heavy and light alternate, so the crown fills evenly instead of leaning to one side.
    const mixed = order.filter((_, i) => i % 2 === 0).concat(order.filter((_, i) => i % 2 === 1).reverse());
    const all = mixed.reduce((t, s) => t + weigh(s), 0) || 1;
    let a = a0;
    mixed.forEach((s, i) => {
      const w = ((a1 - a0) * weigh(s)) / all;
      const mid = a + w / 2;
      const d = reach + (i % 3) * 26;
      const base = from >= 0 ? at[from] : { x: 0, z: 0 };
      at[s] = {
        x: base.x * 0.55 + Math.cos(mid) * d,
        y: (layer[s] + 0.5) * layerHeight,
        z: base.z * 0.55 + Math.sin(mid) * d,
        r: cloud(s),
      };
      const fan = Math.max(w, 0.9);
      spread(kids[s], s, mid - fan / 2, mid + fan / 2, reach * 0.62 + 52);
      a += w;
    });
  };
  if (count > 0) {
    at[trunk] = { x: 0, y: (layer[trunk] + 0.5) * layerHeight, z: 0, r: cloud(trunk) };
    spread(kids[trunk], trunk, 0, Math.PI * 2, 138);
    spread(ground, -1, 0.4, Math.PI * 2 + 0.4, 236);
  }
  // Clouds that would still touch slide apart sideways. Height carries meaning, so it stays put.
  for (let round = 0; round < (count > 500 ? 6 : 40); round++) {
    for (let a = 0; a < count; a++) {
      for (let b = a + 1; b < count; b++) {
        const dy = (at[a].y - at[b].y) * 0.8;
        const want = at[a].r + at[b].r + 10;
        const dx = at[b].x - at[a].x;
        const dz = at[b].z - at[a].z;
        const d = Math.hypot(dx, dz, dy);
        if (d >= want) continue;
        const flat = Math.hypot(dx, dz) || 1;
        const k = ((want - d) / flat) * 0.5;
        const [ka, kb] = a === trunk ? [0, 2] : b === trunk ? [2, 0] : [1, 1];
        at[a].x -= dx * k * ka;
        at[a].z -= dz * k * ka;
        at[b].x += dx * k * kb;
        at[b].z += dz * k * kb;
      }
    }
  }

  const n = syms.length;
  const [x, y, z, r] = [new Float32Array(n), new Float32Array(n), new Float32Array(n), new Float32Array(n)];
  const crown = Math.max(layerHeight, (layer[trunk] + 1) * layerHeight, layers * layerHeight * 0.62);
  sections.forEach((sec, s) => {
    const members = sec.files.flatMap((f) => Array.from({ length: files[f].end - files[f].start }, (_, i) => files[f].start + i));
    // The tallest first: they sit at the foot of the trunk, or at the heart of a blossom.
    members.sort((a, b) => syms[b].height - syms[a].height || a - b);
    members.forEach((i, k) => {
      const t = (k + 0.5) / members.length;
      r[i] = 2.7 + 4 * syms[i].height;
      if (s === trunk) {
        const w = 9 + 17 * (1 - t) ** 1.6;
        const a = k * GOLDEN;
        x[i] = Math.cos(a) * w;
        y[i] = t * crown;
        z[i] = Math.sin(a) * w;
        return;
      }
      const c = at[s];
      const h = 1 - 2 * (((k * 0.61803) % 1) * 0.98 + 0.01);
      const flat = Math.sqrt(1 - h * h);
      const d = c.r * Math.cbrt(t);
      x[i] = c.x + Math.cos(k * GOLDEN) * flat * d;
      y[i] = c.y + h * d;
      z[i] = c.z + Math.sin(k * GOLDEN) * flat * d;
    });
  });

  const branches: Branch[] = [];
  for (let s = 0; s < count; s++) {
    if (s === trunk) continue;
    const c = at[s];
    const p = parent[s];
    const strong = links[s];
    if (p < 0) {
      branches.push({ to: s, from: -1, links: 0, path: bezier([[c.x, 0, c.z], [c.x, c.y * 0.4, c.z], [c.x, c.y * 0.7, c.z], [c.x, c.y, c.z]], 4) });
      continue;
    }
    const from = p === trunk ? [0, Math.min(crown * 0.96, Math.max(layerHeight * 0.3, c.y - layerHeight * 0.95)), 0] : [at[p].x, at[p].y, at[p].z];
    const lift = c.y - from[1];
    branches.push({
      to: s, from: p, links: strong,
      path: bezier([from, [from[0] * 0.8 + c.x * 0.2, from[1] + lift * 0.5, from[2] * 0.8 + c.z * 0.2], [from[0] * 0.25 + c.x * 0.75, from[1] + lift * 0.55, from[2] * 0.25 + c.z * 0.75], [c.x, c.y, c.z]], 14),
    });
  }
  const radius = Math.max(200, ...at.map((c) => Math.hypot(c.x, c.z) + c.r));
  return { x, y, z, r, layer, layers, layerHeight, trunk, at, branches, radius };
}

export interface Lens {
  /** Turn around the trunk, and tilt down onto it, in radians. */
  yaw: number;
  pitch: number;
}

const EYE = 2200;

/** Returns where a point lands on the page and how much nearer than the trunk it looks (1 is level). */
export function project(x: number, y: number, z: number, lens: Lens, midY: number): [number, number, number] {
  const c = Math.cos(lens.yaw);
  const s = Math.sin(lens.yaw);
  const px = x * c + z * s;
  const pz = z * c - x * s;
  const up = y - midY;
  const cp = Math.cos(lens.pitch);
  const sp = Math.sin(lens.pitch);
  const depth = pz * cp + up * sp;
  const k = EYE / (EYE - depth);
  return [px * k, (pz * sp - up * cp) * k, k];
}

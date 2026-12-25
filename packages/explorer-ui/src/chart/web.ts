import type { Model } from "../model";
import { isDependency, type Atlas } from "./atlas";
import type { RingLayout } from "./ring";

export interface WebLayout {
  x: Float32Array;
  y: Float32Array;
  r: Float32Array;
  /** Symbol pairs that are linked, each once. */
  pairs: Array<[number, number]>;
}

export interface WebInput {
  n: number;
  angles: Float32Array;
  heights: Float32Array;
  sections: Int32Array;
  groups: Int32Array;
  sectionCount: number;
  groupCount: number;
  pairA: Int32Array;
  pairB: Int32Array;
}

const REACH = 470;

export function extractWebInput(model: Model, atlas: Atlas, ring: RingLayout): { input: WebInput; pairs: Array<[number, number]> } {
  const { syms, slot, sections, groups } = atlas;
  const n = syms.length;
  const seen = new Set<number>();
  const pairs: Array<[number, number]> = [];
  for (const e of model.edges) {
    const [a, b] = [slot[e.src], slot[e.dst]];
    if (a < 0 || b < 0 || a === b || !isDependency(e.kind)) continue;
    const key = Math.min(a, b) * n + Math.max(a, b);
    if (seen.has(key)) continue;
    seen.add(key);
    pairs.push([a, b]);
  }
  const angles = Float32Array.from(ring.angle);
  const heights = new Float32Array(n);
  const secArr = new Int32Array(n);
  const grpArr = new Int32Array(n);
  for (let i = 0; i < n; i++) {
    heights[i] = syms[i].height;
    secArr[i] = syms[i].section;
    grpArr[i] = syms[i].group;
  }
  const pairA = new Int32Array(pairs.length);
  const pairB = new Int32Array(pairs.length);
  for (let i = 0; i < pairs.length; i++) {
    pairA[i] = pairs[i][0];
    pairB[i] = pairs[i][1];
  }
  return {
    input: {
      n,
      angles,
      heights,
      sections: secArr,
      groups: grpArr,
      sectionCount: sections.length,
      groupCount: groups.length,
      pairA,
      pairB,
    },
    pairs,
  };
}

/** Fast initial sunflower seed (sub-millisecond) shown while the Web Worker settles. */
export function seedWebPositions(input: WebInput): { x: Float32Array; y: Float32Array; r: Float32Array } {
  const { n, angles, heights } = input;
  const x = new Float32Array(n);
  const y = new Float32Array(n);
  const r = new Float32Array(n);
  const crowd = Math.min(1, Math.sqrt(1400 / Math.max(1, n)));
  for (let i = 0; i < n; i++) {
    const d = 40 + 260 * Math.sqrt(((i * 7919) % Math.max(1, n)) / Math.max(1, n));
    x[i] = Math.sin(angles[i]) * d;
    y[i] = -Math.cos(angles[i]) * d;
    r[i] = (2.6 + 7.4 * heights[i] ** 1.5) * crowd;
  }
  return { x, y, r };
}

/** Core deterministic Barnes–Hut force-directed layout operating purely on typed arrays (worker-safe). */
export function* settleWebCore(input: WebInput): Generator<void, { x: Float32Array; y: Float32Array; r: Float32Array }> {
  const { n, angles, heights, sections, groups, sectionCount, groupCount, pairA, pairB } = input;
  const x = new Float64Array(n);
  const y = new Float64Array(n);
  const vx = new Float64Array(n);
  const vy = new Float64Array(n);
  const degree = new Float64Array(n);
  const r = new Float32Array(n);
  for (let i = 0; i < pairA.length; i++) {
    degree[pairA[i]]++;
    degree[pairB[i]]++;
  }
  for (let i = 0; i < n; i++) {
    // A sunflower inside each symbol's own direction: spread out, and never two in one spot.
    const d = 40 + 260 * Math.sqrt(((i * 7919) % Math.max(1, n)) / Math.max(1, n));
    x[i] = Math.sin(angles[i]) * d;
    y[i] = -Math.cos(angles[i]) * d;
    r[i] = 2.6 + 7.4 * heights[i] ** 1.5;
  }

  const rounds = Math.round(Math.min(260, Math.max(70, 260 * Math.sqrt(900 / Math.max(900, n)))));
  const area = 900 / Math.sqrt(Math.max(1, n));
  const push = area * area * 0.55;
  const tree = new Quad(n);
  const homes = (count: number, of: Int32Array) => {
    const cx = new Float64Array(count);
    const cy = new Float64Array(count);
    const c = new Float64Array(count);
    for (let i = 0; i < n; i++) {
      const k = of[i];
      cx[k] += x[i];
      cy[k] += y[i];
      c[k]++;
    }
    for (let k = 0; k < count; k++) {
      cx[k] /= c[k] || 1;
      cy[k] /= c[k] || 1;
    }
    return { cx, cy };
  };
  for (let round = 0; round < rounds; round++) {
    const heat = 1 - round / rounds;
    tree.fill(x, y);
    for (let i = 0; i < n; i++) tree.push(i, x, y, vx, vy, push);
    for (let p = 0; p < pairA.length; p++) {
      const a = pairA[p];
      const b = pairB[p];
      const dx = x[b] - x[a];
      const dy = y[b] - y[a];
      const d = Math.hypot(dx, dy) || 0.01;
      const same = groups[a] === groups[b] ? 1 : 0.35;
      // Busy symbols would drag everything into one knot, so each of their links pulls less.
      const pull = ((d - area * 0.9) / d) * 0.32 * same / Math.max(1, Math.min(degree[a], degree[b]) ** 0.7);
      const lean = degree[a] / (degree[a] + degree[b]);
      vx[a] += dx * pull * (1 - lean);
      vy[a] += dy * pull * (1 - lean);
      vx[b] -= dx * pull * lean;
      vy[b] -= dy * pull * lean;
    }
    const s = homes(sectionCount, sections);
    const g = homes(groupCount, groups);
    for (let i = 0; i < n; i++) {
      vx[i] += (s.cx[sections[i]] - x[i]) * 0.05 + (g.cx[groups[i]] - x[i]) * 0.028 - x[i] * 0.012;
      vy[i] += (s.cy[sections[i]] - y[i]) * 0.05 + (g.cy[groups[i]] - y[i]) * 0.028 - y[i] * 0.012;
      const speed = Math.hypot(vx[i], vy[i]);
      const limit = area * 2.2 * heat + 0.4;
      const k = speed > limit ? limit / speed : 1;
      x[i] += vx[i] * k;
      y[i] += vy[i] * k;
      vx[i] *= 0.55;
      vy[i] *= 0.55;
    }
    yield;
  }

  // Fit the result to the same circle as the ring, then nudge apart anything that still overlaps.
  let mx = 0;
  let my = 0;
  for (let i = 0; i < n; i++) {
    mx += x[i] / Math.max(1, n);
    my += y[i] / Math.max(1, n);
  }
  const far = Array.from({ length: n }, (_, i) => Math.hypot(x[i] - mx, y[i] - my)).sort((a, b) => a - b);
  const fit = REACH / Math.max(1, far[Math.floor(n * 0.99)] ?? 1);
  const crowd = Math.min(1, Math.sqrt(1400 / Math.max(1, n)));
  for (let i = 0; i < n; i++) {
    x[i] = (x[i] - mx) * fit;
    y[i] = (y[i] - my) * fit;
    r[i] *= crowd;
    const d = Math.hypot(x[i], y[i]);
    // Strays come in toward the edge instead of shrinking the whole picture.
    if (d > REACH) {
      const k = (REACH + Math.log1p((d - REACH) / 40) * 14) / d;
      x[i] *= k;
      y[i] *= k;
    }
  }
  for (let round = 0; round < 6; round++) {
    separate(x, y, r);
    yield;
  }
  return { x: Float32Array.from(x), y: Float32Array.from(y), r };
}

/**
 * Lets links pull symbols together while everything else pushes apart, until communities show.
 * It starts from the ring and uses no randomness, so the same code always settles the same way.
 */
export function* settleWeb(model: Model, atlas: Atlas, ring: RingLayout): Generator<void, WebLayout> {
  const { input, pairs } = extractWebInput(model, atlas, ring);
  const gen = settleWebCore(input);
  let step = gen.next();
  while (!step.done) {
    yield;
    step = gen.next();
  }
  return { ...step.value, pairs };
}

function separate(x: Float64Array, y: Float64Array, r: Float32Array): void {
  const cell = 2 * r.reduce((m, v) => Math.max(m, v), 1) + 2;
  const grid = new Map<number, number[]>();
  const key = (cx: number, cy: number) => (cx + 5000) * 10007 + cy + 5000;
  for (let i = 0; i < x.length; i++) {
    const k = key(Math.floor(x[i] / cell), Math.floor(y[i] / cell));
    const list = grid.get(k);
    if (list) list.push(i);
    else grid.set(k, [i]);
  }
  for (let i = 0; i < x.length; i++) {
    const cx = Math.floor(x[i] / cell);
    const cy = Math.floor(y[i] / cell);
    for (let a = -1; a <= 1; a++) {
      for (let b = -1; b <= 1; b++) {
        for (const j of grid.get(key(cx + a, cy + b)) ?? []) {
          if (j <= i) continue;
          const dx = x[j] - x[i];
          const dy = y[j] - y[i];
          const want = r[i] + r[j] + 1.6;
          const d = Math.hypot(dx, dy) || 0.01;
          if (d >= want) continue;
          const k = (want - d) / d / 2;
          x[i] -= dx * k;
          y[i] -= dy * k;
          x[j] += dx * k;
          y[j] += dy * k;
        }
      }
    }
  }
}

/** Barnes–Hut: a distant crowd pushes like one heavy symbol, which turns n² work into n log n. */
class Quad {
  private child: Int32Array;
  private mass: Float64Array;
  private mx: Float64Array;
  private my: Float64Array;
  private leaf: Int32Array;
  private count = 0;
  private size = 1;
  private x0 = 0;
  private y0 = 0;
  private stack: number[] = [];

  constructor(n: number) {
    const cap = Math.max(64, n * 8);
    this.child = new Int32Array(cap * 4);
    this.mass = new Float64Array(cap);
    this.mx = new Float64Array(cap);
    this.my = new Float64Array(cap);
    this.leaf = new Int32Array(cap);
  }

  private node(): number {
    const i = this.count++;
    this.child.fill(-1, i * 4, i * 4 + 4);
    this.mass[i] = this.mx[i] = this.my[i] = 0;
    this.leaf[i] = -1;
    return i;
  }

  fill(x: Float64Array, y: Float64Array): void {
    let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
    for (let i = 0; i < x.length; i++) {
      x0 = Math.min(x0, x[i]);
      y0 = Math.min(y0, y[i]);
      x1 = Math.max(x1, x[i]);
      y1 = Math.max(y1, y[i]);
    }
    this.x0 = x0;
    this.y0 = y0;
    this.size = Math.max(1, x1 - x0, y1 - y0) * 1.001;
    this.count = 0;
    this.node();
    for (let i = 0; i < x.length; i++) this.insert(i, x, y);
    for (let k = 0; k < this.count; k++) {
      this.mx[k] /= this.mass[k] || 1;
      this.my[k] /= this.mass[k] || 1;
    }
  }

  private insert(i: number, x: Float64Array, y: Float64Array): void {
    let k = 0;
    let { x0, y0, size } = this;
    for (let depth = 0; ; depth++) {
      const held = this.leaf[k];
      const empty = this.mass[k] === 0;
      this.mass[k]++;
      this.mx[k] += x[i];
      this.my[k] += y[i];
      if (empty) {
        this.leaf[k] = i;
        return;
      }
      // Symbols in one spot would split for ever; past this depth they simply share a cell.
      if (depth > 24 || this.count + 2 >= this.mass.length) return;
      if (held >= 0) {
        this.leaf[k] = -1;
        const q = (x[held] >= x0 + size / 2 ? 1 : 0) + (y[held] >= y0 + size / 2 ? 2 : 0);
        const c = this.node();
        this.child[k * 4 + q] = c;
        this.mass[c] = 1;
        this.mx[c] = x[held];
        this.my[c] = y[held];
        this.leaf[c] = held;
      }
      size /= 2;
      const right = x[i] >= x0 + size;
      const low = y[i] >= y0 + size;
      if (right) x0 += size;
      if (low) y0 += size;
      const q = k * 4 + (right ? 1 : 0) + (low ? 2 : 0);
      if (this.child[q] < 0) this.child[q] = this.node();
      k = this.child[q];
    }
  }

  push(i: number, x: Float64Array, y: Float64Array, vx: Float64Array, vy: Float64Array, force: number): void {
    const { stack } = this;
    stack.length = 0;
    stack.push(0, this.size);
    while (stack.length > 0) {
      const size = stack.pop()!;
      const k = stack.pop()!;
      if (this.leaf[k] === i) continue;
      const dx = x[i] - this.mx[k];
      const dy = y[i] - this.my[k];
      const d2 = dx * dx + dy * dy + 0.5;
      if (this.leaf[k] >= 0 || size * size < d2 * 1.1) {
        const f = (force * this.mass[k]) / d2 / Math.sqrt(d2);
        vx[i] += dx * f;
        vy[i] += dy * f;
        continue;
      }
      let deeper = false;
      for (let q = 0; q < 4; q++) {
        const c = this.child[k * 4 + q];
        if (c >= 0) {
          stack.push(c, size / 2);
          deeper = true;
        }
      }
      // A cell of symbols that share one spot has no children; it still pushes.
      if (!deeper) {
        const f = (force * this.mass[k]) / d2 / Math.sqrt(d2);
        vx[i] += dx * f;
        vy[i] += dy * f;
      }
    }
  }
}

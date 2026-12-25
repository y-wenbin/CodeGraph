import type { Group } from "../model";

export interface Box {
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

const overlaps = (a: Box, b: Box, gap: number) =>
  a.x < b.x + b.w + gap && b.x < a.x + a.w + gap && a.y < b.y + b.h + gap && b.y < a.y + a.h + gap;

export interface Ring {
  depth: number;
  rx: number;
  ry: number;
}

/**
 * Places each depth on its own ellipse around a centre card. A ring grows until every card on it
 * has room, so distance from the centre always means depth and no card hides another.
 */
export function ringLayout(
  center: string,
  depths: string[][],
  size = { w: 168, h: 44 }
): { boxes: Box[]; rings: Ring[] } {
  const { w, h } = size;
  const gap = 10;
  const boxes: Box[] = [{ id: center, x: -w / 2 - 12, y: -h / 2 - 6, w: w + 24, h: h + 12 }];
  const rings: Ring[] = [];
  let rx = 34;
  let ry = 24;
  depths.forEach((ids, i) => {
    if (ids.length === 0) return;
    rx += w - 12;
    ry += h + 78;
    for (let attempt = 0; ; attempt++) {
      const at = (t: number, id: string): Box => ({
        id,
        x: Math.cos(t) * rx - w / 2,
        y: Math.sin(t) * ry - h / 2,
        w,
        h,
      });
      const placed: Box[] = [];
      const fits = (b: Box) => [...boxes, ...placed].every((o) => !overlaps(b, o, gap));
      const start = -Math.PI / 2 + i * 0.35;
      const even = ids.map((id, k) => at(start + (k * Math.PI * 2) / ids.length, id));
      if (even.every((b) => fits(b) && placed.push(b))) {
        boxes.push(...even);
        break;
      }
      placed.length = 0;
      let t = start;
      const end = start + Math.PI * 2;
      for (const [k, id] of ids.entries()) {
        // Aim for an even spread and slide on only as far as a neighbour forces.
        t = Math.max(t, start + (k * Math.PI * 2) / ids.length);
        while (t < end && !fits(at(t, id))) t += 0.01;
        if (t >= end) break;
        placed.push(at(t, id));
      }
      if (placed.length === ids.length) {
        boxes.push(...placed);
        break;
      }
      const grow = attempt > 40 ? 1.3 : 1.07;
      rx *= grow;
      ry *= grow;
    }
    rings.push({ depth: i + 1, rx, ry });
  });
  return { boxes, rings };
}

export interface Lane {
  group: Group;
  y: number;
  h: number;
}

const LANES: Group[] = ["interface", "contract", "code", "data", "product", "test"];

/** Swimlanes: left to right is the order of events, top to bottom is the layer of the system. */
export function laneLayout(
  items: Array<{ id: string; depth: number; group: Group }>,
  size = { w: 190, h: 52 }
): { boxes: Box[]; lanes: Lane[]; width: number } {
  const colGap = 76;
  const rowGap = 14;
  const pad = 20;
  const cells = new Map<string, string[]>();
  for (const it of items) {
    const key = `${it.group}/${it.depth}`;
    const list = cells.get(key);
    if (list) list.push(it.id);
    else cells.set(key, [it.id]);
  }
  const depths = [...new Set(items.map((i) => i.depth))].sort((a, b) => a - b);
  const column = new Map(depths.map((d, i) => [d, i]));
  const boxes: Box[] = [];
  const lanes: Lane[] = [];
  let y = 0;
  for (const group of LANES) {
    const stacks = depths.map((d) => cells.get(`${group}/${d}`)?.length ?? 0);
    const tallest = Math.max(0, ...stacks);
    if (tallest === 0) continue;
    const h = tallest * (size.h + rowGap) - rowGap + pad * 2;
    for (const d of depths) {
      const ids = cells.get(`${group}/${d}`) ?? [];
      const used = ids.length * (size.h + rowGap) - rowGap;
      ids.forEach((id, i) => {
        boxes.push({
          id,
          x: column.get(d)! * (size.w + colGap),
          y: y + (h - used) / 2 + i * (size.h + rowGap),
          ...size,
        });
      });
    }
    lanes.push({ group, y, h });
    y += h + 8;
  }
  return { boxes, lanes, width: depths.length * (size.w + colGap) - colGap };
}

export interface StoreLinks {
  id: string;
  writers: string[];
  readers: string[];
}

/** Writers on the left, stores in the middle, readers on the right. */
export function dataLayout(stores: StoreLinks[], size = { w: 200, h: 46 }) {
  const gap = 12;
  const boxes: Box[] = [];
  const colX = [0, size.w + 150, (size.w + 150) * 2 + 20];
  const seen = [new Set<string>(), new Set<string>()];
  let y = 0;
  for (const s of stores) {
    const left = s.writers.filter((w) => !seen[0].has(w));
    const right = s.readers.filter((r) => !seen[1].has(r));
    left.forEach((w) => seen[0].add(w));
    right.forEach((r) => seen[1].add(r));
    const rows = Math.max(left.length, right.length, 1);
    const h = Math.max(rows * (size.h + gap) - gap, 64);
    const stack = (ids: string[], side: "w" | "r", x: number) => {
      const used = ids.length * (size.h + gap) - gap;
      ids.forEach((id, i) =>
        boxes.push({ id: `${side}:${id}`, x, y: y + (h - used) / 2 + i * (size.h + gap), ...size })
      );
    };
    stack(left, "w", colX[0]);
    boxes.push({ id: s.id, x: colX[1], y: y + (h - 64) / 2, w: size.w + 20, h: 64 });
    stack(right, "r", colX[2]);
    y += h + 34;
  }
  return boxes;
}

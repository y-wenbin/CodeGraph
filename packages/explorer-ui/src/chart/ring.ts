import type { Atlas } from "./atlas";

/** World units. Everything on the ring is placed from these. */
export const RING = { inner: 300, foot: 306, spike: 150, arc: 474, band: 9, label: 492 };

export interface Arc {
  a0: number;
  a1: number;
}

export interface RingLayout {
  /** Angle of each symbol, in radians, clockwise from the top. Always rising. */
  angle: Float64Array;
  x: Float32Array;
  y: Float32Array;
  r: Float32Array;
  groups: Arc[];
  sections: Arc[];
  files: Arc[];
}

export const polar = (a: number, r: number): [number, number] => [Math.sin(a) * r, -Math.cos(a) * r];
export const middle = (a: Arc): number => (a.a0 + a.a1) / 2;

/** Every symbol gets the same slice of the circle, so an arc's length is an honest count. */
export function layoutRing(atlas: Atlas): RingLayout {
  const { syms, groups, sections, files } = atlas;
  const n = syms.length;
  const gap = { group: 0, section: 0, file: 0 };
  // Gaps are shares of the circle, not of a symbol: a repository of 9,000 needs the same white space.
  const share = Math.min(0.24, 0.05 + groups.length * 0.018);
  const parts = groups.length * 5 + sections.length * 1.4 + files.length;
  gap.file = parts > 0 ? (Math.PI * 2 * share) / parts : 0;
  gap.section = gap.file * 1.4;
  gap.group = groups.length > 1 ? gap.file * 5 : 0;
  const used = gap.file * files.length + gap.section * sections.length + gap.group * groups.length;
  const slice = n > 0 ? (Math.PI * 2 - used) / n : 0;

  const out: RingLayout = {
    angle: new Float64Array(n), x: new Float32Array(n), y: new Float32Array(n), r: new Float32Array(n),
    groups: groups.map(() => ({ a0: Infinity, a1: -Infinity })),
    sections: sections.map(() => ({ a0: Infinity, a1: -Infinity })),
    files: files.map(() => ({ a0: 0, a1: 0 })),
  };
  let at = 0;
  let section = -1;
  let group = -1;
  files.forEach((f, i) => {
    const g = sections[f.section].group;
    if (g !== group) at += gap.group;
    if (f.section !== section) at += gap.section;
    group = g;
    section = f.section;
    const a0 = at;
    for (let s = f.start; s < f.end; s++) {
      const a = at + slice / 2;
      const reach = RING.foot + 6 + RING.spike * syms[s].height;
      out.angle[s] = a;
      [out.x[s], out.y[s]] = polar(a, reach);
      out.r[s] = 2 + 2.6 * syms[s].height;
      at += slice;
    }
    out.files[i] = { a0, a1: at };
    for (const arc of [out.sections[f.section], out.groups[g]]) {
      arc.a0 = Math.min(arc.a0, a0);
      arc.a1 = Math.max(arc.a1, at);
    }
    at += gap.file;
  });
  return out;
}

export type Curve = [x0: number, y0: number, x1: number, y1: number, x2: number, y2: number, x3: number, y3: number];

/**
 * A thread between two places on the ring. Its handles lean toward the middle of each end's group,
 * so threads between the same two groups run together and read as one bundle.
 */
export function threadCurve(a: number, b: number, ga: number, gb: number, radius: number = RING.inner - 4): Curve {
  const turn = Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b)));
  const lean = ga === gb ? 0 : 0.55;
  // Neighbours bow a little; opposite sides pass close to the centre.
  const depth = radius * (0.92 - 0.72 * Math.min(1, turn / 1.6));
  return [...polar(a, radius), ...polar(a + (ga - a) * lean, depth), ...polar(b + (gb - b) * lean, depth), ...polar(b, radius)];
}

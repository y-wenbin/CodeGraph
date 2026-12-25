import { isInferred, provenanceBit, provenanceLayerOf, shortName, type Group as Kind, type Model, type ProvenanceLayer } from "../model";
import { createLoop, prefersReduced, projectFlick, SPRINGS, SpringValue } from "../motion/springs";
import { TONES, type Atlas, type Sym } from "./atlas";
import { bindGestures, Camera } from "./camera";
import { mark } from "./mark";
import { layoutRing, middle, polar, RING, threadCurve, type Curve, type RingLayout } from "./ring";
import { layoutTree, project, type Lens, type TreeLayout } from "./tree";
import { extractWebInput, seedWebPositions, settleWeb, type WebLayout } from "./web";

export type Layout = "ring" | "web" | "tree";
export type ColorBy = "group" | "kind";

export interface Overlay {
  added: Array<[string, string]>;
  removed: Array<[string, string]>;
}

export type Hover = { x: number; y: number } & (
  | { what: "symbol"; sym: Sym }
  | { what: "file"; file: number }
  | { what: "group"; group: number }
);

export interface EngineEvents {
  onSelect: (id: string | null) => void;
  onHover: (hover: Hover | null) => void;
  /** Someone pressed a group's arc. */
  onGroup: (group: number) => void;
}

const KINDS: Kind[] = ["test", "code", "contract", "data", "interface", "product"];
/** More threads than this would be a solid disc, so only the strongest are drawn. */
export const MOST_THREADS = 3000;
const MOST_LINKS = 14000;

interface Theme {
  dark: boolean;
  ground: string;
  text: string;
  halo: string;
  muted: string;
  edge: string;
  line: string;
  gaze: string;
  good: string;
  danger: string;
  kinds: Record<Kind, string>;
  tones: string[];
}

function readTheme(el: Element): Theme {
  const css = getComputedStyle(el);
  const v = (name: string) => css.getPropertyValue(name).trim();
  return {
    dark: css.colorScheme !== "light",
    ground: v("--bg"), text: v("--text"), halo: v("--halo"), muted: v("--muted"), edge: v("--edge"), line: v("--line"),
    gaze: v("--gaze"), good: v("--good"), danger: v("--danger"),
    kinds: { code: v("--g-code"), interface: v("--g-interface"), contract: v("--g-contract"), product: v("--g-product"), data: v("--g-data"), test: v("--g-test") },
    tones: Array.from({ length: TONES + 1 }, (_, i) => v(`--p-${i}`)),
  };
}

interface Label {
  text: string;
  /** Screen pixels. */
  x: number;
  y: number;
  /** -1 ends at x, 0 is centred on it, 1 starts there. */
  side: number;
  size: number;
  weight: number;
  mono?: boolean;
  soft?: boolean;
  want: number;
}

interface Bundle {
  from: number;
  to: number;
  /** One path per weight, so that a heavy dependency is drawn as a heavier thread. */
  paths: Array<Path2D | null>;
}

const WEIGHTS = [0.8, 1.5, 2.8];
const smooth = (a: number, b: number, v: number) => {
  const t = Math.min(1, Math.max(0, (v - a) / (b - a)));
  return t * t * (3 - 2 * t);
};
const mix = (a: number, b: number, t: number) => a + (b - a) * t;
const clip = (text: string, most: number) => (text.length > most ? `${text.slice(0, most - 1)}…` : text);
const trace = (path: Path2D, c: Curve) => {
  path.moveTo(c[0], c[1]);
  path.bezierCurveTo(c[2], c[3], c[4], c[5], c[6], c[7]);
};
const along = (c: Curve, t: number): [number, number] => {
  const u = 1 - t;
  const k = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t];
  return [k[0] * c[0] + k[1] * c[2] + k[2] * c[4] + k[3] * c[6], k[0] * c[1] + k[1] * c[3] + k[2] * c[5] + k[3] * c[7]];
};

/**
 * Draws one set of symbols in three arrangements. A symbol keeps its identity, colour and shape
 * when the arrangement changes and travels to its new place, so the eye never loses it.
 */
export class ChartEngine {
  readonly camera = new Camera();
  atlas: Atlas | null = null;
  private ctx: CanvasRenderingContext2D;
  private loop: ReturnType<typeof createLoop>;
  private unbind: () => void;
  private observer: ResizeObserver;
  private theme: Theme;
  private model: Model | null = null;
  private ring: RingLayout | null = null;
  private web: WebLayout | null = null;
  private webWorker: Worker | null = null;
  private webJobId = 0;
  private webPairs: Array<[number, number]> = [];
  private settling: Generator<void, WebLayout> | null = null;
  private tree: TreeLayout | null = null;
  private bundles: Bundle[] = [];
  private hitGrid = new Map<number, number[]>();
  private hitGridDirty = true;

  private layout: Layout = "ring";
  private colorBy: ColorBy = "group";
  private lens = { yaw: new SpringValue(0.5, SPRINGS.cam), pitch: new SpringValue(0.2, SPRINGS.cam) };
  /** Where each symbol is now, its size, and how near it looks. World units. */
  private now = { x: new Float32Array(0), y: new Float32Array(0), r: new Float32Array(0), k: new Float32Array(0) };
  private was = { x: new Float32Array(0), y: new Float32Array(0), r: new Float32Array(0), k: new Float32Array(0) };
  private goal = { x: new Float32Array(0), y: new Float32Array(0), r: new Float32Array(0), k: new Float32Array(0) };
  private morph = new SpringValue(1, { k: 26, z: 1 });
  private show: Record<Layout, SpringValue>;
  private pulls = new Map<number, { x: SpringValue; y: SpringValue }>();
  private rise = new SpringValue(1, { k: 14, z: 1 });
  private ping = new SpringValue(1, { k: 14, z: 1 });
  private hoverSize = new SpringValue(0, SPRINGS.sb);
  /** 0 when everything is at full strength, 1 when all but the subject steps back. */
  private quiet = new SpringValue(0, SPRINGS.ss);
  private seen: SpringValue[] = [];
  private kindSeen = new Map<Kind, SpringValue>(KINDS.map((k) => [k, new SpringValue(1, SPRINGS.sd)]));

  private selected = -1;
  private hovered = -1;
  private hoverFile = -1;
  private hoverGroup = -1;
  private pointer = { x: 0, y: 0 };
  private held = -1;
  private turning: Array<{ x: number; y: number; t: number }> | null = null;
  private focusGroup = -1;
  private hiddenProvMask = 0;
  private emphasis: Set<string> | null = null;
  private overlay: Overlay | null = null;
  private labelAlpha = new Map<string, number>();
  private fitScale = 1;
  private sized = false;
  private afterSize: (() => void) | null = null;
  private idle = 0;

  constructor(private canvas: HTMLCanvasElement, private host: HTMLElement, private events: EngineEvents, layout: Layout) {
    this.ctx = canvas.getContext("2d")!;
    this.theme = readTheme(host);
    this.layout = layout;
    const fade = (l: Layout) => new SpringValue(l === layout ? 1 : 0, { k: 60, z: 1 });
    this.show = { ring: fade("ring"), web: fade("web"), tree: fade("tree") };
    this.loop = createLoop((dt) => this.frame(dt));
    this.unbind = bindGestures(host, this.camera, {
      wake: () => this.loop.wake(),
      onTap: (x, y) => {
        const hit = this.hit(x, y);
        if (hit?.what === "group") this.events.onGroup(hit.at);
        else this.events.onSelect(hit?.what === "symbol" ? this.atlas!.syms[hit.at].node.id : null);
      },
      onHover: (x, y, inside) => {
        this.pointer = { x, y };
        this.setHover(inside ? this.hit(x, y) : null);
      },
      onDragStart: (x, y, e) => {
        this.setHover(null);
        if (this.layout === "tree" && !e.shiftKey) {
          this.turning = [{ x, y, t: performance.now() }];
          for (const v of [this.lens.yaw, this.lens.pitch]) v.jump(v.x);
          return true;
        }
        const hit = this.hit(x, y);
        if (hit?.what !== "symbol") return false;
        this.held = hit.at;
        return true;
      },
      onDrag: (x, y) => (this.turning ? this.turn(x, y) : this.drag(x, y)),
      onDragEnd: () => (this.turning ? this.coast() : this.letGo()),
    });
    this.observer = new ResizeObserver(() => this.resize());
    this.observer.observe(host);
  }

  destroy(): void {
    clearTimeout(this.idle);
    this.webWorker?.terminate();
    this.webWorker = null;
    this.loop.stop();
    this.unbind();
    this.observer.disconnect();
  }

  refreshTheme(): void {
    this.theme = readTheme(this.host);
    this.loop.wake();
  }

  /** `rise` plays the one entrance. After an edit, symbols travel from where they were instead. */
  setModel(model: Model, atlas: Atlas, rise: boolean): void {
    const first = this.atlas === null;
    const before = new Map(this.atlas?.syms.map((s, i) => [s.node.id, i]));
    const old = this.now;
    this.model = model;
    this.atlas = atlas;
    this.ring = layoutRing(atlas);
    this.tree = layoutTree(atlas);
    const { input: webInput, pairs: webPairs } = extractWebInput(model, atlas, this.ring);
    this.webPairs = webPairs;
    this.web = { ...seedWebPositions(webInput), pairs: webPairs };
    this.settling = null;
    this.startWebWorker(webInput, model, atlas);
    this.bundles = this.bundle(atlas, this.ring);
    const n = atlas.syms.length;
    const blank = () => ({ x: new Float32Array(n), y: new Float32Array(n), r: new Float32Array(n), k: new Float32Array(n).fill(1) });
    this.now = blank();
    this.was = blank();
    this.goal = blank();
    this.hitGridDirty = true;
    this.seen = atlas.groups.map((g) => this.seen.find((s) => (s as SpringValue & { id?: string }).id === g.id) ?? Object.assign(new SpringValue(1, SPRINGS.sd), { id: g.id }));
    this.pulls.clear();
    this.held = this.selected = this.hovered = this.hoverFile = this.hoverGroup = -1;
    this.aim();
    atlas.syms.forEach((s, i) => {
      const j = before.get(s.node.id);
      this.was.x[i] = j === undefined ? this.goal.x[i] : old.x[j];
      this.was.y[i] = j === undefined ? this.goal.y[i] : old.y[j];
      this.was.r[i] = j === undefined ? 0 : old.r[j];
      this.was.k[i] = j === undefined ? 1 : old.k[j];
    });
    this.morph.jump(first ? 1 : 0);
    this.morph.target = 1;
    if (rise && !prefersReduced.current) {
      this.rise.jump(0);
      this.rise.target = 1;
    }
    if (first) this.whenSized(() => this.home(true));
    else this.measure();
    this.loop.wake();
  }

  private startWebWorker(input: ReturnType<typeof extractWebInput>["input"], model: Model, atlas: Atlas): void {
    clearTimeout(this.idle);
    const jobId = ++this.webJobId;
    if (typeof Worker !== "undefined" && import.meta.env.MODE !== "test") {
      try {
        if (!this.webWorker) {
          // Classic IIFE Web Worker (configured via vite.config.ts `worker.format = "iife"`)
          this.webWorker = new Worker(new URL("./webWorker.ts", import.meta.url));
          this.webWorker.onmessage = (event: MessageEvent<{ jobId: number; x: Float32Array; y: Float32Array; r: Float32Array }>) => {
            const data = event.data;
            if (data.jobId !== this.webJobId) return;
            this.web = { x: data.x, y: data.y, r: data.r, pairs: this.webPairs };
            if (this.layout === "web") {
              for (const a of ["x", "y", "r", "k"] as const) this.was[a].set(this.now[a]);
              this.aim();
              this.morph.jump(0);
              this.morph.target = 1;
              this.loop.wake();
            }
          };
        }
        this.webWorker.postMessage({ jobId, input });
        return;
      } catch {
        // Fall through to time-sliced generator if worker creation is restricted
      }
    }
    this.settling = settleWeb(model, atlas, this.ring!);
    this.idle = window.setTimeout(() => this.settle(6), 60);
  }

  setLayout(layout: Layout): void {
    if (layout === this.layout) return;
    this.layout = layout;
    for (const a of ["x", "y", "r", "k"] as const) this.was[a].set(this.now[a]);
    this.setHover(null);
    this.pulls.clear();
    if (this.atlas) {
      this.aim();
      this.morph.jump(0);
      this.morph.target = 1;
    }
    for (const l of ["ring", "web", "tree"] as const) this.show[l].target = l === layout ? 1 : 0;
    this.measure();
    if (this.selected >= 0) this.bringIn(this.selected);
    else this.home();
    this.loop.wake();
  }

  setColorBy(by: ColorBy): void {
    this.colorBy = by;
    this.loop.wake();
  }

  /** Hidden groups and kinds shrink away and take their links with them. */
  setHidden(groups: Set<string>, kinds: Set<Kind>): void {
    this.atlas?.groups.forEach((g, i) => (this.seen[i].target = groups.has(g.id) ? 0 : 1));
    for (const [k, v] of this.kindSeen) v.target = kinds.has(k) ? 0 : 1;
    this.loop.wake();
  }

  /** Hides edges belonging to deselected provenance layers (Compiler, AST, Framework, Product, Agent). */
  setHiddenProvenances(hidden: Set<ProvenanceLayer>): void {
    let mask = 0;
    for (const layer of hidden) mask |= provenanceBit(layer);
    if (mask === this.hiddenProvMask) return;
    this.hiddenProvMask = mask;
    if (this.atlas && this.ring) this.bundles = this.bundle(this.atlas, this.ring);
    this.loop.wake();
  }

  setFocusGroup(id: string | null): void {
    this.focusGroup = id === null ? -1 : this.atlas?.groups.findIndex((g) => g.id === id) ?? -1;
    this.loop.wake();
  }

  select(id: string | null, fly: boolean): void {
    const node = id ? this.model?.byId.get(id) : undefined;
    const next = node && this.atlas ? this.atlas.slot[node.index] : -1;
    if (next === this.selected) return;
    this.selected = next;
    if (next >= 0) {
      this.ping.jump(0);
      this.ping.target = 1;
      this.whenSized(() => (fly || this.layout === "tree") && this.bringIn(next));
    }
    this.loop.wake();
  }

  setEmphasis(ids: Set<string> | null): void {
    this.emphasis = ids;
    this.loop.wake();
  }

  setOverlay(overlay: Overlay | null): void {
    this.overlay = overlay;
    this.loop.wake();
  }

  setInset(px: number, sheet: number): void {
    const c = this.camera;
    if (c.inset.target === px && c.sheet.target === sheet) return;
    const home = this.atHome();
    if (this.sized) [c.inset.target, c.sheet.target] = [px, sheet];
    else [px, sheet].forEach((v, i) => [c.inset, c.sheet][i].jump(v));
    this.measure();
    if (home && this.sized) this.home();
    this.loop.wake();
  }

  home(jump = false): void {
    if (!this.atlas) return;
    this.measure();
    this.camera.flyTo(0, 0, this.fitScale, jump);
    this.loop.wake();
  }

  zoomBy(delta: number): void {
    this.camera.zoomAt(this.camera.cx, this.camera.cy, delta);
    this.loop.wake();
  }

  /** Turns the tree by a share of a full circle. */
  turnBy(share: number): void {
    this.lens.yaw.spring = SPRINGS.cam;
    this.lens.yaw.target += share * Math.PI * 2;
    this.loop.wake();
  }

  /** The next symbol in an arrow-key direction. On the ring, that means round it, or on to the next module. */
  neighbour(dx: number, dy: number): string | null {
    const atlas = this.atlas;
    if (!atlas) return null;
    const open = atlas.syms.flatMap((_, i) => (this.visible(i) > 0.5 ? [i] : []));
    if (open.length === 0) return null;
    const id = (i: number) => atlas.syms[i].node.id;
    if (this.selected < 0) return id(open.reduce((a, b) => (atlas.syms[b].height > atlas.syms[a].height ? b : a)));
    if (this.layout === "ring") {
      const here = open.indexOf(this.selected);
      if (dx !== 0) return id(open[(here + dx + open.length) % open.length]);
      const starts = open.filter((i, k) => k === 0 || atlas.syms[open[k - 1]].section !== atlas.syms[i].section);
      const mine = starts.findIndex((i) => atlas.syms[i].section === atlas.syms[this.selected].section);
      return id(starts[(mine - dy + starts.length) % starts.length]);
    }
    const { x, y } = this.now;
    let best = -1;
    let score = Infinity;
    for (const i of open) {
      const [ax, ay] = [x[i] - x[this.selected], y[i] - y[this.selected]];
      const ahead = ax * dx + ay * dy;
      if (ahead <= 0.5) continue;
      const s = ahead + (Math.abs(ax * dy) + Math.abs(ay * dx)) * 2.2;
      if (s < score) [score, best] = [s, i];
    }
    return best < 0 ? null : id(best);
  }

  // ---- Layout -------------------------------------------------------------------------------

  private bundle(atlas: Atlas, ring: RingLayout): Bundle[] {
    const found = new Map<number, Bundle>();
    for (const t of atlas.threads.slice(0, MOST_THREADS)) {
      if (this.hiddenProvMask !== 0 && t.provMask !== 0 && (t.provMask & ~this.hiddenProvMask) === 0) continue;
      const [ga, gb] = [this.groupOf(atlas, t.from), this.groupOf(atlas, t.to)];
      const key = ga * atlas.groups.length + gb;
      let b = found.get(key);
      if (!b) found.set(key, (b = { from: ga, to: gb, paths: [null, null, null] }));
      const w = t.count > 11 ? 2 : t.count > 2 ? 1 : 0;
      trace((b.paths[w] ??= new Path2D()), this.thread(ring, atlas, t.from, t.to));
    }
    return [...found.values()];
  }

  private groupOf(atlas: Atlas, file: number): number {
    return atlas.sections[atlas.files[file].section].group;
  }

  private thread(ring: RingLayout, atlas: Atlas, from: number, to: number): Curve {
    return threadCurve(middle(ring.files[from]), middle(ring.files[to]), middle(ring.groups[this.groupOf(atlas, from)]), middle(ring.groups[this.groupOf(atlas, to)]));
  }

  /** Fallback time-sliced settling when Web Workers are unavailable (never blocks with Infinity). */
  private settle(budget: number): void {
    const until = performance.now() + budget;
    while (this.settling && performance.now() < until) {
      const step = this.settling.next();
      if (step.done) {
        this.web = step.value;
        this.settling = null;
        if (this.layout === "web") {
          for (const a of ["x", "y", "r", "k"] as const) this.was[a].set(this.now[a]);
          this.aim();
          this.morph.jump(0);
          this.morph.target = 1;
          this.loop.wake();
        }
      }
    }
    if (this.settling) this.idle = window.setTimeout(() => this.settle(budget), 16);
  }

  /** Writes where every symbol belongs in the current arrangement. */
  private aim(): void {
    const { atlas, ring, tree, goal } = this;
    if (!atlas || !ring || !tree) return;
    const g = this.rise.x;
    const n = atlas.syms.length;
    if (this.layout === "ring") {
      for (let i = 0; i < n; i++) {
        const up = g >= 1 ? 1 : smooth(0.15 + (i / n) * 0.4, 0.6 + (i / n) * 0.4, g);
        const full = Math.hypot(ring.x[i], ring.y[i]);
        const k = up === 1 ? 1 : mix(RING.foot, full, up) / full;
        goal.x[i] = ring.x[i] * k;
        goal.y[i] = ring.y[i] * k;
        goal.r[i] = ring.r[i] * up;
        goal.k[i] = 1;
      }
    } else if (this.layout === "web") {
      const web = this.web!;
      const up = smooth(0, 0.9, g);
      for (let i = 0; i < n; i++) {
        goal.x[i] = web.x[i] * up;
        goal.y[i] = web.y[i] * up;
        goal.r[i] = web.r[i] * up;
        goal.k[i] = 1;
      }
    } else {
      const mid = this.midY();
      const lens = this.view();
      for (let i = 0; i < n; i++) {
        const up = g >= 1 ? 1 : smooth(0, 1, g * 1.6 - (tree.y[i] / (mid * 2)) * 0.6);
        const [x, y, k] = project(tree.x[i] * up, tree.y[i] * up, tree.z[i] * up, lens, mid);
        goal.x[i] = x;
        goal.y[i] = y;
        goal.r[i] = tree.r[i] * k * up;
        goal.k[i] = k;
      }
    }
  }

  private midY(): number {
    return (this.tree!.layers * this.tree!.layerHeight) / 2;
  }

  private view(): Lens {
    return { yaw: this.lens.yaw.x, pitch: this.lens.pitch.x };
  }

  private place(): void {
    this.aim();
    const { now, was, goal, morph } = this;
    const n = now.x.length;
    for (let i = 0; i < n; i++) {
      let t = 1;
      if (morph.x < 1) {
        // Neighbours leave a moment apart, so a crowd moves like a flock and stays followable.
        const wait = ((i * 0.61803) % 1) * 0.22;
        t = smooth(wait, wait + 0.76, morph.x);
      }
      const p = this.pulls.get(i);
      now.x[i] = mix(was.x[i], goal.x[i], t) + (p?.x.x ?? 0);
      now.y[i] = mix(was.y[i], goal.y[i], t) + (p?.y.x ?? 0);
      now.r[i] = mix(was.r[i], goal.r[i], t) * this.visible(i);
      now.k[i] = mix(was.k[i], goal.k[i], t);
    }
    this.hitGridDirty = true;
  }

  private visible(i: number): number {
    const s = this.atlas!.syms[i];
    return Math.min(this.seen[s.group].x, this.kindSeen.get(s.node.group)!.x);
  }

  private bringIn(i: number): void {
    const { camera, tree } = this;
    this.aim();
    if (this.layout === "tree" && tree) {
      // The tree turns to face you with the symbol in front.
      const want = Math.atan2(-tree.x[i], tree.z[i]);
      const from = this.lens.yaw.target;
      if (Math.hypot(tree.x[i], tree.z[i]) > 40) this.lens.yaw.target = from + Math.atan2(Math.sin(want - from), Math.cos(want - from));
      this.lens.yaw.spring = SPRINGS.cam;
      return this.home();
    }
    if (this.layout === "ring") return this.home();
    camera.flyTo(this.goal.x[i], this.goal.y[i], Math.max(camera.scale, this.fitScale * 1.7));
  }

  private whenSized(run: () => void): void {
    if (this.sized) return run();
    const before = this.afterSize;
    this.afterSize = () => {
      before?.();
      run();
    };
  }

  /** On a narrow screen the names run round the arcs, because there is no room beside them. */
  private get slim(): boolean {
    return this.camera.width - this.camera.inset.target < 640;
  }

  private measure(): void {
    const c = this.camera;
    const w = Math.max(120, c.width - c.inset.target);
    const h = Math.max(120, c.height * (1 - c.sheet.target));
    let half = [RING.label, RING.label];
    let pad = this.slim ? [16, 82] : [Math.min(this.nameRoom(), w * 0.2), 44];
    if (this.layout === "web") {
      half = [490, 490];
      pad = [28, this.slim ? 74 : 40];
    } else if (this.layout === "tree" && this.tree) {
      half = [this.tree.radius * 1.12, this.midY() * 1.1 + this.tree.radius * 0.36];
      pad = [this.slim ? 10 : 90, this.slim ? 74 : 52];
    }
    this.fitScale = Math.max(0.05, Math.min((w / 2 - pad[0]) / half[0], (h / 2 - pad[1]) / half[1], 3));
    c.minZ = Math.log(this.fitScale * 0.6);
    c.maxZ = Math.log(Math.max(this.fitScale * 18, 6));
  }

  /** Room for the widest name beside the ring. */
  private nameRoom(): number {
    const { ctx, atlas } = this;
    if (!atlas) return 60;
    const widest = (font: string, names: string[]) => {
      ctx.font = `${font} "Atkinson Hyperlegible Next Variable", sans-serif`;
      return Math.max(0, ...names.map((n) => ctx.measureText(n).width));
    };
    const least = atlas.syms.length / 40;
    const inner = atlas.sections.filter((s) => s.count > least && atlas.groups[s.group].sections.length > 1);
    return Math.max(60, widest("650 15px", atlas.groups.filter((g) => g.count > least).map((g) => shortName(g.name))), widest("480 12px", inner.map((s) => clip(shortName(s.name), 20)))) + 24;
  }

  private atHome(): boolean {
    const c = this.camera;
    return Math.abs(c.z.target - Math.log(this.fitScale)) < 0.02 && Math.hypot(c.x.target, c.y.target) < 2;
  }

  private resize(): void {
    const w = this.host.clientWidth;
    const h = this.host.clientHeight;
    if (w === 0 || h === 0) return;
    const dpr = Math.min(devicePixelRatio || 1, 2);
    this.canvas.width = Math.round(w * dpr);
    this.canvas.height = Math.round(h * dpr);
    const home = this.atHome();
    this.camera.width = w;
    this.camera.height = h;
    this.measure();
    if (!this.sized) {
      this.sized = true;
      this.afterSize?.();
      this.afterSize = null;
    } else if (home) this.home(true);
    this.draw(0);
    this.loop.wake();
  }

  // ---- Pointer ------------------------------------------------------------------------------

  private rebuildHitGrid(): void {
    const grid = this.hitGrid;
    grid.clear();
    const { now } = this;
    const cell = 28;
    const key = (cx: number, cy: number) => (cx + 16384) * 32771 + (cy + 16384);
    for (let i = 0; i < now.x.length; i++) {
      if (now.r[i] < 0.3) continue;
      const k = key(Math.floor(now.x[i] / cell), Math.floor(now.y[i] / cell));
      const list = grid.get(k);
      if (list) list.push(i);
      else grid.set(k, [i]);
    }
    this.hitGridDirty = false;
  }

  private hit(sx: number, sy: number): { what: "symbol" | "file" | "group"; at: number } | null {
    const { atlas, ring, now, camera } = this;
    if (!atlas || !ring) return null;
    if (this.hitGridDirty) this.rebuildHitGrid();
    const [x, y] = camera.toWorld(sx, sy);
    const reach = Math.min(16, 11 / camera.scale);
    const cell = 28;
    const pad = Math.max(1, Math.ceil((reach + 14) / cell));
    const cx0 = Math.floor(x / cell);
    const cy0 = Math.floor(y / cell);
    const key = (cx: number, cy: number) => (cx + 16384) * 32771 + (cy + 16384);
    let best = -1;
    let close = Infinity;
    for (let dx = -pad; dx <= pad; dx++) {
      for (let dy = -pad; dy <= pad; dy++) {
        const bucket = this.hitGrid.get(key(cx0 + dx, cy0 + dy));
        if (!bucket) continue;
        for (const i of bucket) {
          const d = Math.hypot(now.x[i] - x, now.y[i] - y) - (this.layout === "tree" ? now.k[i] * 6 : now.r[i]);
          if (d < close && d < reach) [close, best] = [d, i];
        }
      }
    }
    if (best >= 0 && close < 3 / camera.scale) return { what: "symbol", at: best };
    if (this.layout !== "ring" || this.morph.x < 0.98) return best >= 0 ? { what: "symbol", at: best } : null;

    const r = Math.hypot(x, y);
    const a = (Math.atan2(x, -y) + Math.PI * 2) % (Math.PI * 2);
    const over = (arcs: Array<{ a0: number; a1: number }>, slack = 0) => arcs.findIndex((s) => a >= s.a0 - slack && a <= s.a1 + slack);
    if (r > RING.arc - 6 && r < RING.arc + RING.band + 10) {
      const g = over(ring.groups);
      return g >= 0 && this.seen[g].target > 0 ? { what: "group", at: g } : null;
    }
    if (r > RING.inner - 26 && r < RING.foot + 2) {
      const f = over(ring.files, 0.004);
      return f >= 0 && this.seen[this.groupOf(atlas, f)].target > 0 ? { what: "file", at: f } : null;
    }
    // Anywhere on a spike counts, not only its tip.
    if (r > RING.foot) {
      let lo = 0;
      let hi = ring.angle.length - 1;
      while (lo < hi) {
        const m = (lo + hi) >> 1;
        if (ring.angle[m] < a) lo = m + 1;
        else hi = m;
      }
      let on = -1;
      let off = 4 / camera.scale;
      for (const i of [lo - 1, lo, lo + 1]) {
        if (i < 0 || i >= ring.angle.length || now.r[i] < 0.3) continue;
        const d = Math.abs(ring.angle[i] - a) * r;
        if (d < off && r < Math.hypot(ring.x[i], ring.y[i]) + reach) [off, on] = [d, i];
      }
      if (on >= 0) return { what: "symbol", at: on };
    }
    return best >= 0 ? { what: "symbol", at: best } : null;
  }

  private setHover(hit: ReturnType<ChartEngine["hit"]>): void {
    const s = hit?.what === "symbol" ? hit.at : -1;
    const f = hit?.what === "file" ? hit.at : -1;
    const g = hit?.what === "group" ? hit.at : -1;
    if (s === this.hovered && f === this.hoverFile && g === this.hoverGroup) return;
    if (s >= 0 && s !== this.hovered) {
      this.hoverSize.jump(0);
      this.hoverSize.target = 1;
    }
    [this.hovered, this.hoverFile, this.hoverGroup] = [s, f, g];
    this.canvas.style.cursor = s >= 0 || g >= 0 ? "pointer" : "";
    this.emitHover();
    this.loop.wake();
  }

  private emitHover(): void {
    const { atlas, ring, camera, now } = this;
    if (!atlas || !ring) return;
    if (this.hovered >= 0) {
      const [x, y] = camera.toScreen(now.x[this.hovered], now.y[this.hovered]);
      return this.events.onHover({ what: "symbol", sym: atlas.syms[this.hovered], x, y });
    }
    const arc = this.hoverFile >= 0 ? ring.files[this.hoverFile] : this.hoverGroup >= 0 ? ring.groups[this.hoverGroup] : null;
    if (!arc) return this.events.onHover(null);
    const at = this.hoverFile >= 0 ? camera.toScreen(...polar(middle(arc), RING.foot)) : [this.pointer.x, this.pointer.y];
    if (this.hoverFile >= 0) this.events.onHover({ what: "file", file: this.hoverFile, x: at[0], y: at[1] });
    else this.events.onHover({ what: "group", group: this.hoverGroup, x: at[0], y: at[1] });
  }

  private turn(x: number, y: number): void {
    const trail = this.turning!;
    const last = trail[trail.length - 1];
    this.lens.yaw.jump(this.lens.yaw.x + (x - last.x) * 0.0062);
    this.lens.pitch.jump(Math.min(1.35, Math.max(-0.08, this.lens.pitch.x + (y - last.y) * 0.0045)));
    trail.push({ x, y, t: performance.now() });
    if (trail.length > 6) trail.shift();
  }

  /** Let go while moving and the tree keeps turning, then settles, like something with weight. */
  private coast(): void {
    const trail = this.turning!;
    this.turning = null;
    const [a, b] = [trail[0], trail[trail.length - 1]];
    const dt = (b.t - a.t) / 1000;
    if (dt < 0.01 || performance.now() - b.t > 60) return;
    const v = ((b.x - a.x) / dt) * 0.0062;
    this.lens.yaw.spring = SPRINGS.cam;
    this.lens.yaw.v = v;
    this.lens.yaw.target = projectFlick(this.lens.yaw.x, v, 0.32);
    this.loop.wake();
  }

  private pullOn(i: number) {
    let p = this.pulls.get(i);
    if (!p) this.pulls.set(i, (p = { x: new SpringValue(0, SPRINGS.ss), y: new SpringValue(0, SPRINGS.ss) }));
    return p;
  }

  /** A pulled symbol tugs whatever it is linked to, so coupling can be felt before it is read. */
  private drag(sx: number, sy: number): void {
    const { atlas, model } = this;
    if (!atlas || !model || this.held < 0) return;
    const [wx, wy] = this.camera.toWorld(sx, sy);
    const dx = wx - this.goal.x[this.held];
    const dy = wy - this.goal.y[this.held];
    const mine = this.pullOn(this.held);
    mine.x.jump(dx);
    mine.y.jump(dy);
    const reach = new Map<number, number>();
    const neighbours = (slot: number) => {
      const idx = atlas.syms[slot].node.index;
      return [...model.out[idx].map((e) => atlas.slot[model.edges[e].dst]), ...model.into[idx].map((e) => atlas.slot[model.edges[e].src])].filter((s) => s >= 0 && s !== this.held);
    };
    const near = neighbours(this.held).slice(0, 60);
    for (const s of near) reach.set(s, 0.42);
    for (const s of near.slice(0, 16)) for (const t of neighbours(s).slice(0, 12)) if (!reach.has(t)) reach.set(t, 0.13);
    // The ring holds its shape; in the web, the whole neighbourhood comes along.
    const give = this.layout === "ring" ? 0.12 : 1;
    for (const [slot, share] of reach) {
      const p = this.pullOn(slot);
      p.x.spring = p.y.spring = SPRINGS.ss;
      p.x.target = dx * share * give;
      p.y.target = dy * share * give;
    }
  }

  private letGo(): void {
    this.held = -1;
    for (const p of this.pulls.values()) {
      p.x.spring = p.y.spring = SPRINGS.sb;
      p.x.target = p.y.target = 0;
    }
    this.loop.wake();
  }

  // ---- Drawing ------------------------------------------------------------------------------

  private frame(dt: number): boolean {
    const springs: Array<[SpringValue, number]> = [
      [this.rise, 0.002], [this.ping, 0.002], [this.morph, 0.002], [this.hoverSize, 0.005], [this.quiet, 0.005],
      [this.lens.yaw, 0.0004], [this.lens.pitch, 0.0004],
      ...Object.values(this.show).map((v): [SpringValue, number] => [v, 0.004]),
      ...[...this.seen, ...this.kindSeen.values()].map((v): [SpringValue, number] => [v, 0.004]),
    ];
    this.quiet.target = this.subject() ? 1 : 0;
    let moving = this.camera.tick(dt);
    for (const [v, rest] of springs) moving = v.tick(dt, rest) || moving;
    for (const [i, p] of this.pulls) {
      const a = p.x.tick(dt, 0.02);
      const b = p.y.tick(dt, 0.02);
      if (a || b) moving = true;
      else if (p.x.x === 0 && p.y.x === 0 && this.held < 0) this.pulls.delete(i);
    }
    const fading = this.draw(dt);
    if (moving && (this.hovered >= 0 || this.hoverFile >= 0)) this.emitHover();
    return moving || fading;
  }

  /** Is one thing being looked at, so that the rest should step back? */
  private subject(): boolean {
    return this.selected >= 0 || this.held >= 0 || this.emphasis !== null || this.overlay !== null || this.hot() >= 0 || this.hoverFile >= 0;
  }

  private hot(): number {
    return this.selected >= 0 || this.overlay ? -1 : this.hoverGroup >= 0 ? this.hoverGroup : this.focusGroup;
  }

  private toneOf(group: number): string {
    return this.colorBy === "group" ? this.theme.tones[this.atlas!.groups[group].tone] : this.theme.edge;
  }

  /** The line between two symbols, in whichever arrangement they are standing. */
  private link(a: number, b: number): Curve {
    const { ring, atlas, now } = this;
    if (this.layout === "ring" && this.morph.x > 0.98 && ring && atlas) {
      const [ga, gb] = [atlas.syms[a].group, atlas.syms[b].group];
      return threadCurve(ring.angle[a], ring.angle[b], middle(ring.groups[ga]), middle(ring.groups[gb]));
    }
    const [ax, ay, bx, by] = [now.x[a], now.y[a], now.x[b], now.y[b]];
    const bow = 0.1;
    const cx = (by - ay) * bow;
    const cy = (bx - ax) * bow;
    return [ax, ay, mix(ax, bx, 0.33) - cx, mix(ay, by, 0.33) + cy, mix(ax, bx, 0.67) - cx, mix(ay, by, 0.67) + cy, bx, by];
  }

  private draw(dt: number): boolean {
    const { ctx, camera, theme, atlas, model } = this;
    const dpr = this.canvas.width / camera.width;
    const scale = camera.scale;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.globalAlpha = 1;
    ctx.fillStyle = theme.ground;
    ctx.fillRect(0, 0, camera.width, camera.height);
    if (!atlas || !model) return false;
    this.place();

    const world = () => ctx.setTransform(dpr * scale, 0, 0, dpr * scale, dpr * (camera.cx - camera.x.x * scale), dpr * (camera.cy - camera.y.x * scale));
    world();
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    // Decoration leaves at once and arrives only when the symbols are nearly in place.
    const enter = smooth(0.45, 1, this.morph.x) * smooth(0.35, 1, this.rise.x);
    const of = (l: Layout) => (l === this.layout ? this.show[l].x * enter : this.show[l].x * (1 - smooth(0, 0.3, this.morph.x)));
    const near = this.nearby();
    if (of("web") > 0.01) this.drawWeb(of("web"), scale);
    if (of("tree") > 0.01) this.drawTree(of("tree"), scale);
    if (of("ring") > 0.01) this.drawRing(of("ring"), scale, near);

    this.drawFocus(near, scale);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    this.drawMarks(near);
    return this.drawLabels(dt, near, of);
  }

  /** The symbol in focus and everything one link away from it. */
  private nearby(): { focus: number; lit: Set<number>; links: Array<[number, number, boolean, boolean]> } {
    const { atlas, model } = this;
    const focus = this.held >= 0 ? this.held : this.selected >= 0 ? this.selected : this.hovered;
    const lit = new Set<number>();
    const links: Array<[number, number, boolean, boolean]> = [];
    if (focus < 0 || this.overlay || !atlas || !model) return { focus: this.overlay ? -1 : focus, lit, links };
    lit.add(focus);
    const idx = atlas.syms[focus].node.index;
    for (const i of [...model.out[idx], ...model.into[idx]]) {
      const e = model.edges[i];
      if (e.kind === "CONTAINS") continue;
      if ((this.hiddenProvMask & provenanceBit(provenanceLayerOf(e.provenance))) !== 0) continue;
      const [a, b] = [atlas.slot[e.src], atlas.slot[e.dst]];
      if (a < 0 || b < 0 || a === b || this.now.r[a] < 0.3 || this.now.r[b] < 0.3) continue;
      lit.add(a);
      lit.add(b);
      links.push([a, b, isInferred(e.provenance), e.provenance === "AGENT_INFERRED"]);
    }
    return { focus, lit, links };
  }

  /** Crossing threads glow at night. By day they simply overlap: multiplied, they would turn black. */
  private blend(on: boolean): void {
    this.ctx.globalCompositeOperation = on && this.theme.dark ? "screen" : "source-over";
  }

  private drawRing(alpha: number, scale: number, near: ReturnType<ChartEngine["nearby"]>): void {
    const { ctx, theme, atlas, ring, now } = this;
    if (!atlas || !ring) return;
    const hot = this.hot();
    const quiet = this.quiet.x;
    const hoverOnly = near.focus >= 0 && !this.subject();
    const settled = this.layout === "ring" && this.morph.x > 0.98;

    // Threads. The more there are, the fainter each one, so density stays readable at any size.
    const base = Math.min(0.62, 7.5 / Math.sqrt(Math.max(60, Math.min(MOST_THREADS, atlas.threads.length)))) * alpha * (this.colorBy === "kind" ? 0.55 : 1);
    this.blend(true);
    for (const b of this.bundles) {
      const seen = Math.min(this.seen[b.from].x, this.seen[b.to].x);
      if (seen < 0.02) continue;
      const mine = hot >= 0 && (b.from === hot || b.to === hot);
      ctx.strokeStyle = this.toneOf(b.to);
      ctx.globalAlpha = seen * (mine ? Math.min(0.9, base * mix(1, 1.6, quiet)) : base * mix(1, hot >= 0 || this.emphasis ? 0.1 : 0.16, quiet) * (hoverOnly ? 0.35 : 1));
      b.paths.forEach((p, w) => {
        if (!p) return;
        ctx.lineWidth = Math.max(WEIGHTS[w] / scale, WEIGHTS[w] * 0.5);
        ctx.stroke(p);
      });
    }
    this.blend(false);
    if (this.hoverFile >= 0) {
      const path = new Path2D();
      for (const t of atlas.threads) if (t.from === this.hoverFile || t.to === this.hoverFile) trace(path, this.thread(ring, atlas, t.from, t.to));
      ctx.globalAlpha = alpha * 0.9;
      ctx.strokeStyle = theme.gaze;
      ctx.lineWidth = 1.4 / scale;
      ctx.stroke(path);
    }

    // Outer arcs name the groups. The inner band shows where each file begins and ends.
    const sweep = this.rise.x >= 1 ? Infinity : smooth(0, 0.8, this.rise.x) * Math.PI * 2;
    ctx.lineCap = "butt";
    atlas.groups.forEach((g, i) => {
      const a = ring.groups[i];
      if (a.a0 > sweep) return;
      const seen = this.seen[i].x;
      const on = hot === i || (hot < 0 && !this.subject());
      ctx.beginPath();
      ctx.arc(0, 0, RING.arc + RING.band / 2, a.a0 - Math.PI / 2, Math.min(a.a1, sweep) - Math.PI / 2);
      ctx.strokeStyle = theme.tones[this.colorBy === "group" ? g.tone : 0];
      ctx.lineWidth = RING.band * (hot === i ? 1.35 : 1) * mix(0.25, 1, seen);
      ctx.globalAlpha = alpha * mix(0.35, on ? 1 : mix(1, 0.42, quiet), seen);
      ctx.stroke();
    });
    const least = 1.1 / (RING.inner * scale);
    atlas.files.forEach((f, i) => {
      const a = ring.files[i];
      const g = atlas.sections[f.section].group;
      if (a.a0 > sweep || this.seen[g].x < 0.02) return;
      const looked = this.hoverFile === i;
      ctx.beginPath();
      ctx.arc(0, 0, RING.inner + 1, a.a0 - Math.PI / 2, Math.max(a.a1, a.a0 + least) - Math.PI / 2);
      ctx.strokeStyle = looked ? theme.gaze : this.toneOf(g);
      ctx.lineWidth = looked ? 8 : 5;
      ctx.globalAlpha = alpha * this.seen[g].x * (looked ? 1 : hot === g ? 1 : mix(0.85, 0.3, quiet));
      ctx.stroke();
    });

    // Spikes.
    const bright = new Map<string, Path2D>();
    const faint = new Path2D();
    const all = !this.subject();
    for (let i = 0; i < now.x.length; i++) {
      if (now.r[i] < 0.2) continue;
      const s = atlas.syms[i];
      const [fx, fy] = polar(ring.angle[i], RING.foot);
      let path = faint;
      if (all || this.isLit(i, near.lit, hot)) {
        const color = this.colorOf(s);
        path = bright.get(color) ?? new Path2D();
        bright.set(color, path);
      }
      path.moveTo(fx, fy);
      if (settled) path.lineTo(now.x[i], now.y[i]);
      else path.lineTo(ring.x[i], ring.y[i]);
    }
    const slice = atlas.syms.length > 1 ? (Math.PI * 2 * RING.foot * 0.8) / atlas.syms.length : 4;
    ctx.lineWidth = Math.min(2.4 / scale, Math.max(0.55 / scale, slice * 0.5));
    ctx.strokeStyle = theme.muted;
    ctx.globalAlpha = alpha * mix(0, 0.16, quiet);
    if (!all || quiet > 0) ctx.stroke(faint);
    ctx.globalAlpha = alpha * (all ? 0.62 : 0.95);
    for (const [color, path] of bright) {
      ctx.strokeStyle = color;
      ctx.stroke(path);
    }
    ctx.globalAlpha = 1;
    ctx.lineCap = "round";
  }

  private drawWeb(alpha: number, scale: number): void {
    const { ctx, atlas, web, now } = this;
    if (!atlas || !web) return;
    const hot = this.hot();
    const paths = new Map<string, Path2D>();
    const quietPath = new Path2D();
    for (const [a, b] of web.pairs.length > MOST_LINKS ? web.pairs.slice(0, MOST_LINKS) : web.pairs) {
      if (now.r[a] < 0.3 || now.r[b] < 0.3) continue;
      const [ga, gb] = [atlas.syms[a].group, atlas.syms[b].group];
      let path = quietPath;
      if (hot < 0 || ga === hot || gb === hot) {
        // A link inside a group wears its colour. A link between groups is neutral, so it stands out as a bridge.
        const color = ga === gb ? this.toneOf(ga) : this.theme.muted;
        path = paths.get(color) ?? new Path2D();
        paths.set(color, path);
      }
      path.moveTo(now.x[a], now.y[a]);
      path.lineTo(now.x[b], now.y[b]);
    }
    const base = Math.min(0.62, 22 / Math.sqrt(Math.max(400, web.pairs.length))) * alpha;
    const step = mix(1, hot >= 0 ? 1.4 : 0.22, this.quiet.x);
    ctx.lineWidth = 0.8 / scale;
    ctx.globalAlpha = base * 0.12;
    ctx.strokeStyle = this.theme.muted;
    ctx.stroke(quietPath);
    for (const [color, path] of paths) {
      ctx.globalAlpha = Math.min(1, base * step * (color === this.theme.muted ? 0.6 : 1));
      ctx.strokeStyle = color;
      ctx.stroke(path);
    }
    ctx.globalAlpha = 1;
  }

  private drawTree(alpha: number, scale: number): void {
    const { ctx, theme, atlas, tree } = this;
    if (!atlas || !tree) return;
    const lens = this.view();
    const mid = this.midY();
    const hot = this.hot();
    const up = smooth(0, 1, this.rise.x);
    const at = (x: number, y: number, z: number) => project(x * up, y * up, z * up, lens, mid);

    // One ring per layer: the levels that height is measured against.
    const every = Math.ceil(tree.layers / 16);
    for (let l = 0; l <= tree.layers; l += every) {
      ctx.beginPath();
      for (let i = 0; i <= 72; i++) {
        const a = (i / 72) * Math.PI * 2;
        const [x, y] = at(Math.cos(a) * tree.radius * 1.06, l * tree.layerHeight, Math.sin(a) * tree.radius * 1.06);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.closePath();
      if (l === 0) {
        ctx.fillStyle = theme.line;
        ctx.globalAlpha = alpha * 0.22;
        ctx.fill();
      }
      ctx.strokeStyle = l === 0 ? theme.edge : theme.line;
      ctx.lineWidth = (l === 0 ? 1.2 : 1) / scale;
      ctx.globalAlpha = alpha * (l === 0 ? 0.9 : 0.6);
      ctx.stroke();
    }

    // Branches, thicker where more links run, with one speck for each link along the way.
    const most = Math.max(1, ...tree.branches.map((b) => b.links));
    const dust = new Map<string, Path2D>();
    for (const b of tree.branches) {
      const g = atlas.sections[b.to].group;
      const seen = Math.min(this.seen[g].x, b.from < 0 ? 1 : this.seen[atlas.sections[b.from].group].x);
      if (seen < 0.02) continue;
      const color = this.toneOf(g);
      const strong = Math.sqrt(b.links / most);
      const loud = hot >= 0 ? (g === hot ? 1.3 : 0.18) : mix(1, 0.3, this.quiet.x);
      const pts: Array<[number, number, number]> = [];
      for (let i = 0; i < b.path.length; i += 3) pts.push(at(b.path[i], b.path[i + 1], b.path[i + 2]));
      ctx.strokeStyle = b.from < 0 ? theme.line : color;
      for (let i = 1; i < pts.length; i++) {
        const t = i / (pts.length - 1);
        ctx.lineWidth = b.from < 0 ? 1 / scale : mix(1.6 + 7 * strong, 1 + 2.5 * strong, t) * pts[i][2];
        ctx.globalAlpha = Math.min(1, alpha * seen * loud * (b.from < 0 ? 0.9 : 0.3) * smooth(0.62, 1.12, pts[i][2]) * 1.6);
        ctx.beginPath();
        ctx.moveTo(pts[i - 1][0], pts[i - 1][1]);
        ctx.lineTo(pts[i][0], pts[i][1]);
        ctx.stroke();
      }
      if (loud < 0.5) continue;
      const path = dust.get(color) ?? new Path2D();
      dust.set(color, path);
      for (let k = 0; k < Math.min(b.links, 90); k++) {
        const t = ((k * 0.61803 + b.to * 0.37) % 1) * (pts.length - 1);
        const i = Math.floor(t);
        const f = t - i;
        const o = 3 + 9 * ((k * 0.7548 + b.to * 0.11) % 1);
        const turn = k * 2.4;
        const p = i * 3;
        const q = Math.min(b.path.length - 3, p + 3);
        const [x, y, z] = at(mix(b.path[p], b.path[q], f) + Math.cos(turn) * o, mix(b.path[p + 1], b.path[q + 1], f) + Math.sin(turn * 1.7) * o, mix(b.path[p + 2], b.path[q + 2], f) + Math.sin(turn) * o);
        const r = 0.75 * z;
        path.rect(x - r, y - r, r * 2, r * 2);
      }
    }
    for (const [color, path] of dust) {
      ctx.globalAlpha = alpha * 0.75;
      ctx.fillStyle = color;
      ctx.fill(path);
    }
    ctx.globalAlpha = 1;
  }

  /** The links of whatever is in focus, and the links a comparison added or removed. */
  private drawFocus(near: ReturnType<ChartEngine["nearby"]>, scale: number): void {
    const { ctx, theme, atlas, model } = this;
    if (!atlas || !model) return;
    if (near.links.length > 0) {
      const curves = near.links.slice(0, 400).map(([a, b, guess, agent]) => ({ c: this.link(a, b), guess, agent }));
      const solid = new Path2D();
      const dashed = new Path2D();
      const agentPath = new Path2D();
      for (const { c, guess, agent } of curves) {
        if (agent) trace(agentPath, c);
        else trace(guess ? dashed : solid, c);
      }
      ctx.strokeStyle = theme.gaze;
      ctx.lineWidth = 1.4 / scale;
      ctx.globalAlpha = Math.max(0.46, Math.min(0.9, 6 / Math.sqrt(near.links.length + 20)));
      ctx.stroke(solid);
      ctx.setLineDash([5 / scale, 4 / scale]);
      ctx.stroke(dashed);
      ctx.strokeStyle = theme.kinds.contract;
      ctx.stroke(agentPath);
      ctx.setLineDash([]);
      // One pulse runs along each link, from what depends to what it depends on.
      if (this.ping.x < 1 && this.selected >= 0) {
        const t = smooth(0, 0.9, this.ping.x);
        ctx.fillStyle = theme.gaze;
        ctx.globalAlpha = 1 - smooth(0.7, 1, this.ping.x);
        ctx.beginPath();
        for (const { c } of curves) {
          const [x, y] = along(c, t);
          ctx.moveTo(x + 2.4 / scale, y);
          ctx.arc(x, y, 2.4 / scale, 0, Math.PI * 2);
        }
        ctx.fill();
      }
      ctx.globalAlpha = 1;
    }
    if (!this.overlay) return;
    for (const [pairs, color, dash] of [[this.overlay.removed, theme.danger, true], [this.overlay.added, theme.good, false]] as const) {
      const path = new Path2D();
      for (const [from, to] of pairs) {
        const a = atlas.slot[model.byId.get(from)?.index ?? -1] ?? -1;
        const b = atlas.slot[model.byId.get(to)?.index ?? -1] ?? -1;
        if (a < 0 || b < 0) continue;
        near.lit.add(a);
        near.lit.add(b);
        trace(path, this.link(a, b));
      }
      ctx.strokeStyle = color;
      ctx.lineWidth = 1.8 / scale;
      ctx.globalAlpha = 0.95;
      if (dash) ctx.setLineDash([5 / scale, 4 / scale]);
      ctx.stroke(path);
      ctx.setLineDash([]);
      ctx.globalAlpha = 1;
    }
  }

  private isLit(i: number, lit: Set<number>, hot: number): boolean {
    const s = this.atlas!.syms[i];
    return lit.has(i) || s.group === hot || s.file === this.hoverFile || (this.emphasis?.has(s.node.id) ?? false);
  }

  private colorOf(s: Sym): string {
    return this.colorBy === "group" ? this.theme.tones[this.atlas!.groups[s.group].tone] : this.theme.kinds[s.node.group];
  }

  /** Symbols, in screen space so that marks stay crisp. */
  private drawMarks(near: ReturnType<ChartEngine["nearby"]>): void {
    const { ctx, camera, theme, atlas, now } = this;
    const { syms } = atlas!;
    const scale = camera.scale;
    const all = !this.subject();
    const hot = this.hot();
    const top = this.layout === "web" ? 26 : 13;
    // Far, middle and near. Only the tree has depth; elsewhere everything lands in the last.
    const layers = [new Map<string, Path2D>(), new Map<string, Path2D>(), new Map<string, Path2D>()];
    const faint = new Path2D();
    for (let i = 0; i < syms.length; i++) {
      if (now.r[i] < 0.15) continue;
      const [x, y] = camera.toScreen(now.x[i], now.y[i]);
      if (x < -30 || y < -30 || x > camera.width + 30 || y > camera.height + 30) continue;
      const seen = this.visible(i);
      let r = Math.min(top, Math.max(1.15 * seen, now.r[i] * scale));
      if (i === this.hovered) r = Math.max(r, 3) * (1 + 0.45 * this.hoverSize.x);
      if (i === this.selected || i === this.held) r = Math.max(r * 1.2, 5);
      let path = faint;
      if (all || this.isLit(i, near.lit, hot)) {
        const layer = layers[now.k[i] < 0.96 ? 0 : now.k[i] < 1.03 ? 1 : 2];
        const color = i === this.selected ? theme.gaze : this.colorOf(syms[i]);
        path = layer.get(color) ?? new Path2D();
        layer.set(color, path);
      }
      mark(path, syms[i].node.group, x, y, r);
    }
    ctx.globalAlpha = 0.24;
    ctx.fillStyle = theme.muted;
    ctx.fill(faint);
    const depth = this.layout === "tree";
    const ringed = this.layout === "web" && scale > 0.7;
    layers.forEach((layer, l) => {
      for (const [color, path] of layer) {
        ctx.globalAlpha = depth ? [0.5, 0.8, 1][l] : 1;
        if (ringed) {
          ctx.strokeStyle = theme.ground;
          ctx.lineWidth = 1.6;
          ctx.stroke(path);
        }
        ctx.fillStyle = color;
        ctx.fill(path);
      }
    });
    ctx.globalAlpha = 1;

    if (this.selected >= 0) {
      const [x, y] = camera.toScreen(now.x[this.selected], now.y[this.selected]);
      const r = Math.max(5, Math.min(top, now.r[this.selected] * scale)) + 5;
      ctx.strokeStyle = theme.gaze;
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(x, y, r, 0, Math.PI * 2);
      ctx.stroke();
    }
  }

  private drawLabels(dt: number, near: ReturnType<ChartEngine["nearby"]>, of: (l: Layout) => number): boolean {
    const { ctx, camera, theme, now, ring, tree } = this;
    const atlas = this.atlas!;
    const rel = camera.scale / this.fitScale;
    const labels = new Map<string, Label>();
    const strength = of(this.layout);
    const hot = this.hot();
    const onRing = this.layout === "ring" && ring !== null;
    const sideOf = (a: number) => (Math.abs(Math.sin(a)) < 0.2 ? 0 : Math.sign(Math.sin(a)));

    const name = (i: number, want: number) => {
      const [x, y] = camera.toScreen(now.x[i], now.y[i]);
      const r = Math.min(26, Math.max(now.r[i] * camera.scale, 3));
      const base = { text: clip(atlas.syms[i].node.name, i === near.focus ? 60 : this.slim ? 15 : 24), size: 12, weight: 520, mono: true, want };
      if (onRing) {
        const a = ring.angle[i];
        labels.set(`s${i}`, { ...base, x: x + Math.sin(a) * (r + 6), y: y - Math.cos(a) * (r + 9), side: sideOf(a) });
      } else labels.set(`s${i}`, { ...base, x, y: y + r + 10, side: 0 });
    };

    // Order is priority: focus first, then groups, then modules, then symbols by height.
    if (near.focus >= 0 && (this.selected >= 0 || this.held >= 0)) name(near.focus, 1);
    if (onRing && !this.slim) {
      atlas.groups.forEach((g, i) => {
        const a = middle(ring.groups[i]);
        const [x, y] = camera.toScreen(...polar(a, RING.label));
        const want = this.seen[i].x * (hot === i || !this.subject() ? 1 : 0.55) * strength;
        labels.set(`g${g.id}`, { text: shortName(g.name), x: x + Math.sin(a) * 7, y: y - Math.cos(a) * 11, side: sideOf(a), size: 15, weight: 650, want });
      });
      const order = atlas.sections.map((_, i) => i).sort((a, b) => atlas.sections[b].count - atlas.sections[a].count);
      for (const i of order) {
        const s = atlas.sections[i];
        const arc = ring.sections[i];
        const room = (arc.a1 - arc.a0) * RING.label * camera.scale;
        if (atlas.groups[s.group].sections.length < 2 || room < 15) continue;
        const a = middle(arc);
        const [x, y] = camera.toScreen(...polar(a, RING.label));
        const want = this.seen[s.group].x * (this.subject() ? (hot === s.group ? 1 : 0) : 1) * strength;
        labels.set(`m${s.group}/${s.id}`, { text: clip(shortName(s.name), 20), x: x + Math.sin(a) * 7, y: y - Math.cos(a) * 9, side: sideOf(a), size: 12, weight: 480, soft: true, want });
      }
    }
    if (this.layout === "web" && strength > 0.01) {
      const spot = (key: string, text: string, members: number[], size: number, want: number) => {
        // The middle of a cluster is its median: one stray must not drag the name away.
        const on = members.filter((i) => now.r[i] > 0.3);
        if (on.length === 0 || want <= 0) return;
        const mx = on.map((i) => now.x[i]).sort((a, b) => a - b)[on.length >> 1];
        const my = on.map((i) => now.y[i]).sort((a, b) => a - b)[on.length >> 1];
        const [x, y] = camera.toScreen(mx, my);
        labels.set(key, { text, x, y, side: 0, size, weight: 650, soft: size < 14, want });
      };
      const run = (sections: number[]) => sections.flatMap((s) => atlas.sections[s].files.flatMap((f) => Array.from({ length: atlas.files[f].end - atlas.files[f].start }, (_, k) => atlas.files[f].start + k)));
      const groupsWant = (this.subject() ? 0.3 : 1) * (1 - smooth(2.4, 4, rel)) * strength;
      atlas.groups.forEach((g, i) => (g.tone > 0 || rel > 1.6 || g.count * 30 > atlas.syms.length) && spot(`g${g.id}`, shortName(g.name), run(g.sections), 16, hot === i ? strength : groupsWant));
      if (rel > 1.5 && !this.subject()) {
        const want = smooth(1.5, 2.2, rel) * (1 - smooth(7, 11, rel)) * strength;
        atlas.sections.forEach((s, i) => s.count > 3 && spot(`m${s.group}/${s.id}`, shortName(s.name), run([i]), 13, want));
      }
    }
    if (this.layout === "tree" && tree && strength > 0.01) {
      const lens = this.view();
      const mid = this.midY();
      const order = atlas.sections.map((_, i) => i).sort((a, b) => (b === tree.trunk ? 1 : 0) - (a === tree.trunk ? 1 : 0) || atlas.sections[b].count - atlas.sections[a].count);
      for (const i of order) {
        const s = atlas.sections[i];
        const c = tree.at[i];
        const trunk = i === tree.trunk;
        const [x, y, k] = project(c.x, trunk ? 0 : c.y + c.r, c.z, lens, mid);
        const [sx, sy] = camera.toScreen(x, y);
        const want = this.seen[s.group].x * (this.subject() ? (hot === s.group ? 1 : 0) : smooth(0.86, 0.98, k + (rel - 1) * 0.1)) * strength;
        labels.set(`m${s.group}/${s.id}`, { text: clip(shortName(s.name), 24), x: sx, y: trunk ? sy + 16 : sy - 9, side: 0, size: trunk ? 15 : 12, weight: trunk ? 650 : 540, soft: !trunk, want });
      }
      const span = tree.radius * 1.06;
      for (let l = 0; l < tree.layers; l += Math.ceil(tree.layers / 16)) {
        // The leftmost point of the ring stays leftmost however the tree is turned.
        const [x, y] = project(-Math.cos(lens.yaw) * span, l * tree.layerHeight, -Math.sin(lens.yaw) * span, lens, mid);
        const [sx, sy] = camera.toScreen(x, y);
        labels.set(`l${l}`, { text: `Layer ${l}`, x: sx + (this.slim ? 4 : -8), y: sy, side: this.slim ? 1 : -1, size: 12, weight: 480, soft: true, want: strength });
      }
    }

    const tall = (list: number[]) => list.sort((a, b) => atlas.syms[b].height - atlas.syms[a].height || a - b);
    if (this.selected >= 0 || this.held >= 0 || this.overlay) {
      for (const i of tall([...near.lit]).slice(0, rel > 1.5 ? 60 : 24)) if (i !== near.focus) name(i, 1);
    } else if (this.emphasis) {
      const chosen = atlas.syms.flatMap((s, i) => (this.emphasis!.has(s.node.id) && now.r[i] > 0.3 ? [i] : []));
      for (const i of tall(chosen).slice(0, 40)) name(i, 1);
    } else {
      const inView: number[] = [];
      const deep = smooth(1.8, 3, rel);
      for (let i = 0; i < now.x.length; i++) {
        const s = atlas.syms[i];
        if (now.r[i] < 0.3 || (deep === 0 && s.height < 0.5 && now.x.length > 40) || (this.subject() && !this.isLit(i, near.lit, hot))) continue;
        const [x, y] = camera.toScreen(now.x[i], now.y[i]);
        if (x > 0 && y > 0 && x < camera.width && y < camera.height) inView.push(i);
      }
      const atRest = this.slim ? 0 : now.x.length <= 40 ? 40 : this.layout === "web" ? 12 : 0;
      tall(inView).slice(0, deep > 0 ? 180 : atRest).forEach((i, k) => name(i, (k < atRest ? 1 : deep) * strength));
    }

    if (onRing && this.slim && strength > 0.01 && this.selected < 0) this.drawArcNames(strength);
    let fading = false;
    const taken: Array<[number, number, number, number]> = [];
    const speed = dt === 0 || prefersReduced.current ? 1 : 1 - Math.exp(-dt * 16);
    ctx.textBaseline = "middle";
    ctx.lineJoin = "round";
    const kept = new Set<string>();
    for (const [key, l] of labels) {
      if (l.x < -80 || l.y < -20 || l.x > camera.width + 80 || l.y > camera.height + 20) continue;
      ctx.font = `${l.weight} ${l.size}px ${l.mono ? '"Atkinson Hyperlegible Mono Variable"' : '"Atkinson Hyperlegible Next Variable"'}, sans-serif`;
      const w = ctx.measureText(l.text).width;
      const h = l.size * 0.68;
      let x0 = l.side < 0 ? l.x - w : l.side > 0 ? l.x : l.x - w / 2;
      // The whole ring is meant to be in view, so its names stay on the screen too.
      if (onRing && rel < 1.3) x0 = Math.max(6, Math.min(x0, camera.width - camera.inset.x - w - 6));
      const clear = taken.every(([a, b, c, d]) => x0 + w + 5 < a || x0 - 5 > c || l.y + h < b || l.y - h > d);
      const want = clear ? l.want : 0;
      if (want > 0.02) taken.push([x0, l.y - h, x0 + w, l.y + h]);
      const was = this.labelAlpha.get(key) ?? 0;
      let alpha = was + (want - was) * speed;
      if (Math.abs(alpha - want) < 0.02) alpha = want;
      else fading = true;
      kept.add(key);
      this.labelAlpha.set(key, alpha);
      if (alpha <= 0.01) continue;
      ctx.globalAlpha = alpha;
      ctx.textAlign = "center";
      ctx.strokeStyle = theme.halo;
      ctx.lineWidth = 4;
      ctx.strokeText(l.text, x0 + w / 2, l.y);
      ctx.fillStyle = key === `s${this.selected}` ? theme.gaze : l.soft ? theme.muted : theme.text;
      ctx.fillText(l.text, x0 + w / 2, l.y);
    }
    ctx.globalAlpha = 1;
    for (const key of this.labelAlpha.keys()) if (!kept.has(key)) this.labelAlpha.delete(key);
    return fading;
  }

  /** Group names that follow the curve of their own arc, turned so none is upside down. */
  private drawArcNames(alpha: number): void {
    const { ctx, camera, theme, ring } = this;
    ctx.font = '620 12px "Atkinson Hyperlegible Next Variable", sans-serif';
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillStyle = theme.text;
    const [cx, cy] = camera.toScreen(0, 0);
    const radius = (RING.arc + RING.band) * camera.scale + 11;
    const dpr = this.canvas.width / camera.width;
    this.atlas!.groups.forEach((g, i) => {
      const arc = ring!.groups[i];
      const text = shortName(g.name);
      const width = ctx.measureText(text).width;
      if (width > (arc.a1 - arc.a0) * radius) return;
      const mid = middle(arc);
      const below = Math.cos(mid) < 0;
      ctx.globalAlpha = alpha * this.seen[i].x * (this.hot() === i || !this.subject() ? 1 : 0.5);
      let at = mid + ((below ? 1 : -1) * width) / 2 / radius;
      for (const letter of text) {
        const step = ctx.measureText(letter).width / radius;
        at += ((below ? -1 : 1) * step) / 2;
        const turn = below ? at + Math.PI : at;
        ctx.setTransform(dpr * Math.cos(turn), dpr * Math.sin(turn), -dpr * Math.sin(turn), dpr * Math.cos(turn), dpr * (cx + Math.sin(at) * radius), dpr * (cy - Math.cos(at) * radius));
        ctx.fillText(letter, 0, 0);
        at += ((below ? -1 : 1) * step) / 2;
      }
    });
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.globalAlpha = 1;
  }
}


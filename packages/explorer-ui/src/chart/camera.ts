import { projectFlick, SPRINGS, SpringValue } from "../motion/springs";

export interface Bounds {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

interface Anchor {
  wx: number;
  wy: number;
  sx: number;
  sy: number;
}

/**
 * A camera on springs. Zoom is stored as a logarithm so each step feels the same size at any
 * depth, and every move can be interrupted: grab the map mid-flight and it stops in your hand.
 */
export class Camera {
  readonly x = new SpringValue(0, SPRINGS.cam);
  readonly y = new SpringValue(0, SPRINGS.cam);
  readonly z = new SpringValue(0, SPRINGS.cam);
  /** Pixels covered on the right by the inspector; the view centres in what is left. */
  readonly inset = new SpringValue(0, SPRINGS.sd);
  /** Share of the height covered from below by the phone sheet, 0 to 1. */
  readonly sheet = new SpringValue(0, SPRINGS.sd);
  width = 1;
  height = 1;
  minZ = Math.log(0.2);
  maxZ = Math.log(8);
  private anchor: Anchor | null = null;

  get scale(): number {
    return Math.exp(this.z.x);
  }

  get cx(): number {
    return (this.width - this.inset.x) / 2;
  }

  get cy(): number {
    return (this.height * (1 - this.sheet.x)) / 2;
  }

  toScreen(wx: number, wy: number): [number, number] {
    const s = this.scale;
    return [(wx - this.x.x) * s + this.cx, (wy - this.y.x) * s + this.cy];
  }

  toWorld(sx: number, sy: number): [number, number] {
    const s = this.scale;
    return [(sx - this.cx) / s + this.x.x, (sy - this.cy) / s + this.y.x];
  }

  /** Stops any flight where it is. */
  grab(): void {
    this.anchor = null;
    for (const v of [this.x, this.y, this.z]) v.jump(v.x);
  }

  /** Moves 1:1 with the pointer. */
  panBy(dx: number, dy: number): void {
    const s = this.scale;
    this.x.jump(this.x.x - dx / s);
    this.y.jump(this.y.x - dy / s);
  }

  /** Lets go with a velocity in pixels per second. */
  release(vx: number, vy: number): void {
    const s = this.scale;
    for (const [axis, v] of [[this.x, -vx / s], [this.y, -vy / s]] as const) {
      axis.spring = SPRINGS.cam;
      axis.v = v;
      axis.target = projectFlick(axis.x, v);
    }
  }

  /** Zooms while holding the world point under `sx, sy` still. */
  zoomAt(sx: number, sy: number, delta: number, immediate = false): void {
    const [wx, wy] = this.toWorld(sx, sy);
    this.anchor = { wx, wy, sx, sy };
    this.z.spring = SPRINGS.sf;
    const target = Math.min(this.maxZ, Math.max(this.minZ, this.z.target + delta));
    if (immediate) {
      this.z.jump(target);
      this.applyAnchor();
    } else {
      this.z.target = target;
    }
  }

  flyTo(x: number, y: number, scale = Math.exp(this.z.target), jump = false): void {
    this.anchor = null;
    const z = Math.min(this.maxZ, Math.max(this.minZ, Math.log(scale)));
    for (const [axis, to] of [[this.x, x], [this.y, y], [this.z, z]] as const) {
      axis.spring = SPRINGS.cam;
      if (jump) axis.jump(to);
      else axis.target = to;
    }
  }

  fit(b: Bounds, padding = 48, jump = false, maxScale = Infinity): void {
    const w = Math.max(60, this.width - this.inset.target - padding * 2);
    const h = Math.max(60, this.height * (1 - this.sheet.target) - padding * 2);
    const scale = Math.min(w / Math.max(1, b.x1 - b.x0), h / Math.max(1, b.y1 - b.y0), maxScale);
    this.flyTo((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2, scale, jump);
  }

  tick(dt: number): boolean {
    const moving = [
      this.z.tick(dt, 0.0005),
      this.inset.tick(dt, 0.3),
      this.sheet.tick(dt, 0.0005),
      this.x.tick(dt, 0.05 / this.scale),
      this.y.tick(dt, 0.05 / this.scale),
    ];
    if (this.anchor) {
      this.applyAnchor();
      if (!moving[0]) this.anchor = null;
    }
    return moving.some(Boolean);
  }

  private applyAnchor(): void {
    const a = this.anchor;
    if (!a) return;
    const s = this.scale;
    this.x.jump(a.wx - (a.sx - this.cx) / s);
    this.y.jump(a.wy - (a.sy - this.cy) / s);
  }
}

export interface GestureHandlers {
  wake: () => void;
  /** Return true to take the drag for an item instead of panning. */
  onDragStart?: (sx: number, sy: number, event: PointerEvent) => boolean;
  onDrag?: (sx: number, sy: number) => void;
  onDragEnd?: () => void;
  onTap?: (sx: number, sy: number, event: PointerEvent) => void;
  onHover?: (sx: number, sy: number, inside: boolean) => void;
}

const TAP_SLOP = 5;

/** Pan, flick, wheel zoom, trackpad pinch and two-finger touch zoom. Returns a cleanup function. */
export function bindGestures(el: HTMLElement, camera: Camera, on: GestureHandlers): () => void {
  const pointers = new Map<number, { x: number; y: number }>();
  let mode: "idle" | "press" | "pan" | "item" | "pinch" = "idle";
  let start = { x: 0, y: 0 };
  let trail: Array<{ x: number; y: number; t: number }> = [];
  let pinch = 0;

  const local = (e: { clientX: number; clientY: number }) => {
    const r = el.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  const spread = () => {
    const [a, b] = [...pointers.values()];
    return { d: Math.hypot(a.x - b.x, a.y - b.y), x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
  };

  const down = (e: PointerEvent) => {
    if (e.button !== 0 || (e.target as Element).closest("[data-no-pan]")) return;
    const p = local(e);
    pointers.set(e.pointerId, p);
    camera.grab();
    if (pointers.size === 2) {
      if (mode === "item") on.onDragEnd?.();
      mode = "pinch";
      pinch = spread().d;
      return;
    }
    mode = "press";
    start = p;
    trail = [{ ...p, t: e.timeStamp }];
  };

  const move = (e: PointerEvent) => {
    const p = local(e);
    const prev = pointers.get(e.pointerId);
    if (!prev) {
      if (e.pointerType !== "touch") on.onHover?.(p.x, p.y, true);
      return;
    }
    pointers.set(e.pointerId, p);
    if (mode === "pinch") {
      const s = spread();
      camera.zoomAt(s.x, s.y, Math.log(s.d / Math.max(1, pinch)), true);
      pinch = s.d;
      on.wake();
      return;
    }
    if (mode === "press" && Math.hypot(p.x - start.x, p.y - start.y) > TAP_SLOP) {
      // Capture only once it is a drag, so plain clicks still reach buttons underneath.
      el.setPointerCapture(e.pointerId);
      mode = on.onDragStart?.(start.x, start.y, e) ? "item" : "pan";
      el.dataset.dragging = "";
    }
    if (mode === "pan") {
      camera.panBy(p.x - prev.x, p.y - prev.y);
      trail.push({ ...p, t: e.timeStamp });
      if (trail.length > 6) trail.shift();
      on.wake();
    } else if (mode === "item") {
      on.onDrag?.(p.x, p.y);
      on.wake();
    }
  };

  const up = (e: PointerEvent) => {
    if (!pointers.delete(e.pointerId)) return;
    const p = local(e);
    if (mode === "press" && e.type === "pointerup") on.onTap?.(p.x, p.y, e);
    if (mode === "item") on.onDragEnd?.();
    if (mode === "pan") {
      const first = trail[0];
      const dt = (e.timeStamp - first.t) / 1000;
      const rested = e.timeStamp - trail[trail.length - 1].t > 60;
      if (dt > 0.01 && !rested) camera.release((p.x - first.x) / dt, (p.y - first.y) / dt);
    }
    if (mode !== "press") {
      // The browser still fires a click after a drag; swallow that one.
      const swallow = (ev: Event) => ev.stopPropagation();
      el.addEventListener("click", swallow, { capture: true, once: true });
      setTimeout(() => el.removeEventListener("click", swallow, { capture: true }), 0);
    }
    mode = "idle";
    delete el.dataset.dragging;
    on.wake();
  };

  const wheel = (e: WheelEvent) => {
    if ((e.target as Element).closest("[data-no-pan]")) return;
    e.preventDefault();
    const p = local(e);
    if (e.shiftKey) {
      camera.grab();
      camera.panBy(-e.deltaX || -e.deltaY, 0);
    } else {
      const unit = e.deltaMode === 1 ? 16 : 1;
      const speed = e.ctrlKey ? 0.01 : 0.0022;
      camera.zoomAt(p.x, p.y, -e.deltaY * unit * speed);
    }
    on.wake();
  };

  const leave = () => on.onHover?.(0, 0, false);

  el.addEventListener("pointerdown", down);
  el.addEventListener("pointermove", move);
  el.addEventListener("pointerup", up);
  el.addEventListener("pointercancel", up);
  el.addEventListener("pointerleave", leave);
  el.addEventListener("wheel", wheel, { passive: false });
  return () => {
    el.removeEventListener("pointerdown", down);
    el.removeEventListener("pointermove", move);
    el.removeEventListener("pointerup", up);
    el.removeEventListener("pointercancel", up);
    el.removeEventListener("pointerleave", leave);
    el.removeEventListener("wheel", wheel);
  };
}

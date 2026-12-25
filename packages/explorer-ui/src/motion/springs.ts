/**
 * Motion physics for CodeGraph.
 *
 * Every movement is a unit-mass spring described by stiffness `k` and damping ratio `z`.
 * CSS transitions use the same springs, sampled into `linear()` easings by `generate.ts`,
 * so a menu and the map camera obey one set of laws.
 */
export interface Spring {
  /** Stiffness. Higher is faster. */
  k: number;
  /** Damping ratio. 1 never overshoots; below 1 bounces. */
  z: number;
}

export const SPRINGS = {
  /** Fades and colour. */
  ef: { k: 3800, z: 1 },
  /** Small generic transitions. */
  ed: { k: 1600, z: 1 },
  /** Chevrons, row padding, zoom steps. */
  sf: { k: 1400, z: 0.9 },
  /** Panels, tabs, boards re-arranging. */
  sd: { k: 700, z: 0.9 },
  /** Large, calm moves. */
  ss: { k: 300, z: 0.9 },
  /** Press release, menus, toasts, nodes returning home. */
  sb: { k: 560, z: 0.62 },
  /** Camera flights across the map: slower than any panel, because the distance is larger. */
  cam: { k: 90, z: 1 },
} as const satisfies Record<string, Spring>;

export type SpringName = keyof typeof SPRINGS;

const SETTLE = 0.005;

export interface SpringState {
  x: number;
  v: number;
}

/**
 * Advances a spring by `dt` seconds using the exact solution, not Euler steps, so motion is
 * identical at 30, 60 and 120 Hz and cannot explode after a dropped frame.
 */
export function step(state: SpringState, target: number, spring: Spring, dt: number): SpringState {
  const w = Math.sqrt(spring.k);
  const d = state.x - target;
  // At z = 1 the damped frequency is 0 and the underdamped form divides by zero.
  if (spring.z >= 1) {
    const e = Math.exp(-w * dt);
    const b = state.v + w * d;
    return { x: target + (d + b * dt) * e, v: (state.v - w * b * dt) * e };
  }
  const zw = spring.z * w;
  const wd = w * Math.sqrt(1 - spring.z * spring.z);
  const e = Math.exp(-zw * dt);
  const c = Math.cos(wd * dt);
  const s = Math.sin(wd * dt);
  const b = (state.v + zw * d) / wd;
  const x = e * (d * c + b * s);
  return { x: target + x, v: e * (b * wd * c - d * wd * s) - zw * x };
}

/** Progress of a 0 to 1 spring at `t` seconds. */
export function progress(spring: Spring, t: number): number {
  return step({ x: 0, v: 0 }, 1, spring, t).x;
}

/** Seconds until the spring stays within 0.5% of its target. */
export function settleTime(spring: Spring): number {
  const dt = 0.0005;
  let last = 0;
  for (let t = 0; t < 3; t += dt) {
    if (Math.abs(1 - progress(spring, t)) > SETTLE) last = t;
  }
  return last;
}

/** Samples the spring into a CSS `linear()` easing. */
export function toLinear(spring: Spring, points = 33): string {
  const total = settleTime(spring);
  const stops = Array.from({ length: points }, (_, i) => {
    if (i === points - 1) return "1";
    return String(Number(progress(spring, (i / (points - 1)) * total).toFixed(4)));
  });
  return `linear(${stops.join(", ")})`;
}

export function prefersReducedMotion(): boolean {
  return typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/** A live, interruptible value. Re-targeting keeps the current velocity. */
export class SpringValue {
  x: number;
  v = 0;
  target: number;
  spring: Spring;

  constructor(x: number, spring: Spring = SPRINGS.sd) {
    this.x = x;
    this.target = x;
    this.spring = spring;
  }

  jump(x: number): void {
    this.x = x;
    this.target = x;
    this.v = 0;
  }

  /** Returns true while the value is still moving. `rest` is in the value's own units. */
  tick(dt: number, rest = 0.01): boolean {
    if (this.x === this.target && this.v === 0) return false;
    if (prefersReduced.current) {
      this.jump(this.target);
      return false;
    }
    const next = step(this, this.target, this.spring, dt);
    this.x = next.x;
    this.v = next.v;
    if (Math.abs(this.x - this.target) < rest && Math.abs(this.v) < rest * 20) {
      this.jump(this.target);
      return false;
    }
    return true;
  }
}

/** Kept live so a mid-session change in system settings applies at once. */
export const prefersReduced = { current: prefersReducedMotion() };
if (typeof matchMedia !== "undefined") {
  matchMedia("(prefers-reduced-motion: reduce)").addEventListener("change", (e) => {
    prefersReduced.current = e.matches;
  });
}

/**
 * Where a flick would come to rest. Projecting the release velocity and springing to the result
 * gives momentum and settling from one mechanism, so a flick can be caught mid-flight.
 */
export function projectFlick(x: number, velocity: number, seconds = 0.22): number {
  return x + velocity * seconds;
}

/** Runs `frame` until it returns false. Calling `wake` again while running is free. */
export function createLoop(frame: (dt: number, now: number) => boolean) {
  let raf = 0;
  let last = 0;
  const tick = (now: number) => {
    // A backgrounded tab can hand us seconds at once; cap it so motion resumes, not teleports.
    // The cap can be generous because the springs are solved exactly: long frames stay on the curve.
    const dt = last === 0 ? 1 / 60 : Math.min((now - last) / 1000, 1 / 4);
    last = now;
    if (frame(dt, now)) {
      raf = requestAnimationFrame(tick);
    } else {
      raf = 0;
      last = 0;
    }
  };
  return {
    wake() {
      if (raf === 0) raf = requestAnimationFrame(tick);
    },
    stop() {
      cancelAnimationFrame(raf);
      raf = 0;
      last = 0;
    },
  };
}

import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { motionCss } from "./css";
import { progress, SPRINGS, settleTime, step, SpringValue } from "./springs";

describe("spring physics", () => {
  it("matches the settle times in the motion spec", () => {
    const spec = { ef: 121, ed: 186, sf: 146, sd: 207, ss: 316, sb: 378 } as const;
    for (const [name, ms] of Object.entries(spec)) {
      const actual = settleTime(SPRINGS[name as keyof typeof spec]) * 1000;
      expect(Math.abs(actual - ms), `${name} settled at ${actual}`).toBeLessThanOrEqual(1.5);
    }
  });

  it("overshoots only on the bouncy spring", () => {
    const peak = (z: number, k: number) =>
      Math.max(...Array.from({ length: 1000 }, (_, i) => progress({ z, k }, i / 1000)));
    expect(peak(SPRINGS.sb.z, SPRINGS.sb.k)).toBeCloseTo(1.084, 2);
    expect(peak(1, 1600)).toBeLessThanOrEqual(1);
    expect(peak(SPRINGS.sd.z, SPRINGS.sd.k)).toBeLessThan(1.005);
  });

  it("is finite when critically damped, where the textbook underdamped form divides by zero", () => {
    expect(Number.isFinite(progress(SPRINGS.ef, 0.05))).toBe(true);
  });

  it("gives the same answer at any frame rate", () => {
    for (const spring of Object.values(SPRINGS)) {
      let fine = { x: 0, v: 40 };
      for (let i = 0; i < 24; i++) fine = step(fine, 100, spring, 1 / 240);
      const coarse = step({ x: 0, v: 40 }, 100, spring, 24 / 240);
      expect(fine.x).toBeCloseTo(coarse.x, 6);
      expect(fine.v).toBeCloseTo(coarse.v, 4);
    }
  });

  it("keeps velocity when interrupted", () => {
    const s = new SpringValue(0);
    s.target = 100;
    s.tick(0.03);
    const v = s.v;
    s.target = -50;
    expect(s.v).toBe(v);
  });

  it("has a stylesheet in sync with the constants", () => {
    const css = readFileSync(new URL("./motion.css", import.meta.url), "utf8").replace(/\r\n/g, "\n");
    expect(css).toBe(motionCss());
  });
});

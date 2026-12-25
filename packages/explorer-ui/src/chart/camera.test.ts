import { describe, expect, it } from "vitest";
import { Camera } from "./camera";

const make = () => {
  const c = new Camera();
  c.width = 1000;
  c.height = 600;
  return c;
};

describe("camera", () => {
  it("holds the point under the pointer still while zooming", () => {
    const c = make();
    c.flyTo(120, -40, 1.5, true);
    const [wx, wy] = c.toWorld(730, 140);
    c.zoomAt(730, 140, 0.8);
    for (let i = 0; i < 40; i++) {
      c.tick(1 / 60);
      const [sx, sy] = c.toScreen(wx, wy);
      expect(sx).toBeCloseTo(730, 4);
      expect(sy).toBeCloseTo(140, 4);
    }
    expect(c.scale).toBeCloseTo(1.5 * Math.exp(0.8), 3);
  });

  it("carries a flick onward, then comes to rest", () => {
    const c = make();
    c.release(-900, 0);
    let frames = 0;
    while (c.tick(1 / 60) && frames < 600) frames++;
    expect(c.x.x).toBeGreaterThan(150);
    expect(frames).toBeLessThan(180);
  });

  it("stops dead when grabbed mid-flight", () => {
    const c = make();
    c.flyTo(900, 0, 2);
    for (let i = 0; i < 6; i++) c.tick(1 / 60);
    const held = c.x.x;
    c.grab();
    c.tick(1 / 60);
    expect(c.x.x).toBe(held);
  });

  it("fits into the space the inspector leaves", () => {
    const c = make();
    c.inset.jump(400);
    c.fit({ x0: 0, y0: 0, x1: 100, y1: 100 }, 20, true);
    const [right] = c.toScreen(100, 0);
    expect(right).toBeLessThanOrEqual(600);
  });
});

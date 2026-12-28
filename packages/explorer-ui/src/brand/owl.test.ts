import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { GAZE, Owl, ringsOf } from "./Owl";
import { ART } from "./owlArt";

const read = (path: string) =>
  readFileSync(new URL(`../../../../${path}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const master = (theme: string) => read(`assets/brand/cartographer-${theme}.svg`);
const css = readFileSync(new URL("../styles.css", import.meta.url), "utf8").replace(/\r\n/g, "\n");
const parts = (d: string) => d.split(/(?=M)/).filter(Boolean);

describe("the logo", () => {
  it("draws the same lines and eyes as the master files", () => {
    // If this fails, the masters changed: run `pnpm logo`.
    for (const theme of ["dark", "light"]) {
      const svg = master(theme);
      expect(svg).toContain(ART.eyes);
      expect(svg).toContain(ART.sockets);
      for (const p of parts(ART.structure)) expect(svg).toContain(p);
    }
  });

  it("uses the masters' own colours in each theme", () => {
    const [dark, light] = css.split(':root[data-theme="light"]');
    for (const [theme, block] of [["dark", dark], ["light", light]]) {
      const svg = master(theme);
      const token = (name: string) => block.match(new RegExp(`--owl-${name}: (#\\w+)`))![1].toUpperCase();
      for (const name of ["line", "feather", "fine", "body", "socket", "eye"]) expect(svg, `${theme} ${name}`).toContain(token(name));
    }
  });

  it("is the same full drawing at every size", () => {
    const shapes = (size: number) => [...renderToStaticMarkup(createElement(Owl, { size })).matchAll(/ d="([^"]+)"/g)].map((m) => m[1]);
    const full = shapes(640);
    expect(full.join("")).toContain(parts(ART.fine)[0]);
    for (const size of [16, 24, 40, 96]) expect(shapes(size)).toEqual(full);
  });

  it("is the whole owl in the browser tab and in the plugin", () => {
    const lines = (svg: string) => [...svg.matchAll(/ d="([^"]+)"/g)].map((m) => m[1]);
    expect(lines(read("packages/explorer-ui/public/favicon.svg"))).toEqual(lines(master("dark")));
    // If this fails, run `python3 scripts/sync_harness_manifests.py`.
    expect(read("plugins/antigravity/assets/logo.svg")).toBe(read("packages/explorer-ui/public/favicon.svg"));
  });

  it("wakes every line exactly once, ending at the eyes", () => {
    const rings = ringsOf(ART.fine);
    expect(rings.flatMap(parts).sort()).toEqual(parts(ART.fine).sort());
    const [x, y] = parts(rings[0])[0].match(/[\d.]+/g)!.map(Number);
    expect(Math.hypot(x - GAZE[0], y - GAZE[1])).toBeLessThan(120);
  });
});

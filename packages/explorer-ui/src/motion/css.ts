import { SPRINGS, settleTime, toLinear } from "./springs.ts";

const FALLBACK: Record<string, string> = {
  sb: "cubic-bezier(.2, 1.3, .4, 1)",
};

/** Builds the CSS custom properties that carry the springs into stylesheets. */
export function motionCss(): string {
  const names = Object.keys(SPRINGS) as Array<keyof typeof SPRINGS>;
  const easings = names.map((n) => `  --${n}: ${FALLBACK[n] ?? "cubic-bezier(.2, .8, .2, 1)"};`);
  const durations = names.map((n) => `  --${n}-t: ${Math.round(settleTime(SPRINGS[n]) * 1000)}ms;`);
  const sampled = names.map((n) => `    --${n}: ${toLinear(SPRINGS[n])};`);
  const reduced = names.map((n) => `    --${n}-t: 0.01ms;`);
  return [
    "/* Generated from springs.ts by `pnpm motion`. Do not edit by hand. */",
    ":root {",
    ...easings,
    ...durations,
    "}",
    "",
    "@supports (transition-timing-function: linear(0, 1)) {",
    "  :root {",
    ...sampled,
    "  }",
    "}",
    "",
    "@media (prefers-reduced-motion: reduce) {",
    "  :root {",
    ...reduced,
    "  }",
    "}",
    "",
  ].join("\n");
}

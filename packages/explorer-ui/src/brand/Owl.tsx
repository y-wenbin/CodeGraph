import { useId } from "react";
import { ART, type Circle } from "./owlArt";

/** Between the eyes, where waking ends. */
export const GAZE = [1222, 955] as const;
export const RINGS = 9;

const disc = ([x, y, r]: Circle) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${r * 2} 0a${r} ${r} 0 1 0 ${-r * 2} 0`;

/** Splits a drawing into rings around the eyes, so it can gather from the feather tips inward. */
export function ringsOf(d: string, rings = RINGS): string[] {
  const out = Array.from({ length: rings }, () => "");
  for (const part of d.split(/(?=M)/)) {
    const [x, y] = part.match(/-?[\d.]+/g)!.map(Number);
    out[Math.min(rings - 1, Math.floor(Math.hypot(x - GAZE[0], y - GAZE[1]) / (1040 / rings)))] += part;
  }
  return out;
}

/** Where the light falls on the feathers, cheeks, beak and toes. */
const SHEEN = [[200.5, 358, 928.8, 1692.6], [1149.5, 967, 1199.2, 1074], [1186.5, 967, 1269.4, 1012.7], [1234.8, 1470, 1473.7, 1520.6]];

/** The thinnest each line may be, in screen pixels. */
export const LEAST = { line: 0.42, feather: 0.24, fine: 0.13, eye: 0.3 };

const PIECES = [ART.fine, ART.feather, ART.structure, (ART.nodes as unknown as Circle[]).map(disc).join("")].map((d) => ringsOf(d));

/**
 * The logo: the whole drawing, at every size. `size` is its height. The --owl-* colours follow the
 * theme. Nothing is left out when it is small; its lines just stop getting thinner once a screen
 * could no longer show them, the way the map's do.
 */
export function Owl({ size, waking }: { size: number; waking?: boolean }) {
  const id = useId().replace(/\W/g, "");
  const frame = { width: Math.round(size * ART.ratio), height: size, viewBox: ART.box, "aria-hidden": true } as const;
  const least = (width: number, pixels: number) => Math.max(width, (pixels * Number(ART.box.split(" ")[3])) / size);
  const sheen = (i: number) => `url(#${id}${i})`;
  const after = (step: number) => (waking ? { animationDelay: `${step * 90}ms` } : undefined);
  return (
    <svg className={waking ? "owl waking" : "owl"} {...frame}>
      <defs>
        {SHEEN.map(([x1, y1, x2, y2], i) => (
          <linearGradient key={i} id={`${id}${i}`} gradientUnits="userSpaceOnUse" x1={x1} y1={y1} x2={x2} y2={y2}>
            <stop className="owl-near" />
            <stop className="owl-far" offset="1" />
          </linearGradient>
        ))}
      </defs>
      <path className="owl-plane" d={ART.planes} fill={sheen(0)} style={after(RINGS)} />
      {PIECES[0].map((fine, i) => (
        <g key={i} className="owl-ring" style={after(RINGS - 1 - i)}>
          <path className="owl-fine" d={fine} strokeWidth={least(2.6, LEAST.fine)} />
          <path className="owl-feather" d={PIECES[1][i]} strokeWidth={least(2.9, LEAST.feather)} />
          <path className="owl-line" d={PIECES[2][i]} strokeWidth={least(4.4, LEAST.line)} />
          <path className="owl-dot" d={PIECES[3][i]} />
        </g>
      ))}
      <g className="owl-ring" style={after(RINGS - 2)}>
        <path className="owl-dot" d={disc(ART.heart as unknown as Circle)} />
        <circle className="owl-core" cx={ART.heart[0]} cy={ART.heart[1]} r={10.5} strokeWidth={least(3.2, LEAST.line)} />
        <path className="owl-ankle" d={ART.ankles} />
        <path className="owl-line" d={ART.toeLinks} strokeWidth={least(3.7, LEAST.line)} />
        <path className="owl-facet" d={ART.toes} fill={sheen(3)} strokeWidth={least(3.5, LEAST.line)} />
      </g>
      <g className="owl-ring" style={after(RINGS)}>
        <path className="owl-facet" d={ART.malar} fill={sheen(1)} strokeWidth={least(2.2, LEAST.feather)} />
        <path className="owl-facet" d={ART.beak} fill={sheen(2)} strokeWidth={least(3.6, LEAST.line)} />
        <path className="owl-shade" d={ART.shade} />
        <path className="owl-join" d={ART.joins} strokeWidth={least(1.9, LEAST.feather)} />
        <path className="owl-dot" d={(ART.facePoints as unknown as Circle[]).map(disc).join("")} />
        <path className="owl-socket" d={ART.sockets} strokeWidth={least(3.3, LEAST.line)} />
      </g>
      <path className="owl-eye owl-lid" d={ART.eyes} strokeWidth={least(0, LEAST.eye)} style={after(RINGS + 2)} />
    </svg>
  );
}

import { useEffect, useLayoutEffect, useMemo, useRef, type ReactNode } from "react";
import { bindGestures, Camera, type Bounds } from "../chart/camera";
import type { Group } from "../model";
import { createLoop, SPRINGS, SpringValue } from "../motion/springs";
import { Icon, Mark } from "./Icon";

export interface BoardItem {
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
  title: string;
  sub?: string;
  group: Group;
  tone?: "center" | "active" | "quiet";
  /** Seconds before the card surfaces. */
  delay?: number;
  label?: string;
}

export interface BoardEdge {
  id: string;
  from: string;
  to: string;
  label?: string;
  inferred?: boolean;
  tone?: "accent" | "quiet";
}

interface Props {
  items: BoardItem[];
  edges: BoardEdge[];
  label: string;
  onOpen: (id: string) => void;
  /** Changes when the camera should reframe everything. */
  frame: string;
  inset: number;
  radial?: boolean;
  /** Edge id that carries the travelling pulse. A new `beat` replays it. */
  pulse?: { edge: string; beat: number } | null;
  ground?: ReactNode;
  /** A card the camera keeps in view, such as the current step of a flow. */
  follow?: string;
  /** Room to keep to the left of the first card, for lane names. */
  lead?: number;
  /** Extra top/bottom clearance in board pixels (e.g. for Flow player bar). */
  topPad?: number;
  bottomPad?: number;
  /** Share of the height the phone sheet covers. */
  sheet?: number;
}

/** Below this, card text is too small to read. Boards open here rather than shrink further. */
const READABLE = 0.78;

interface Body {
  x: SpringValue;
  y: SpringValue;
  w: number;
  h: number;
  homeX: number;
  homeY: number;
}

/**
 * A pannable board of cards joined by links. Cards keep their identity between data sets, so when
 * the subject changes the shared ones glide to their new places instead of being redrawn.
 */
export function Board({ items, edges, label, onOpen, frame, inset, radial, pulse, ground, follow, lead = 0, topPad = 0, bottomPad = 0, sheet = 0 }: Props) {
  const host = useRef<HTMLDivElement>(null);
  const plane = useRef<HTMLDivElement>(null);
  const dot = useRef<SVGCircleElement>(null);
  const live = useRef({ items, edges, radial, lead, topPad, bottomPad });
  live.current = { items, edges, radial, lead, topPad, bottomPad };

  const rig = useMemo(() => {
    const camera = new Camera();
    camera.minZ = Math.log(0.15);
    camera.maxZ = Math.log(2.2);
    return {
      camera,
      bodies: new Map<string, Body>(),
      travel: new SpringValue(1, { k: 60, z: 1 }),
      pulseEdge: "",
      sized: false,
      framed: "",
      held: "",
      grabX: 0,
      grabY: 0,
      wake: () => {},
    };
  }, []);

  const bounds = (): Bounds => {
    const list = live.current.items;
    return {
      x0: Math.min(...list.map((i) => i.x)) - live.current.lead,
      y0: Math.min(...list.map((i) => i.y)) - live.current.topPad,
      x1: Math.max(...list.map((i) => i.x + i.w)),
      y1: Math.max(...list.map((i) => i.y + i.h)) + live.current.bottomPad,
    };
  };
  const reframe = (jump: boolean, everything = false) => {
    const { items } = live.current;
    if (items.length === 0) return;
    const { camera } = rig;
    camera.fit(bounds(), 56, jump, 1.15);
    const first = items.find((i) => i.tone === "center" || i.tone === "active");
    // Radial impact views fit every ring in full so outer cards never clip past the board edge.
    const overview = everything || Boolean(live.current.radial);
    if (!overview && first && Math.exp(camera.z.target) < READABLE) {
      // Too much to show at once: start on the subject, without showing empty space past an edge.
      const b = bounds();
      const half = [(camera.width - camera.inset.target) / 2 / READABLE - 60, camera.cy / READABLE - 60];
      const lean = (at: number, lo: number, hi: number, h: number) =>
        hi - lo < h * 2 ? (lo + hi) / 2 : Math.max(lo + h, Math.min(at, hi - h));
      camera.flyTo(lean(first.x + first.w / 2, b.x0, b.x1, half[0]), lean(first.y + first.h / 2, b.y0, b.y1, half[1]), READABLE, jump);
    }
    rig.wake();
  };

  useEffect(() => {
    const el = host.current!;
    const { camera, bodies } = rig;
    const paint = () => {
      const s = camera.scale;
      const [ox, oy] = camera.toScreen(0, 0);
      plane.current!.style.transform = `translate(${ox}px, ${oy}px) scale(${s})`;
      for (const card of plane.current!.querySelectorAll<HTMLElement>("[data-card]")) {
        const b = bodies.get(card.dataset.card!);
        if (b) card.style.transform = `translate(${b.x.x}px, ${b.y.x}px)`;
      }
      for (const g of plane.current!.querySelectorAll<SVGGElement>("[data-edge]")) {
        const a = bodies.get(g.dataset.from!);
        const b = bodies.get(g.dataset.to!);
        if (!a || !b) continue;
        const { d, lx, ly } = route(a, b, live.current.radial ?? false);
        g.querySelector("path")!.setAttribute("d", d);
        const text = g.querySelector("text");
        text?.setAttribute("x", String(lx));
        text?.setAttribute("y", String(ly));
        if (g.dataset.edge === rig.pulseEdge && dot.current) {
          const path = g.querySelector("path")!;
          const p = path.getPointAtLength(path.getTotalLength() * Math.min(1, rig.travel.x));
          dot.current.setAttribute("cx", String(p.x));
          dot.current.setAttribute("cy", String(p.y));
        }
      }
      if (dot.current) {
        const t = rig.travel.x;
        dot.current.style.opacity = rig.pulseEdge && t < 1 ? String(Math.min(1, (1 - t) * 6)) : "0";
      }
    };
    const loop = createLoop((dt) => {
      let moving = camera.tick(dt);
      moving = rig.travel.tick(dt, 0.002) || moving;
      for (const b of bodies.values()) {
        const mx = b.x.tick(dt, 0.05);
        const my = b.y.tick(dt, 0.05);
        moving = mx || my || moving;
      }
      paint();
      return moving;
    });
    rig.wake = loop.wake;

    const unbind = bindGestures(el, camera, {
      wake: loop.wake,
      onDragStart: (sx, sy, event) => {
        const card = (event.target as Element).closest<HTMLElement>("[data-card]");
        const id = card?.dataset.card;
        const b = id ? bodies.get(id) : undefined;
        if (!id || !b) return false;
        const [wx, wy] = camera.toWorld(sx, sy);
        rig.held = id;
        rig.grabX = wx - b.x.x;
        rig.grabY = wy - b.y.x;
        return true;
      },
      onDrag: (sx, sy) => {
        const b = bodies.get(rig.held);
        if (!b) return;
        const [wx, wy] = camera.toWorld(sx, sy);
        b.x.jump(wx - rig.grabX);
        b.y.jump(wy - rig.grabY);
        for (const e of live.current.edges) {
          const other = e.from === rig.held ? e.to : e.to === rig.held ? e.from : "";
          const o = other ? bodies.get(other) : undefined;
          if (!o || other === rig.held) continue;
          o.x.spring = o.y.spring = SPRINGS.ss;
          o.x.target = o.homeX + (b.x.x - b.homeX) * 0.2;
          o.y.target = o.homeY + (b.y.x - b.homeY) * 0.2;
        }
      },
      onDragEnd: () => {
        rig.held = "";
        for (const b of bodies.values()) {
          b.x.spring = b.y.spring = SPRINGS.sb;
          b.x.target = b.homeX;
          b.y.target = b.homeY;
        }
      },
    });
    const observer = new ResizeObserver(() => {
      if (el.clientWidth === 0) return;
      camera.width = el.clientWidth;
      camera.height = el.clientHeight;
      const first = !rig.sized;
      rig.sized = true;
      reframe(first);
    });
    observer.observe(el);
    return () => {
      loop.stop();
      unbind();
      observer.disconnect();
      rig.sized = false;
    };
    // The rig is created once per mount and reads live props through a ref.
  }, [rig]);

  useLayoutEffect(() => {
    const { bodies } = rig;
    const known = new Set(bodies.keys());
    const ids = new Set(items.map((i) => i.id));
    for (const it of items) {
      const b = bodies.get(it.id);
      if (b) {
        b.x.spring = b.y.spring = SPRINGS.sd;
        b.x.target = it.x;
        b.y.target = it.y;
        Object.assign(b, { w: it.w, h: it.h, homeX: it.x, homeY: it.y });
        continue;
      }
      // Newcomers surface from a linked card that was already here, so the growth has an origin.
      const link = edges.find(
        (e) => (e.from === it.id && known.has(e.to)) || (e.to === it.id && known.has(e.from))
      );
      const parent = link ? bodies.get(link.from === it.id ? link.to : link.from) : undefined;
      const x = new SpringValue(parent ? parent.x.x : it.x, SPRINGS.sd);
      const y = new SpringValue(parent ? parent.y.x : it.y, SPRINGS.sd);
      x.target = it.x;
      y.target = it.y;
      bodies.set(it.id, { x, y, w: it.w, h: it.h, homeX: it.x, homeY: it.y });
    }
    for (const id of known) if (!ids.has(id)) bodies.delete(id);
    if (rig.sized && rig.framed !== frame) reframe(rig.framed === "");
    if (items.length > 0) rig.framed = frame;
    rig.wake();
  });

  useEffect(() => {
    rig.camera.inset.target = inset;
    rig.camera.sheet.target = sheet;
    if (rig.sized) reframe(false);
  }, [inset, sheet, rig]);

  useEffect(() => {
    const it = follow ? live.current.items.find((i) => i.id === follow) : undefined;
    if (!it || !rig.sized) return;
    const { camera } = rig;
    const scale = Math.max(READABLE, Math.exp(camera.z.target));
    const yShift = (live.current.bottomPad - live.current.topPad) / 2 / scale;
    camera.flyTo(it.x + it.w / 2, it.y + it.h / 2 + yShift, scale);
    rig.wake();
  }, [follow, rig]);

  useEffect(() => {
    rig.pulseEdge = pulse?.edge ?? "";
    if (!pulse) return;
    rig.travel.jump(0);
    rig.travel.target = 1;
    rig.wake();
  }, [pulse, rig]);

  return (
    <div className="board" ref={host} role="group" aria-label={label}>
      <div className="board-plane" ref={plane}>
        {ground}
        <svg className="board-links" width="1" height="1" aria-hidden="true">
          <defs>
            {["", "-accent"].map((t) => (
              <marker key={t} id={`tip${t}`} className={`tip${t}`} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto">
                <path d="M1 1.5 9 5 1 8.5z" />
              </marker>
            ))}
          </defs>
          {edges.map((e) => (
            <g key={e.id} data-edge={e.id} data-from={e.from} data-to={e.to} className={`link ${e.tone ?? ""} ${e.inferred ? "inferred" : ""}`}>
              <path markerEnd={radial ? undefined : `url(#tip${e.tone === "accent" ? "-accent" : ""})`} />
              {e.label && <text>{e.label}</text>}
            </g>
          ))}
          <circle ref={dot} className="pulse" r="6" style={{ opacity: 0 }} />
        </svg>
        {items.map((it) => (
          <div key={it.id} data-card={it.id} className="card-slot" style={{ width: it.w, height: it.h }}>
            <button
              type="button"
              className={`node ${it.tone ?? ""} g-${it.group}`}
              style={{ animationDelay: `${it.delay ?? 0}s` }}
              onClick={() => onOpen(it.id)}
              onFocus={(e) => {
                // Bring a tabbed-to card into view with the camera; undo the browser's own scroll.
                host.current!.scrollTo(0, 0);
                if (!e.currentTarget.matches(":focus-visible")) return;
                rig.camera.flyTo(it.x + it.w / 2, it.y + it.h / 2);
                rig.wake();
              }}
              aria-label={it.label ?? `${it.title}${it.sub ? `, ${it.sub}` : ""}`}
              title={it.title}
            >
              <Mark group={it.group} />
              <span className="node-text">
                <span className="node-title">{it.title}</span>
                {it.sub && <span className="node-sub">{it.sub}</span>}
              </span>
            </button>
          </div>
        ))}
      </div>
      <div className="zoomer" data-no-pan>
        <button type="button" className="icon-btn" aria-label="Zoom in" onClick={() => { rig.camera.zoomAt(rig.camera.cx, rig.camera.cy, 0.4); rig.wake(); }}>
          <Icon name="plus" />
        </button>
        <button type="button" className="icon-btn" aria-label="Zoom out" onClick={() => { rig.camera.zoomAt(rig.camera.cx, rig.camera.cy, -0.4); rig.wake(); }}>
          <Icon name="minus" />
        </button>
        <button type="button" className="icon-btn" aria-label="Fit everything" onClick={() => reframe(false, true)}>
          <Icon name="fit" />
        </button>
      </div>
    </div>
  );
}

function route(a: Body, b: Body, radial: boolean): { d: string; lx: number; ly: number } {
  const acx = a.x.x + a.w / 2;
  const acy = a.y.x + a.h / 2;
  const bcx = b.x.x + b.w / 2;
  const bcy = b.y.x + b.h / 2;
  if (radial) return { d: `M${acx} ${acy}L${bcx} ${bcy}`, lx: (acx + bcx) / 2, ly: (acy + bcy) / 2 };
  const forward = b.x.x - (a.x.x + a.w);
  if (forward > 8) {
    const x1 = a.x.x + a.w;
    const x2 = b.x.x - 2;
    const bend = Math.max(24, forward * 0.5);
    return {
      d: `M${x1} ${acy}C${x1 + bend} ${acy} ${x2 - bend} ${bcy} ${x2} ${bcy}`,
      lx: (x1 + x2) / 2,
      ly: (acy + bcy) / 2 - 7,
    };
  }
  // Backward or same-column links leave and arrive on the same side.
  const x1 = a.x.x + a.w;
  const x2 = b.x.x + b.w + 2;
  const out = Math.max(x1, x2) + 44;
  // A link of a card to itself needs room between its ends to be a loop.
  const leave = a === b ? -14 : 6;
  const arrive = a === b ? 14 : 6;
  return {
    d: `M${x1} ${acy + leave}C${out} ${acy + leave} ${out} ${bcy + arrive} ${x2} ${bcy + arrive}`,
    lx: out - 8,
    ly: (acy + bcy) / 2,
  };
}

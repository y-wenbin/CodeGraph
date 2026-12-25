import { useEffect, useMemo, useRef, useState } from "react";
import { buildAtlas } from "../chart/atlas";
import { ChartEngine, type ColorBy, type Hover, type Layout, type Overlay } from "../chart/engine";
import { Command, Empty } from "../components/bits";
import { Icon } from "../components/Icon";
import { kindLabel, shortName, type Group as Kind, type ProvenanceLayer } from "../model";
import { baseName, plural, useApp, useMedia, WIDE } from "../shell";
import { MapPanel, type Highlight } from "./MapPanel";

export interface MapFocus {
  ids: Set<string> | null;
  overlay: Overlay | null;
  caption: string;
}

const PANEL = 344;
const LAYOUTS: Array<{ id: Layout; name: string; asks: string }> = [
  { id: "ring", name: "Ring", asks: "What depends on what?" },
  { id: "web", name: "Web", asks: "What belongs together?" },
  { id: "tree", name: "Tree", asks: "What rests on what?" },
];

/** Remembers a choice between visits. */
function useKept<T extends string>(key: string, allowed: readonly T[], start: T): [T, (v: T) => void] {
  const [value, set] = useState<T>(() => {
    const kept = localStorage.getItem(key) as T | null;
    return kept && allowed.includes(kept) ? kept : start;
  });
  return [value, (v) => {
    localStorage.setItem(key, v);
    set(v);
  }];
}

export function MapView({ focus, onClearFocus, theme }: { focus: MapFocus | null; onClearFocus: () => void; theme: string }) {
  const { model, route, select, inset, sheet } = useApp();
  const wide = useMedia(WIDE);
  const host = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const engine = useRef<ChartEngine | null>(null);
  const picked = useRef<string | null>(null);
  const [hover, setHover] = useState<Hover | null>(null);
  const [layout, setLayout] = useKept<Layout>("codegraph.layout", ["ring", "web", "tree"], "ring");
  const [colorBy, setColorBy] = useKept<ColorBy>("codegraph.colour", ["group", "kind"], "group");
  const [panel, setPanel] = useKept("codegraph.map-panel", ["open", "closed"], "open");
  const [sheetOpen, setSheetOpen] = useState(false);
  const [hidden, setHidden] = useState<{ groups: Set<string>; kinds: Set<Kind>; provenances: Set<ProvenanceLayer> }>({
    groups: new Set(),
    kinds: new Set(),
    provenances: new Set(),
  });
  const [group, setGroup] = useState<string | null>(null);
  const [highlight, setHighlight] = useState<Highlight | null>(null);
  const atlas = useMemo(() => buildAtlas(model), [model]);

  const live = useRef({ select, atlas });
  live.current = { select, atlas };

  useEffect(() => {
    if (!canvas.current || !host.current) return;
    const e = new ChartEngine(canvas.current, host.current, {
      onSelect: (id) => {
        picked.current = id;
        if (id === null) setGroup(null);
        live.current.select(id);
      },
      onHover: setHover,
      onGroup: (g) => {
        const id = live.current.atlas.groups[g].id;
        setGroup((now) => (now === id ? null : id));
        live.current.select(null);
      },
    }, layout);
    engine.current = e;
    // Canvas text cannot wait for a web font by itself, so redraw once the faces are in.
    void document.fonts.ready.then(() => engine.current === e && e.refreshTheme());
    return () => {
      e.destroy();
      engine.current = null;
    };
    // The engine outlives every change of layout; `layout` only says where it starts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const selected = route.id ? model.byId.get(route.id) : undefined;
  useEffect(() => {
    // Whatever you ask to see is shown, even if its package or kind was hidden.
    const at = selected ? atlas.slot[selected.index] : -1;
    if (at < 0) return;
    const { group: g, node } = atlas.syms[at];
    setHidden((h) => {
      if (!h.groups.has(atlas.groups[g].id) && !h.kinds.has(node.group)) return h;
      return { ...h, groups: new Set([...h.groups].filter((x) => x !== atlas.groups[g].id)), kinds: new Set([...h.kinds].filter((x) => x !== node.group)) };
    });
  }, [selected, atlas]);
  const showPanel = !selected && (wide ? panel === "open" : sheetOpen);
  const covered = selected ? inset : showPanel && wide ? PANEL : 0;
  const lifted = selected ? sheet : showPanel && !wide ? 0.54 : 0;

  // Declared before the model effect, so the first view already leaves room for the panel.
  useEffect(() => engine.current?.setInset(covered, lifted), [covered, lifted]);
  const shown = useRef(0);
  useEffect(() => {
    engine.current?.setModel(model, atlas, shown.current === 0);
    shown.current++;
  }, [model, atlas]);
  useEffect(() => {
    engine.current?.setHidden(hidden.groups, hidden.kinds);
    engine.current?.setHiddenProvenances(hidden.provenances);
  }, [hidden, atlas]);
  useEffect(() => engine.current?.setLayout(layout), [layout]);
  useEffect(() => engine.current?.setColorBy(colorBy), [colorBy]);
  useEffect(() => engine.current?.setFocusGroup(group), [group, atlas]);
  useEffect(() => {
    // Something tapped on the map is already in view; only move when the choice came from elsewhere.
    engine.current?.select(route.id, picked.current !== route.id);
    picked.current = null;
  }, [route.id, model]);
  useEffect(() => engine.current?.refreshTheme(), [theme]);
  useEffect(() => {
    engine.current?.setEmphasis(focus?.ids ?? highlight?.ids ?? null);
    engine.current?.setOverlay(focus?.overlay ?? null);
  }, [focus, highlight]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.target !== e.currentTarget || e.metaKey || e.ctrlKey || e.altKey) return;
    const dir = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    const next = { r: "ring", w: "web", t: "tree" }[e.key] as Layout | undefined;
    if (dir && e.shiftKey && layout === "tree") engine.current?.turnBy(dir[0] / 12);
    else if (dir) {
      const id = engine.current?.neighbour(dir[0], dir[1]);
      if (id) select(id);
    } else if (next) setLayout(next);
    else if (e.key === "+" || e.key === "=") engine.current?.zoomBy(0.5);
    else if (e.key === "-") engine.current?.zoomBy(-0.5);
    else if (e.key === "0") engine.current?.home();
    else if (e.key === "Escape" && (group || highlight)) {
      setGroup(null);
      setHighlight(null);
    } else return;
    e.preventDefault();
  };

  if (atlas.syms.length === 0) {
    return (
      <Empty icon="map" title="Nothing to map yet">
        <p>CodeGraph found no symbols in this folder. Check that it holds code in a supported language, then index it.</p>
        <Command text="codegraph index" />
      </Empty>
    );
  }

  const caption = focus?.caption ?? highlight?.caption ?? null;
  const words = LAYOUTS.find((l) => l.id === layout)!;
  return (
    <div
      className="chart"
      ref={host}
      tabIndex={0}
      role="group"
      style={{ "--inset": `${covered}px` } as React.CSSProperties}
      aria-label={`Map of ${plural(atlas.syms.length, "symbol")}, shown as a ${layout}. ${words.asks} Use the arrow keys to move between symbols, plus and minus to zoom, zero to see everything.`}
      onKeyDown={onKeyDown}
    >
      <canvas ref={canvas} aria-hidden="true" />
      <div className="sr-only" aria-live="polite">
        {selected ? `${selected.name}, ${kindLabel(selected.kind)}, ${plural(selected.fanIn, "dependent")}` : ""}
      </div>

      {hover && <Tip hover={hover} atlas={atlas} />}

      <div className="chart-tools" data-no-pan>
        <div className="switch" role="radiogroup" aria-label="Arrange the map as" style={{ "--at": LAYOUTS.indexOf(words) } as React.CSSProperties}>
          <span className="switch-thumb" aria-hidden="true" />
          {LAYOUTS.map((l) => (
            <button key={l.id} type="button" role="radio" aria-checked={layout === l.id} title={l.asks} onClick={() => setLayout(l.id)}>
              <Icon name={l.id} size={17} /> {l.name}
            </button>
          ))}
        </div>
      </div>

      {caption && (
        <div className="focus-bar" data-no-pan role="status">
          <span>{caption}</span>
          <button type="button" className="btn small" onClick={() => { onClearFocus(); setHighlight(null); }}>Show everything</button>
        </div>
      )}

      {showPanel && (
        <MapPanel
          atlas={atlas} layout={layout} colorBy={colorBy} onColorBy={setColorBy} hidden={hidden} onHidden={setHidden}
          focused={group} onFocus={(g) => { setGroup(g); setHighlight(null); }}
          highlight={highlight} onHighlight={(h) => { onClearFocus(); setGroup(null); setHighlight(h); }}
          onClose={() => (wide ? setPanel("closed") : setSheetOpen(false))}
        />
      )}
      {!showPanel && !selected && (
        <button type="button" className="btn small panel-btn" data-no-pan onClick={() => (wide ? setPanel("open") : setSheetOpen(true))}>
          <Icon name="list" size={16} /> About this map
        </button>
      )}

      <div className="gauge" data-no-pan>
        {layout === "tree" && (
          <>
            <button type="button" className="icon-btn flip" aria-label="Turn left" onClick={() => engine.current?.turnBy(-1 / 8)}><Icon name="turn" /></button>
            <button type="button" className="icon-btn" aria-label="Turn right" onClick={() => engine.current?.turnBy(1 / 8)}><Icon name="turn" /></button>
          </>
        )}
        <button type="button" className="icon-btn" aria-label="Zoom out" onClick={() => engine.current?.zoomBy(-0.6)}><Icon name="minus" /></button>
        <button type="button" className="icon-btn" aria-label="Zoom in" onClick={() => engine.current?.zoomBy(0.6)}><Icon name="plus" /></button>
        <button type="button" className="icon-btn" aria-label="See the whole map" onClick={() => engine.current?.home()}><Icon name="fit" /></button>
      </div>
    </div>
  );
}

function Tip({ hover, atlas }: { hover: Hover; atlas: ReturnType<typeof buildAtlas> }) {
  let body: { title: string; lines: string[] };
  if (hover.what === "symbol") {
    const n = hover.sym.node;
    body = {
      title: n.name,
      lines: [
        `${kindLabel(n.kind)} in ${baseName(n.file) || "the product layer"}`,
        n.fanIn === 0 ? "Nothing depends on it" : `${plural(n.fanIn, "symbol")} depend${n.fanIn === 1 ? "s" : ""} on it`,
      ],
    };
  } else if (hover.what === "file") {
    const f = atlas.files[hover.file];
    const into = atlas.threads.filter((t) => t.to === hover.file).length;
    const out = atlas.threads.filter((t) => t.from === hover.file).length;
    body = { title: baseName(f.path), lines: [plural(f.end - f.start, "symbol"), `Used by ${plural(into, "file")}, uses ${out}`] };
  } else {
    const g = atlas.groups[hover.group];
    body = { title: shortName(g.name), lines: [`${plural(g.count, "symbol")} in ${plural(g.sections.length, atlas.groupWord === "package" ? "module" : "file")}`, `Used by ${g.usedBy.toLocaleString("en-US")}, uses ${g.uses.toLocaleString("en-US")}`] };
  }
  return (
    <div className="tip" style={{ transform: `translate(${hover.x}px, ${hover.y - 16}px)` }}>
      <div className="tip-body">
        <strong>{body.title}</strong>
        {body.lines.map((l) => <span key={l}>{l}</span>)}
      </div>
    </div>
  );
}

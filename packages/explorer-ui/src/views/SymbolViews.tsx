import { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import { Board, type BoardEdge, type BoardItem } from "../components/Board";
import { Empty, PickSymbol, Problem, Rows, SymbolRow, Tabs, Waiting } from "../components/bits";
import { Icon } from "../components/Icon";
import { layoutSemanticSlice } from "../layout";
import { groupOf, GROUP_LABEL, isInferred, verb, type Group } from "../model";
import { baseName, plural, useApp, useLoad } from "../shell";
import type { FlowStep, ProductRef } from "../types";
import { laneLayout, ringLayout } from "./layouts";

const place = (file: string, line: number) => (file ? `${baseName(file)}:${line}` : "");

/* ---------- Links: one step in every direction ---------- */

const PER_SIDE = 12;

export function LinksView() {
  const { route, model, inset, sheet, revision, go } = useApp();
  const id = route.id;
  const load = useLoad(id ? `${id}@${revision}` : null, async () => {
    const ego = await api.ego(id!, 1);
    const centre = ego.center.id;
    const weight = (n: string) => model.byId.get(n)?.fanIn ?? 0;
    const nodes = ego.nodes
      .filter((n) => n.kind !== "file" && n.kind !== "module")
      .sort((a, b) => Number(b.id === centre) - Number(a.id === centre) || weight(b.id) - weight(a.id));
    // Keep links that touch the subject; links among its neighbours belong to their own pages.
    const seen = new Set<string>();
    const edges = ego.edges.filter((e) => {
      const key = `${e.src_id}|${e.dst_id}`;
      if (e.kind === "CONTAINS" || (e.src_id !== centre && e.dst_id !== centre) || seen.has(key)) return false;
      seen.add(key);
      return true;
    });
    // Partition neighbours strictly into incoming (left) vs outgoing/bidirectional (right)
    // so ELK receives an acyclic 3-layer DAG and never flips callers and callees across sides.
    const incomingBy = new Map<string, typeof edges>();
    const outgoingBy = new Map<string, typeof edges>();
    for (const e of edges) {
      if (e.dst_id === centre && e.src_id !== centre) {
        const list = incomingBy.get(e.src_id) ?? [];
        list.push(e);
        incomingBy.set(e.src_id, list);
      } else if (e.src_id === centre && e.dst_id !== centre) {
        const list = outgoingBy.get(e.dst_id) ?? [];
        list.push(e);
        outgoingBy.set(e.dst_id, list);
      }
    }
    const leftSide = new Set<string>();
    const rightSide = new Set<string>();
    for (const n of nodes) {
      if (n.id === centre) continue;
      const hasIn = incomingBy.has(n.id);
      const hasOut = outgoingBy.has(n.id);
      if (hasIn && !hasOut) leftSide.add(n.id);
      else if (hasOut) rightSide.add(n.id);
    }
    const drawnLeft = [...leftSide].slice(0, PER_SIDE);
    const drawnRight = [...rightSide].slice(0, PER_SIDE);
    const linked = new Set([centre, ...drawnLeft, ...drawnRight]);
    const hidden = leftSide.size + rightSide.size - drawnLeft.length - drawnRight.length;

    const relation = (n: string) => {
      const inc = incomingBy.get(n)?.[0];
      const out = outgoingBy.get(n)?.[0];
      if (inc && out) {
        return `${verb(inc.kind, "out")} & ${verb(out.kind, "in").toLowerCase()} this`;
      }
      if (inc) return `${verb(inc.kind, "out")} this`;
      if (out) return `${verb(out.kind, "in")} this`;
      return "";
    };

    // Feed only DAG-oriented edges to ELK (left -> centre -> right) so mutual recursion
    // cannot trigger ELK's cycle breaker and misplace unrelated callers/callees.
    const dagEdges = edges
      .filter((e) => linked.has(e.src_id) && linked.has(e.dst_id))
      .filter((e) => !(rightSide.has(e.src_id) && e.dst_id === centre));
    const laid = await layoutSemanticSlice(
      nodes.filter((n) => linked.has(n.id)).map((n) => ({ id: n.id, label: n.name, subtitle: n.id === centre ? place(n.file_path, n.start_line) : relation(n.id), kind: n.kind, isCenter: n.id === centre })),
      dagEdges.map((e) => ({ id: `${e.src_id}|${e.dst_id}`, source: e.src_id, target: e.dst_id, label: verb(e.kind).toLowerCase(), provenance: e.provenance }))
    );
    const visualEdges = edges
      .filter((e) => linked.has(e.src_id) && linked.has(e.dst_id))
      .map((e) => ({ id: `${e.src_id}|${e.dst_id}`, source: e.src_id, target: e.dst_id, provenance: e.provenance }));
    return { centre, laid: { ...laid, edges: visualEdges }, hidden };
  });

  if (!id) return <PickSymbol view="links" />;
  if (load.state === "error") return <Problem message={load.message} />;
  if (load.state === "loading") return <Waiting what="links" />;
  const { laid, centre, hidden } = load.data;
  if (laid.nodes.length <= 1) {
    return (
      <Empty icon="links" title="No links found">
        <p>Nothing in the indexed code calls, uses or tests this symbol. It may be an entry point, or unused.</p>
      </Empty>
    );
  }
  const items: BoardItem[] = laid.nodes.map((n) => ({
    id: n.id, x: n.x, y: n.y, w: n.width, h: n.height, title: n.label, sub: n.subtitle,
    label: `${n.label}, ${n.subtitle}`, group: groupOf(n.kind), tone: n.isCenter ? "center" : undefined, delay: n.isCenter ? 0 : 0.06,
  }));
  const edges: BoardEdge[] = laid.edges.map((e) => ({
    id: e.id, from: e.source, to: e.target, inferred: isInferred(e.provenance), tone: "accent",
  }));
  return (
    <>
      <Board items={items} edges={edges} frame={centre} inset={inset} sheet={sheet} label="Direct links" onOpen={(n) => go({ id: n })} />
      {hidden > 0 && (
        <p className="board-note">Showing the most connected {laid.nodes.length - 1}. The panel lists {plural(hidden, "more symbol")}.</p>
      )}
    </>
  );
}

/* ---------- Flow: what runs, in order ---------- */

const UX_KINDS = new Set(["ui_element", "ui_surface", "prototype", "design_component"]);
const MAX_STEPS = 60;

interface Flow {
  entry: { id: string; name: string; location: string; kind: string };
  steps: FlowStep[];
  hidden: number;
  designs: ProductRef[];
  tests: ProductRef[];
}

export function FlowView() {
  const { route, model, inset, revision } = useApp();
  const id = route.id;
  const kind = id ? model.byId.get(id)?.kind : undefined;
  const load = useLoad(id ? `${id}@${revision}` : null, async (): Promise<Flow> => {
    if (kind && UX_KINDS.has(kind)) {
      const t = await api.traceUx(id!, 8);
      return {
        entry: { id: t.entry_id, name: t.entry_name, location: t.entry_location, kind: t.entry_kind },
        steps: t.steps.slice(0, MAX_STEPS), hidden: Math.max(0, t.steps.length - MAX_STEPS),
        designs: t.linked_prototypes, tests: t.e2e_tests,
      };
    }
    const t = await api.trace(id!, 6);
    return {
      entry: { id: t.entry_id, name: t.entry_name, location: t.entry_location, kind: kind ?? "function" },
      steps: t.steps.slice(0, MAX_STEPS), hidden: Math.max(0, t.steps.length - MAX_STEPS), designs: [], tests: [],
    };
  });
  if (!id) return <PickSymbol view="flow" />;
  if (load.state === "error") return <Problem message={load.message} />;
  if (load.state === "loading") return <Waiting what="the flow" />;
  if (load.data.steps.length === 0) {
    return (
      <Empty icon="flow" title={`${load.data.entry.name} doesn’t call anything else`}>
        <p>The flow ends here. Try Impact to see what leads into it.</p>
      </Empty>
    );
  }
  return <FlowBoard key={load.data.entry.id} flow={load.data} inset={inset} />;
}

function FlowBoard({ flow, inset }: { flow: Flow; inset: number }) {
  const { select, sheet } = useApp();
  const [at, setAt] = useState(-1);
  const [playing, setPlaying] = useState(false);
  const [beat, setBeat] = useState(0);
  const { steps, entry } = flow;

  const board = useMemo(() => {
    const seen = new Map<string, { id: string; depth: number; group: Group; title: string; sub: string }>();
    const shortLoc = (l: string) => baseName(l);
    seen.set(entry.id, { id: entry.id, depth: 0, group: groupOf(entry.kind), title: entry.name, sub: shortLoc(entry.location) });
    for (const s of steps) {
      if (!seen.has(s.to_id)) {
        seen.set(s.to_id, { id: s.to_id, depth: s.depth, group: groupOf(s.to_kind), title: s.to_name, sub: shortLoc(s.to_location) });
      }
    }
    return { nodes: [...seen.values()], ...laneLayout([...seen.values()]) };
  }, [entry, steps]);

  const move = (to: number) => {
    setAt(Math.max(-1, Math.min(steps.length - 1, to)));
    setBeat((b) => b + 1);
  };
  useEffect(() => {
    if (!playing) return;
    if (at >= steps.length - 1) {
      setPlaying(false);
      return;
    }
    const t = setTimeout(() => move(at + 1), at < 0 ? 150 : 1050);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [playing, at]);

  const boxes = new Map(board.boxes.map((b) => [b.id, b]));
  const reached = new Set([entry.id, ...steps.slice(0, at + 1).map((s) => s.to_id)]);
  const items: BoardItem[] = board.nodes.map((n) => ({
    ...boxes.get(n.id)!, title: n.title, sub: n.sub, group: n.group, delay: n.depth * 0.05,
    tone: at < 0 ? (n.id === entry.id ? "center" : undefined) : steps[at].to_id === n.id ? "active" : reached.has(n.id) ? undefined : "quiet",
  }));
  const edges: BoardEdge[] = steps.map((s, i) => ({
    id: `s${i}`, from: s.from_id, to: s.to_id, label: i === at ? verb(s.edge_kind).toLowerCase() : undefined,
    inferred: isInferred(s.provenance), tone: i === at ? "accent" : at >= 0 && i > at ? "quiet" : undefined,
  }));
  const name = (id: string) => board.nodes.find((n) => n.id === id)?.title ?? id;
  const step = at >= 0 ? steps[at] : null;
  const pulse = useMemo(() => (at >= 0 ? { edge: `s${at}`, beat } : null), [at, beat]);

  return (
    <>
      <Board
        items={items} edges={edges} frame={entry.id} inset={inset} sheet={sheet} label={`Flow from ${entry.name}`} onOpen={select} pulse={pulse} follow={step?.to_id} lead={150} topPad={20} bottomPad={130}
        ground={board.lanes.map((l) => (
          <div key={l.group} className="lane" style={{ transform: `translateY(${l.y}px)`, height: l.h, width: board.width + 190, left: -160 }}>
            <span>{GROUP_LABEL[l.group]}</span>
          </div>
        ))}
      />
      <div className="player" style={{ right: inset }}>
        <div className="player-line" aria-live="polite">
          {step ? (
            <>
              <strong>{name(step.from_id)}</strong> {verb(step.edge_kind).toLowerCase()} <strong>{step.to_name}</strong>
              {isInferred(step.provenance) && <span className="chip">Inferred</span>}
            </>
          ) : (
            <>
              {plural(steps.length, "step")} from <strong>{entry.name}</strong>
              {flow.designs.length > 0 && <span className="chip">{plural(flow.designs.length, "design")}</span>}
              {flow.tests.length > 0 && <span className="chip good">{plural(flow.tests.length, "end-to-end test")}</span>}
              {flow.hidden > 0 && <span className="chip">{plural(flow.hidden, "later step")} not shown</span>}
            </>
          )}
        </div>
        <div className="player-controls">
          <button type="button" className="icon-btn" aria-label="Previous step" disabled={at < 0} onClick={() => { setPlaying(false); move(at - 1); }}><Icon name="prev" /></button>
          <button type="button" className="icon-btn solid" aria-label={playing ? "Pause" : "Play the flow"} onClick={() => { if (at >= steps.length - 1) setAt(-1); setPlaying(!playing); }}>
            <Icon name={playing ? "pause" : "play"} />
          </button>
          <button type="button" className="icon-btn" aria-label="Next step" disabled={at >= steps.length - 1} onClick={() => { setPlaying(false); move(at + 1); }}><Icon name="next" /></button>
          <input
            type="range" min={0} max={steps.length} value={at + 1} aria-label="Step"
            aria-valuetext={step ? `Step ${at + 1} of ${steps.length}: ${step.to_name}` : "Start"}
            style={{ "--fill": `${((at + 1) / steps.length) * 100}%` } as React.CSSProperties}
            onChange={(e) => { setPlaying(false); move(Number(e.target.value) - 1); }}
          />
          <span className="player-count">{at + 1} of {steps.length}</span>
        </div>
      </div>
    </>
  );
}

/* ---------- Impact: what depends on this, ring by ring ---------- */

/** Cards drawn on each ring, nearest first. Beyond this they stop being readable. */
const RING_CARDS = [14, 14, 10, 8, 8];

export function ImpactView() {
  const { route, model, inset, revision, go, copy, spotlight } = useApp();
  const id = route.id;
  const [depth, setDepth] = useState(3);
  const [tab, setTab] = useState<"tests" | "symbols" | "files">("tests");
  const load = useLoad(id ? `${id}@${depth}@${revision}` : null, async () => ({ id: id!, report: await api.impact(id!, depth) }));

  const view = useMemo(() => {
    if (load.state !== "ready") return null;
    const { report } = load.data;
    const subject = load.data.id;
    const all = report.affected_symbols.filter((a) => a.node_id !== subject && a.kind !== "file" && a.kind !== "module");
    const order = [...all].sort((a, b) => a.depth - b.depth || (model.byId.get(b.node_id)?.fanIn ?? 0) - (model.byId.get(a.node_id)?.fanIn ?? 0));
    const used = new Map<number, number>();
    const drawn = order.filter((a) => {
      const n = (used.get(a.depth) ?? 0) + 1;
      used.set(a.depth, n);
      return n <= (RING_CARDS[a.depth - 1] ?? 0);
    });
    const byDepth: string[][] = Array.from({ length: depth }, () => []);
    const module = (n: string) => model.byId.get(n)?.module ?? "";
    for (const a of drawn) byDepth[a.depth - 1]?.push(a.node_id);
    // Neighbours on a ring come from the same module, so clusters of trouble are visible.
    byDepth.forEach((r) => r.sort((a, b) => module(a).localeCompare(module(b)) || a.localeCompare(b)));
    const { boxes, rings } = ringLayout(subject, byDepth);
    const depthOf = new Map([[subject, 0], ...drawn.map((a) => [a.node_id, a.depth] as [string, number])]);
    const info = new Map(drawn.map((a) => [a.node_id, a]));
    const edges: BoardEdge[] = [];
    for (const a of drawn) {
      const node = model.byId.get(a.node_id);
      if (!node) continue;
      const via = [...model.out[node.index], ...model.into[node.index]]
        .map((i) => model.edges[i])
        .find((e) => {
          const other = model.nodes[e.src === node.index ? e.dst : e.src].id;
          return e.kind !== "CONTAINS" && depthOf.get(other) === a.depth - 1;
        });
      if (via) {
        const other = model.nodes[via.src === node.index ? via.dst : via.src].id;
        edges.push({ id: `i-${a.node_id}`, from: a.node_id, to: other, inferred: isInferred(via.provenance) });
      }
    }
    const items: BoardItem[] = boxes.map((b) => {
      const n = model.byId.get(b.id);
      const a = info.get(b.id);
      return {
        ...b, title: n?.name ?? a?.name ?? b.id, group: groupOf(n?.kind ?? a?.kind ?? "function"),
        sub: b.id === subject ? "You change this" : n ? place(n.file, n.line) : a?.location,
        tone: b.id === subject ? "center" : undefined, delay: (depthOf.get(b.id) ?? 0) * 0.13,
      };
    });
    return { subject, report, all, drawn, items, edges, rings };
  }, [load, model, depth]);

  if (!id) return <PickSymbol view="impact" />;
  if (load.state === "error") return <Problem message={load.message} />;
  if (!view) return <Waiting what="impact" />;
  const { report, all } = view;
  const name = model.byId.get(view.subject)?.name ?? "this";
  const tests = report.tests_to_run;
  const files = [...new Set(report.affected_files)];

  return (
    <div className="split">
      <section className="side" aria-label="Impact summary">
        <h2>{all.length === 0 ? `Nothing depends on ${name}` : `Changing ${name} can affect ${plural(all.length, "symbol")}`}</h2>
        <p>
          {all.length === 0
            ? "No indexed code reaches it, so a change here should stay local."
            : `They sit in ${plural(files.length, "file")}. ${tests.length === 0 ? "No test covers this path yet." : `${plural(tests.length, "test")} should catch a mistake.`}`}
        </p>
        <fieldset className="steps">
          <legend>How far to look</legend>
          {[1, 2, 3, 4, 5].map((d) => (
            <button key={d} type="button" aria-pressed={depth === d} aria-label={plural(d, "step")} onClick={() => setDepth(d)}>{d}</button>
          ))}
        </fieldset>
        <Tabs
          label="Impact details" value={tab} onChange={setTab}
          tabs={[{ id: "tests", name: "Tests to run", count: tests.length }, { id: "symbols", name: "Symbols", count: all.length }, { id: "files", name: "Files", count: files.length }]}
        />
        <div className="side-body" key={tab}>
          {tab === "tests" && (tests.length === 0
            ? <p className="quiet">No tests reach this symbol. Adding one before you change it is the safest first step.</p>
            : <>
                <Rows items={tests} render={(t) => { const n = model.byId.get(t.node_id); return n ? <SymbolRow key={t.node_id} node={n} /> : null; }} />
                <button type="button" className="btn small" onClick={() => copy(tests.map((t) => t.name).join("\n"), plural(tests.length, "test name"))}><Icon name="copy" size={15} /> Copy test names</button>
              </>)}
          {tab === "symbols" && <Rows items={all} first={8} render={(a) => { const n = model.byId.get(a.node_id); return n ? <SymbolRow key={a.node_id} node={n} note={plural(a.depth, "step")} /> : null; }} />}
          {tab === "files" && <Rows items={files} first={10} render={(f) => <div key={f} className="row static" title={f}><span className="row-title">{f}</span></div>} />}
          {report.git_co_change_warnings.length > 0 && (
            <div className="callout">
              <h3>Usually changed together</h3>
              <p>Nothing in code links these files, but git history does.</p>
              {report.git_co_change_warnings.slice(0, 4).map((w) => (
                <div key={w.coupled_file} className="row static" title={w.coupled_file}><span className="row-title">{w.coupled_file}</span><span className="row-note">{Math.round(w.confidence * 100)}%</span></div>
              ))}
            </div>
          )}
        </div>
        {all.length > 0 && (
          <button type="button" className="btn small" onClick={() => spotlight([view.subject, ...all.map((a) => a.node_id)], `${plural(all.length, "symbol")} affected by ${name}`)}>Show on the map</button>
        )}
      </section>
      <div className="split-main">
        <Board
          items={view.items} edges={view.edges} radial frame={`${view.subject}@${depth}`} inset={inset} label={`What depends on ${name}`} onOpen={(n) => go({ id: n })}
          ground={
            <svg className="rings" width="1" height="1" aria-hidden="true" key={view.subject}>
              {[...view.rings].reverse().map((r) => (
                <g key={r.depth}>
                  <ellipse className="ring" rx={r.rx} ry={r.ry} style={{ animationDelay: `${r.depth * 0.13 - 0.1}s` }} />
                </g>
              ))}
            </svg>
          }
        />
        {all.length > view.drawn.length && <p className="board-note">Drawing the {view.drawn.length} most depended-on of {all.length}. Symbols lists them all.</p>}
      </div>
    </div>
  );
}



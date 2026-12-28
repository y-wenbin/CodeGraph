import { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import { Board, type BoardEdge, type BoardItem } from "../components/Board";
import { Conclusion, Empty, NoSymbol, PickSymbol, Rows, SymbolRow, Waiting } from "../components/bits";
import { Icon } from "../components/Icon";
import { flowConclusion } from "../conclusions";
import { groupOf, GROUP_LABEL, isInferred, partsOf, verb, type Group, type ModelNode } from "../model";
import { baseName, plural, useApp, useLoad } from "../shell";
import type { FlowStep, ProductRef } from "../types";
import { laneLayout } from "./layouts";

const UX_KINDS = new Set(["ui_element", "ui_surface", "prototype", "design_component"]);
const MAX_STEPS = 60;

interface Flow {
  entry: { id: string; name: string; location: string; kind: string };
  steps: FlowStep[];
  hidden: number;
  conclusion: string;
  designs: ProductRef[];
  tests: ProductRef[];
}

export function FlowView() {
  const { route, model, inset, revision } = useApp();
  const id = route.id;
  const kind = id ? model.byId.get(id)?.kind : undefined;
  const load = useLoad(id ? `${id}@${revision}` : null, async (): Promise<Flow> => {
    const ux = kind && UX_KINDS.has(kind) ? await api.traceUx(id!) : null;
    const t = ux ?? (await api.trace(id!));
    const conclusion = flowConclusion({
      entry: { id: t.entry_id, name: t.entry_name }, steps: t.steps, gaps: t,
      packageOf: (n) => { const node = model.byId.get(n); return node ? model.domainOf(node) : null; },
    });
    return {
      entry: { id: t.entry_id, name: t.entry_name, location: t.entry_location, kind: kind ?? "function" },
      steps: t.steps.slice(0, MAX_STEPS), hidden: Math.max(0, t.steps.length - MAX_STEPS), conclusion,
      designs: ux?.linked_prototypes ?? [], tests: ux?.e2e_tests ?? [],
    };
  });
  if (!id) return <PickSymbol view="flow" />;
  if (load.state === "error") return <NoSymbol failed={load} />;
  if (load.state === "loading") return <Waiting what="the flow" />;
  if (load.data.steps.length === 0) {
    const parts = partsOf(model, load.data.entry.id);
    if (parts.length > 0) return <PickPart name={load.data.entry.name} parts={parts} />;
    return (
      <Empty icon="flow" title="The flow ends here">
        <Conclusion text={load.data.conclusion} />
        <p>Try Impact to see what leads into it.</p>
      </Empty>
    );
  }
  return (
    <div className="told">
      <Conclusion text={load.data.conclusion} />
      <div className="told-main"><FlowBoard key={load.data.entry.id} flow={load.data} inset={inset} /></div>
    </div>
  );
}

/** A feature or ticket does not run; the code linked to it does. */
function PickPart({ name, parts }: { name: string; parts: ModelNode[] }) {
  return (
    <div className="pick">
      <h2>{name} is built from {plural(parts.length, "symbol")}</h2>
      <p>Choose one to follow what it runs.</p>
      <Rows items={parts} first={8} render={(n) => <SymbolRow key={n.id} node={n} />} />
    </div>
  );
}

function FlowBoard({ flow, inset }: { flow: Flow; inset: number }) {
  const { select, sheet } = useApp();
  const [at, setAt] = useState(-1);
  const [playing, setPlaying] = useState(false);
  const [beat, setBeat] = useState(0);
  const { steps, entry } = flow;

  const board = useMemo(() => {
    const seen = new Map<string, { id: string; depth: number; group: Group; title: string; sub: string }>();
    seen.set(entry.id, { id: entry.id, depth: 0, group: groupOf(entry.kind), title: entry.name, sub: baseName(entry.location) });
    for (const s of steps) {
      if (!seen.has(s.to_id)) {
        seen.set(s.to_id, { id: s.to_id, depth: s.depth, group: groupOf(s.to_kind), title: s.to_name, sub: baseName(s.to_location) });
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

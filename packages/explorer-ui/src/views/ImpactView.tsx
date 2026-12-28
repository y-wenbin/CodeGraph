import { useMemo, useState } from "react";
import { api } from "../api";
import { Board, type BoardEdge, type BoardItem } from "../components/Board";
import { Conclusion, NoSymbol, PickSymbol, Rows, SymbolRow, Tabs, Waiting } from "../components/bits";
import { Icon } from "../components/Icon";
import { impactConclusion, reachedBy } from "../conclusions";
import { groupOf, isInferred, restingOnInference, type Model } from "../model";
import { placeOf, plural, useApp, useLoad } from "../shell";
import type { ImpactEntry } from "../types";
import { ringLayout } from "./layouts";

/** Cards drawn on each ring, nearest first. Beyond this they stop being readable. */
const RING_CARDS = [14, 14, 10, 8, 8];

/** The subject in the middle, and what depends on it on a ring for each step. */
function impactBoard(model: Model, subject: string, affected: ImpactEntry[], depth: number) {
  const byUse = (a: ImpactEntry, b: ImpactEntry) => (model.byId.get(b.node_id)?.fanIn ?? 0) - (model.byId.get(a.node_id)?.fanIn ?? 0);
  const module = (id: string) => model.byId.get(id)?.module ?? "";
  const depths = Array.from({ length: depth }, (_, i) => affected.filter((a) => a.depth === i + 1).sort(byUse).slice(0, RING_CARDS[i]));
  // Neighbours on a ring come from the same module, so clusters of trouble are visible.
  const { boxes, rings } = ringLayout(subject, depths.map((ring) =>
    ring.map((a) => a.node_id).sort((a, b) => module(a).localeCompare(module(b)) || a.localeCompare(b))));
  const drawn = new Map(depths.flat().map((a) => [a.node_id, a]));
  const depthOf = (id: string) => (id === subject ? 0 : drawn.get(id)?.depth);

  const edges: BoardEdge[] = [];
  for (const { node_id, depth } of drawn.values()) {
    const node = model.byId.get(node_id);
    if (!node) continue;
    const inward = [...model.out[node.index], ...model.into[node.index]]
      .map((i) => model.edges[i])
      .map((e) => ({ ...e, to: model.nodes[e.src === node.index ? e.dst : e.src].id }))
      .find((e) => e.kind !== "CONTAINS" && depthOf(e.to) === depth - 1);
    if (inward) edges.push({ id: `i-${node_id}`, from: node_id, to: inward.to, inferred: isInferred(inward.provenance) });
  }
  const items: BoardItem[] = boxes.map((b) => {
    const n = model.byId.get(b.id);
    const a = drawn.get(b.id);
    return {
      ...b, title: n?.name ?? a?.name ?? b.id, group: groupOf(n?.kind ?? a?.kind ?? "function"),
      sub: b.id === subject ? "You change this" : n ? placeOf(n.file, n.line) : a?.location,
      tone: b.id === subject ? "center" : undefined, delay: (depthOf(b.id) ?? 0) * 0.13,
    };
  });
  return { items, edges, rings, drawn: drawn.size };
}

export function ImpactView() {
  const { route, model, inset, revision, go, copy, spotlight } = useApp();
  const id = route.id;
  const [depth, setDepth] = useState(3);
  const [tab, setTab] = useState<"tests" | "symbols" | "files">("tests");
  const load = useLoad(id ? `${id}@${depth}@${revision}` : null, async () => ({ id: id!, report: await api.impact(id!, depth) }));

  const view = useMemo(() => {
    if (load.state !== "ready") return null;
    const { report, id: subject } = load.data;
    const { symbols, tests } = reachedBy(subject, report.affected_symbols);
    const name = model.byId.get(subject)?.name ?? "this";
    // Files are not listed, but a path to the subject can run through one.
    const unsure = restingOnInference(model, subject, report.affected_symbols);
    const conclusion = impactConclusion({
      name, depth: report.max_depth, gaps: report,
      reached: symbols, tests: report.tests_to_run.length + (report.omitted?.tests_to_run ?? 0),
      unsure: symbols.filter((a) => unsure.has(a.node_id)).length, moduleOf: (n) => model.byId.get(n)?.module ?? null,
    });
    return { subject, name, report, symbols, tests, conclusion, board: impactBoard(model, subject, [...symbols, ...tests], depth) };
  }, [load, model, depth]);

  if (!id) return <PickSymbol view="impact" />;
  if (load.state === "error") return <NoSymbol failed={load} />;
  if (!view) return <Waiting what="impact" />;
  const { report, name, symbols, board } = view;
  const all = [...symbols, ...view.tests];
  const tests = report.tests_to_run;
  const files = [...new Set(report.affected_files)];

  return (
    <div className="split">
      <section className="side" aria-label="Impact summary">
        <Conclusion as="h2" text={view.conclusion} />
        <fieldset className="steps">
          <legend>How far to look</legend>
          {[1, 2, 3, 4, 5].map((d) => (
            <button key={d} type="button" aria-pressed={depth === d} aria-label={plural(d, "step")} onClick={() => setDepth(d)}>{d}</button>
          ))}
        </fieldset>
        <Tabs
          label="Impact details" value={tab} onChange={setTab}
          tabs={[{ id: "tests", name: "Tests to run", count: tests.length }, { id: "symbols", name: "Symbols", count: symbols.length }, { id: "files", name: "Files", count: files.length }]}
        />
        <div className="side-body" key={tab}>
          {tab === "tests" && (tests.length === 0
            ? <p className="quiet">{report.no_tests_reason?.message}</p>
            : <>
                <Rows items={tests} render={(t) => { const n = model.byId.get(t.node_id); return n ? <SymbolRow key={t.node_id} node={n} note={plural(t.depth, "step")} via={t.path?.[t.path.length - 1]} /> : null; }} />
                <button type="button" className="btn small" onClick={() => copy(tests.map((t) => t.name).join("\n"), plural(tests.length, "test name"))}><Icon name="copy" size={15} /> Copy test names</button>
              </>)}
          {tab === "symbols" && <>
            <p className="quiet">Everything that depends on this within {plural(depth, "step")}. Tests and files are counted in their own tabs.</p>
            <Rows items={symbols} first={8} render={(a) => { const n = model.byId.get(a.node_id); return n ? <SymbolRow key={a.node_id} node={n} note={plural(a.depth, "step")} /> : null; }} />
          </>}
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
          <button type="button" className="btn small" onClick={() => spotlight([view.subject, ...all.map((a) => a.node_id)], `${plural(symbols.length, "symbol")} and ${plural(view.tests.length, "test")} affected by ${name}`)}>Show on the map</button>
        )}
      </section>
      <div className="split-main">
        <Board
          items={board.items} edges={board.edges} radial frame={`${view.subject}@${depth}`} inset={inset} label={`What depends on ${name}`} onOpen={(n) => go({ id: n })}
          ground={
            <svg className="rings" width="1" height="1" aria-hidden="true" key={view.subject}>
              {[...board.rings].reverse().map((r) => (
                <ellipse key={r.depth} className="ring" rx={r.rx} ry={r.ry} style={{ animationDelay: `${r.depth * 0.13 - 0.1}s` }} />
              ))}
            </svg>
          }
        />
        {all.length > board.drawn && <p className="board-note">Drawing the {board.drawn} most depended-on of {all.length}. Symbols and Tests to run list them all.</p>}
      </div>
    </div>
  );
}

import { useMemo, useState } from "react";
import { api } from "../api";
import { Board, type BoardEdge, type BoardItem } from "../components/Board";
import { Command, Empty, Problem, Rows, SymbolRow, Waiting } from "../components/bits";
import { Icon, Mark } from "../components/Icon";
import { groupOf, isInferred, shortName, untested, verb, type ModelNode } from "../model";
import { baseName, plural, useApp, useLoad } from "../shell";
import { dataLayout, type StoreLinks } from "./layouts";

/* ---------- Data ---------- */

const WRITES = new Set(["WRITES_TABLE", "PUBLISHES_EVENT"]);
const READS = new Set(["READS_TABLE", "SUBSCRIBES_EVENT"]);

export function DataView() {
  const { model, inset, select } = useApp();
  const [picked, setOnly] = useState<string | null | undefined>(undefined);
  const stores = useMemo(() => {
    const map = new Map<string, StoreLinks & { node: ModelNode }>();
    for (const n of model.nodes) if (n.kind === "table" || n.kind === "event") map.set(n.id, { id: n.id, node: n, writers: [], readers: [] });
    for (const e of model.edges) {
      const s = map.get(model.nodes[e.dst].id);
      if (!s) continue;
      const from = model.nodes[e.src].id;
      const list = WRITES.has(e.kind) ? s.writers : READS.has(e.kind) ? s.readers : null;
      if (list && !list.includes(from)) list.push(from);
    }
    return [...map.values()].sort((a, b) => b.writers.length + b.readers.length - (a.writers.length + a.readers.length) || a.node.name.localeCompare(b.node.name));
  }, [model]);
  // Open on the busiest store at a readable size; "All stores" is one press away.
  const only = picked === undefined ? (stores[0]?.id ?? null) : picked;

  const board = useMemo(() => {
    const shown = only ? stores.filter((s) => s.id === only) : stores.filter((s) => s.writers.length + s.readers.length > 0);
    const items: BoardItem[] = dataLayout(shown).map((b) => {
      const n = model.byId.get(b.id.replace(/^[wr]:/, ""))!;
      const store = shown.find((s) => s.id === b.id);
      return {
        ...b, title: n.name, group: groupOf(n.kind), tone: store ? "center" : undefined,
        sub: store ? `${plural(store.writers.length, "writer")}, ${plural(store.readers.length, "reader")}` : `${baseName(n.file)}:${n.line}`,
      };
    });
    const ids = new Set(shown.map((s) => s.id));
    const edges: BoardEdge[] = [];
    const seen = new Set<string>();
    for (const e of model.edges) {
      const store = model.nodes[e.dst].id;
      const fn = model.nodes[e.src].id;
      if (!ids.has(store)) continue;
      const write = WRITES.has(e.kind);
      if (!write && !READS.has(e.kind)) continue;
      const id = `${write ? "w" : "r"}|${fn}|${store}`;
      if (seen.has(id)) continue;
      seen.add(id);
      edges.push({ id, from: write ? `w:${fn}` : store, to: write ? store : `r:${fn}`, inferred: isInferred(e.provenance) });
    }
    return { items, edges };
  }, [stores, only, model]);

  if (stores.length === 0) {
    return (
      <Empty icon="data" title="No tables or events found">
        <p>CodeGraph looks for SQL statements and publish or subscribe calls. When it finds one, the table appears here with everything that touches it.</p>
      </Empty>
    );
  }
  return (
    <div className="split">
      <section className="side" aria-label="Tables and events">
        <h2>{plural(stores.length, "store")} in this codebase</h2>
        <p>Writers are on the left, readers on the right. Pick one to see it alone.</p>
        <div className="rows">
          <button type="button" className="row" aria-pressed={only === null} onClick={() => setOnly(null)}><span className="row-title">All stores</span></button>
          {stores.map((s) => (
            <button key={s.id} type="button" className="row" aria-pressed={only === s.id} onClick={() => setOnly(s.id)}>
              <Mark group={s.node.group} />
              <span className="row-main"><span className="row-title">{s.node.name}</span></span>
              <span className="row-note">{s.writers.length === 0 && s.readers.length === 0 ? "Not used" : s.writers.length === 0 ? "No writer found" : s.readers.length === 0 ? "No reader found" : s.writers.length + s.readers.length}</span>
            </button>
          ))}
        </div>
      </section>
      <div className="split-main">
        {board.items.length > 0 && <Board items={board.items} edges={board.edges} frame={only ?? "all"} inset={inset} label="Data map" onOpen={(id) => select(id.replace(/^[wr]:/, ""))} />}
        {board.items.length === 0 && <Empty icon="data" title="Nothing reads or writes these yet"><p>They are declared in the schema, but no indexed code uses them.</p></Empty>}
      </div>
    </div>
  );
}

/* ---------- Product ---------- */

export function ProductView() {
  const { revision, model, go, select } = useApp();
  const load = useLoad(`product@${revision}`, async () => {
    const [cover, map, drift] = await Promise.all([api.featureCoverage(), api.product(), api.designDrift()]);
    return { cover, map, drift };
  });
  if (load.state === "error") return <Problem message={load.message} />;
  if (load.state === "loading") return <Waiting what="features" />;
  const { cover, map, drift } = load.data;
  const features = cover.features;
  const screens = model.nodes.filter((n) => n.kind === "ui_surface" || n.kind === "ui_element");
  const gaps = features.filter((f) => f.e2e_tests + f.unit_tests === 0 || f.prototypes === 0);

  if (features.length === 0) {
    return (
      <div className="page">
        <Empty icon="product" title="No features linked yet">
          <p>
            {screens.length > 0
              ? `CodeGraph found ${plural(screens.length, "screen and control", "screens and controls")} in your code. Open one and choose Connect to tie it to a feature, a design or a ticket.`
              : "Open any symbol and choose Connect to tie it to a feature, a design or a ticket. Links are saved in .codegraph/product.yaml, so your team gets them too."}
          </p>
        </Empty>
        {screens.length > 0 && <section className="card"><h3>Screens and controls</h3><Rows items={screens} render={(n) => <SymbolRow key={n.id} node={n} />} /></section>}
      </div>
    );
  }
  const cell = (n: number, one: string, missing: string) => (n > 0 ? <span>{plural(n, one)}</span> : <span className="gap"><Icon name="warn" size={14} /> {missing}</span>);
  return (
    <div className="page">
      <header>
        <h1>{gaps.length === 0 ? "Every feature has a design and a test" : `${plural(gaps.length, "feature")} of ${features.length} ${gaps.length === 1 ? "has" : "have"} a gap`}</h1>
      </header>
      <div className="table-wrap">
        <table>
          <thead><tr><th scope="col">Feature</th><th scope="col">Design</th><th scope="col">Interface</th><th scope="col">Code</th><th scope="col">Tests</th><th scope="col">Tickets</th></tr></thead>
          <tbody>
            {features.map((f) => (
              <tr key={f.feature_id}>
                <th scope="row">
                  <button type="button" className="text-btn" onClick={() => select(f.feature_id)}>{f.feature_name}</button>
                  {f.flags.length > 0 && <span className="row-sub">Behind {f.flags.join(", ")}</span>}
                </th>
                <td>{cell(f.prototypes, "design", "No design")}</td>
                <td>{f.ui_elements > 0 ? plural(f.ui_elements, "part") : <span className="quiet">None</span>}</td>
                <td>{plural(f.code_symbols, "symbol")}</td>
                <td>{cell(f.e2e_tests + f.unit_tests, "test", "No tests")}</td>
                <td>{f.tickets > 0 ? plural(f.tickets, "ticket") : <span className="quiet">None</span>}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="cards">
        <section className="card">
          <h3>Follow a control through the system</h3>
          <p>From the click to the database.</p>
          <Rows items={screens} render={(n) => <SymbolRow key={n.id} node={n} note="Play flow" noteTone="action" onClick={() => go({ view: "flow", id: n.id })} />} />
        </section>
        <section className="card">
          <h3>Designs</h3>
          <p>{drift.stale_implementations.length === 0 ? "No design is newer than its code." : `${plural(drift.stale_implementations.length, "design has", "designs have")} changed since the code did.`}</p>
          <div className="rows">
            {map.prototypes.map((p) => {
              const stale = drift.stale_implementations.some((s) => s.prototype_id === p.id);
              return (
                <button key={p.id} type="button" className="row" onClick={() => select(p.id)}>
                  <Mark group="interface" /><span className="row-main"><span className="row-title">{p.name}</span></span>
                  {stale && <span className="row-note warn">Newer than code</span>}
                </button>
              );
            })}
          </div>
        </section>
        {(cover.unmapped_ui_elements.length > 0 || cover.orphaned_feature_flags.length > 0) && (
          <section className="card">
            <h3>Not part of any feature</h3>
            <Rows items={[...cover.unmapped_ui_elements, ...cover.orphaned_feature_flags]} render={(n) => <div key={n} className="row static"><span className="row-title">{n}</span></div>} />
          </section>
        )}
      </div>
    </div>
  );

}

/* ---------- Health ---------- */

const stripFile = (id: string) => id.replace(/^file::/, "");

export function HealthView() {
  const { revision, model, spotlight } = useApp();
  const load = useLoad(`health@${revision}`, () => api.health());
  const bare = useMemo(() => untested(model), [model]);
  const byModule = useMemo(() => {
    const m = new Map<string, { bare: number; total: number }>();
    const set = new Set(bare.map((n) => n.id));
    for (const n of model.nodes) {
      if (!n.module || !["function", "method", "class", "struct"].includes(n.kind) || n.hub) continue;
      const row = m.get(n.module) ?? { bare: 0, total: 0 };
      row.total++;
      if (set.has(n.id)) row.bare++;
      m.set(n.module, row);
    }
    return [...m].map(([id, r]) => ({ id, name: model.modules.get(id)?.name ?? id, ...r })).filter((r) => r.bare > 0).sort((a, b) => b.bare - a.bare);
  }, [bare, model]);
  if (load.state === "error") return <Problem message={load.message} />;
  if (load.state === "loading") return <Waiting what="health" />;
  const { circular_dependencies: cycles, churn_hotspots: hot } = load.data;
  const most = Math.max(1, ...hot.map((h) => h.git_churn));
  const flat = hot.length > 1 && hot.every((h) => h.git_churn === hot[0].git_churn);
  const longest = Math.max(1, ...hot.map((h) => h.loc));
  const inFiles = (files: string[]) => model.nodes.filter((n) => files.includes(n.file)).map((n) => n.id);

  return (
    <div className="page">
      <header>
        <h1>{cycles.length === 0 ? "No import cycles" : plural(cycles.length, "import cycle")}, {plural(bare.length, "untested symbol")}</h1>
      </header>
      <div className="cards">
        <section className="card">
          <h3>Import cycles</h3>
          {cycles.length === 0 ? <p>No files import each other in a loop.</p> : <p>These files can’t be understood, tested or moved separately.</p>}
          {cycles.map((c) => {
            const files = c.map(stripFile);
            return (
              <div key={c.join()} className="cycle">
                <Loop size={c.length} />
                <ul>{files.map((f) => <li key={f} title={f}>{f}</li>)}</ul>
                <button type="button" className="btn small" onClick={() => spotlight(inFiles(files), `Import cycle across ${plural(files.length, "file")}`)}>Show on the map</button>
              </div>
            );
          })}
        </section>
        <section className="card">
          <h3>Untested code, most depended-on first</h3>
          <p>No test calls these directly, so a mistake here travels furthest unnoticed.</p>
          <Rows items={bare.filter((n) => n.fanIn > 0)} render={(n) => <SymbolRow key={n.id} node={n} note={plural(n.fanIn, "dependent")} />} />
          <button type="button" className="btn small" onClick={() => spotlight(bare.map((n) => n.id), plural(bare.length, "untested symbol"))}>Show all on the map</button>
        </section>
        <section className="card">
          <h3>{flat ? "Largest files" : "Files that change most"}</h3>
          <p>{flat ? "Every file has the same number of commits, so these are ranked by size." : "Frequent change in a large file is where bugs tend to gather."}</p>
          <div className="bars">
            {hot.slice(0, 8).map((h) => (
              <div key={h.file_path} className="bar" title={`${h.file_path}: ${plural(h.git_churn, "commit")}, ${plural(h.loc, "line")}, ${plural(h.symbol_count, "symbol")}`}>
                <span className="bar-name">{h.file_path}</span>
                <span className="bar-track"><i style={{ transform: `scaleX(${flat ? h.loc / longest : h.git_churn / most})` }} /></span>
                <span className="bar-value">{flat ? plural(h.loc, "line") : plural(h.git_churn, "commit")}</span>
              </div>
            ))}
          </div>
        </section>
        <section className="card">
          <h3>Modules with the most untested code</h3>
          <p>Functions, methods and types that no test calls directly.</p>
          <div className="bars">
            {byModule.slice(0, 8).map((m) => (
              <div key={m.id} className="bar" title={`${m.name}: ${m.bare} of ${m.total} untested`}>
                <span className="bar-name">{shortName(m.name)}</span>
                <span className="bar-track"><i style={{ transform: `scaleX(${m.bare / m.total})` }} /></span>
                <span className="bar-value">{m.bare} of {m.total}</span>
              </div>
            ))}
          </div>
        </section>
      </div>
    </div>
  );
}

function Loop({ size }: { size: number }) {
  const n = Math.min(size, 8);
  return (
    <svg width="56" height="56" viewBox="-28 -28 56 56" aria-hidden="true" className="loop">
      <circle r="19" />
      {Array.from({ length: n }, (_, i) => {
        const a = (i / n) * Math.PI * 2 - Math.PI / 2;
        return <circle key={i} className="loop-dot" cx={Math.cos(a) * 19} cy={Math.sin(a) * 19} r="4.5" />;
      })}
    </svg>
  );
}

/* ---------- Changes ---------- */

type DiffSource = { kind: "snapshot"; value: string } | { kind: "git"; value: string };

export function ChangesView() {
  const { revision, model, showOverlay, select } = useApp();
  const [picked, setPicked] = useState<DiffSource | null>(null);
  const [customRef, setCustomRef] = useState("");
  const meta = useLoad(`changes-meta@${revision}`, async () => {
    const [snaps, git] = await Promise.all([api.snapshots(), api.gitRefs()]);
    return { snapshots: snaps.snapshots, gitRefs: git.refs };
  });

  const snaps = meta.state === "ready" ? meta.data.snapshots : [];
  const gitRefs = meta.state === "ready" ? meta.data.gitRefs : [];
  const chosen: DiffSource | null =
    picked ??
    (snaps[0] ? { kind: "snapshot", value: snaps[0].name } : null) ??
    (gitRefs[0] ? { kind: "git", value: gitRefs[0].name } : null);

  const diff = useLoad(
    chosen ? `${chosen.kind}:${chosen.value}@${revision}` : null,
    () => (chosen!.kind === "git" ? api.gitDiff(chosen!.value) : api.diff(chosen!.value))
  );

  if (meta.state === "error") return <Problem message={meta.message} />;
  if (meta.state === "loading") return <Waiting what="snapshots and git refs" />;
  if (!chosen) {
    return (
      <Empty icon="changes" title="Save a snapshot or commit to compare against">
        <p>Take a snapshot or work inside a git repository with history. This view then shows every link added or removed, cycle deltas, and impacted tests.</p>
        <Command text="codegraph index --snapshot baseline" />
      </Empty>
    );
  }
  if (diff.state === "error") return <Problem message={diff.message} />;
  if (diff.state === "loading") return <Waiting what="changes" />;
  const useful = (e: { kind: string }) => e.kind !== "CONTAINS";
  const added = diff.data.diff.added_edges.filter(useful);
  const removed = diff.data.diff.removed_edges.filter(useful);
  const cycles = diff.data.circular_dependencies.length;
  const wt = diff.data.walkthrough;
  const gone = removed.filter((e) => !model.byId.has(e.src_id) || !model.byId.has(e.dst_id)).length;
  const overlayCaption = `Since ${chosen.value}: ${added.length} added, ${removed.length - gone} removed${gone > 0 ? `. ${gone} more ended at deleted symbols` : ""}`;
  const label = (id: string) => model.byId.get(id)?.name ?? id.split("::").pop() ?? id;
  const selectValue = `${chosen.kind}:${chosen.value}`;
  const lines = (edges: typeof added, sign: "added" | "removed") => (
    <section className="card">
      <h3>{plural(edges.length, `link ${sign}`, `links ${sign}`)}</h3>
      {edges.length === 0 && <p>None.</p>}
      <Rows
        items={edges} first={12}
        render={(e) => (
          <button key={`${e.src_id}|${e.dst_id}|${e.kind}`} type="button" className={`row ${sign}`} onClick={() => model.byId.has(e.src_id) && select(e.src_id)}>
            <span className="sign" aria-hidden="true">{sign === "added" ? "+" : "−"}</span>
            <span className="row-main"><span className="row-title">{label(e.src_id)} <em>{verb(e.kind).toLowerCase()}</em> {label(e.dst_id)}</span></span>
            {isInferred(e.provenance) && <span className="row-note">Inferred</span>}
          </button>
        )}
      />
    </section>
  );
  return (
    <div className="page">
      <header>
        <h1>{added.length + removed.length === 0 ? "The structure hasn’t changed" : `${plural(added.length, "link")} added, ${removed.length} removed`}</h1>
        <div className="header-tools">
          <label>
            Compared with
            <select
              value={selectValue}
              onChange={(e) => {
                const idx = e.target.value.indexOf(":");
                const k = e.target.value.slice(0, idx) as "snapshot" | "git";
                const v = e.target.value.slice(idx + 1);
                setPicked({ kind: k, value: v });
              }}
            >
              {snaps.length > 0 && (
                <optgroup label="Saved snapshots">
                  {snaps.map((s) => (
                    <option key={`snapshot:${s.name}`} value={`snapshot:${s.name}`}>
                      {s.name}{s.git_head ? ` (${s.git_head.slice(0, 7)})` : ""}
                    </option>
                  ))}
                </optgroup>
              )}
              {gitRefs.length > 0 && (
                <optgroup label="Git refs">
                  {gitRefs.map((r) => (
                    <option key={`git:${r.name}`} value={`git:${r.name}`}>
                      {r.label}
                    </option>
                  ))}
                </optgroup>
              )}
              {chosen.kind === "git" && !gitRefs.some((r) => r.name === chosen.value) && (
                <option value={`git:${chosen.value}`}>Git ref: {chosen.value}</option>
              )}
            </select>
          </label>
          <form
            className="ref-form"
            onSubmit={(e) => {
              e.preventDefault();
              const trimmed = customRef.trim();
              if (trimmed) {
                setPicked({ kind: "git", value: trimmed });
                setCustomRef("");
              }
            }}
          >
            <input
              type="text"
              value={customRef}
              onChange={(e) => setCustomRef(e.target.value)}
              placeholder="Git ref (e.g. main, HEAD~2)"
              aria-label="Compare against custom git ref"
            />
            <button type="submit" className="btn small" disabled={!customRef.trim()}>Diff ref</button>
          </form>
          {added.length + removed.length > 0 && (
            <button type="button" className="btn primary" onClick={() => showOverlay({ added: added.map((e) => [e.src_id, e.dst_id]), removed: removed.map((e) => [e.src_id, e.dst_id]) }, overlayCaption)}>Show on the map</button>
          )}
        </div>
      </header>
      <p className={cycles > 0 ? "verdict warn" : "verdict good"}>
        <Icon name={cycles > 0 ? "warn" : "check"} size={16} />
        {wt && (wt.new_cycles.length > 0 || wt.resolved_cycles.length > 0)
          ? `Cycle delta: +${wt.new_cycles.length} new, −${wt.resolved_cycles.length} resolved (${plural(cycles, "cycle")} total).`
          : cycles > 0
            ? `${plural(cycles, "import cycle")} in the current code. Health shows where.`
            : "No import cycles in the current code."}
      </p>
      <div className="cards">
        {lines(added, "added")}
        {lines(removed, "removed")}
        {wt && wt.tests_to_run.length > 0 && (
          <section className="card">
            <h3>Recommended tests to run ({wt.tests_to_run.length})</h3>
            <Rows
              items={wt.tests_to_run}
              first={10}
              render={(t) => (
                <button key={t.node_id} type="button" className="row" onClick={() => model.byId.has(t.node_id) && select(t.node_id)}>
                  <Mark group="test" />
                  <span className="row-main"><span className="row-title">{t.name}</span><span className="row-sub">{t.location}</span></span>
                </button>
              )}
            />
          </section>
        )}
        {wt && (wt.affected_features.length > 0 || wt.affected_ui_elements.length > 0 || wt.affected_prototypes.length > 0 || wt.related_tickets.length > 0) && (
          <section className="card">
            <h3>Impacted product, UI &amp; tickets</h3>
            <Rows
              items={[
                ...wt.affected_features.map((f) => ({ id: f.id, label: `Feature: ${f.name}`, group: "product" as const })),
                ...wt.affected_ui_elements.map((u) => ({ id: u.id, label: `UI: ${u.name}`, group: "interface" as const })),
                ...wt.affected_prototypes.map((p) => ({ id: p.id, label: `Prototype: ${p.name}`, group: "interface" as const })),
                ...wt.related_tickets.map((t) => ({ id: t.id, label: `Ticket: ${t.name}`, group: "product" as const })),
              ]}
              first={12}
              render={(item) => (
                <button key={item.id} type="button" className="row" onClick={() => model.byId.has(item.id) && select(item.id)}>
                  <Mark group={item.group} />
                  <span className="row-main"><span className="row-title">{item.label}</span></span>
                </button>
              )}
            />
          </section>
        )}
      </div>
    </div>
  );
}

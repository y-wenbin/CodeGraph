import { useMemo, useState } from "react";
import { Board, type BoardEdge, type BoardItem } from "../components/Board";
import { Empty } from "../components/bits";
import { Mark } from "../components/Icon";
import { accessOf, dataStores, groupOf, isInferred } from "../model";
import { baseName, plural, useApp } from "../shell";
import { dataLayout } from "./layouts";

export function DataView() {
  const { model, inset, select } = useApp();
  const [picked, setPicked] = useState<string | null | undefined>(undefined);
  const stores = useMemo(() => dataStores(model), [model]);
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
      const access = accessOf(e.kind);
      if (!access || !ids.has(store)) continue;
      const write = access === "writes";
      const id = `${access}|${fn}|${store}`;
      if (seen.has(id)) continue;
      seen.add(id);
      edges.push({ id, from: write ? `w:${fn}` : store, to: write ? store : `r:${fn}`, inferred: isInferred(e.provenance) });
    }
    return { items, edges };
  }, [stores, only, model]);

  if (stores.length === 0) {
    return (
      <Empty icon="data" title="No tables or events found">
        <p>The Cartographer looks for SQL statements and publish or subscribe calls. When it finds one, the table appears here with everything that touches it.</p>
      </Empty>
    );
  }
  return (
    <div className="split">
      <section className="side" aria-label="Tables and events">
        <h2>{plural(stores.length, "store")} in this codebase</h2>
        <p>Writers are on the left, readers on the right. Pick one to see it alone.</p>
        <div className="rows">
          <button type="button" className="row" aria-pressed={only === null} onClick={() => setPicked(null)}><span className="row-title">All stores</span></button>
          {stores.map((s) => (
            <button key={s.id} type="button" className="row" aria-pressed={only === s.id} onClick={() => setPicked(s.id)}>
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

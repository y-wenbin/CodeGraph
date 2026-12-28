import { api } from "../api";
import { Board, type BoardEdge, type BoardItem } from "../components/Board";
import { Empty, NoSymbol, PickSymbol, Waiting } from "../components/bits";
import { layoutSemanticSlice } from "../layout";
import { groupOf, isInferred, verb, type Model } from "../model";
import { placeOf, plural, useApp, useLoad } from "../shell";
import type { EgoGraphResponse } from "../types";

/** Cards drawn on each side of the subject */
const PER_SIDE = 12;

/** The subject in the middle, what uses it on the left, and what it uses, or both, on the right. */
async function linkBoard({ center, nodes: around, edges: links }: EgoGraphResponse, model: Model) {
  const centre = center.id;
  const weight = (id: string) => model.byId.get(id)?.fanIn ?? 0;
  const nodes = around
    .filter((n) => n.kind !== "file" && n.kind !== "module")
    .sort((a, b) => Number(b.id === centre) - Number(a.id === centre) || weight(b.id) - weight(a.id));
  // One link for each pair. Links among the neighbours belong to their own pages.
  const seen = new Set<string>();
  const edges = links.filter((e) => {
    const pair = `${e.src_id}|${e.dst_id}`;
    if (e.kind === "CONTAINS" || (e.src_id !== centre && e.dst_id !== centre) || seen.has(pair)) return false;
    seen.add(pair);
    return true;
  });
  const incoming = new Map(edges.filter((e) => e.src_id !== centre).map((e) => [e.src_id, e]));
  const outgoing = new Map(edges.filter((e) => e.dst_id !== centre).map((e) => [e.dst_id, e]));
  const left = nodes.filter((n) => incoming.has(n.id) && !outgoing.has(n.id));
  const right = nodes.filter((n) => outgoing.has(n.id));
  const shown = new Set([centre, ...[...left.slice(0, PER_SIDE), ...right.slice(0, PER_SIDE)].map((n) => n.id)]);
  const drawn = edges.filter((e) => shown.has(e.src_id) && shown.has(e.dst_id));

  const relation = (id: string) => {
    const [from, to] = [incoming.get(id), outgoing.get(id)];
    if (from && to) return `${verb(from.kind)} & ${verb(to.kind, "in").toLowerCase()} this`;
    return from ? `${verb(from.kind)} this` : to ? `${verb(to.kind, "in")} this` : "";
  };
  const boxes = await layoutSemanticSlice(
    nodes.filter((n) => shown.has(n.id)).map((n) => ({ id: n.id, label: n.name })),
    // Without the links back from the right, as a cycle makes the layout swap sides
    drawn.filter((e) => !outgoing.has(e.src_id)).map((e) => ({ id: `${e.src_id}|${e.dst_id}`, source: e.src_id, target: e.dst_id }))
  );
  const items: BoardItem[] = boxes.map(({ id, x, y, width: w, height: h }) => {
    const n = nodes.find((n) => n.id === id)!;
    const isCentre = id === centre;
    const sub = isCentre ? placeOf(n.file_path, n.start_line) : relation(id);
    return { id, x, y, w, h, title: n.name, sub, label: `${n.name}, ${sub}`, group: groupOf(n.kind), tone: isCentre ? "center" : undefined, delay: isCentre ? 0 : 0.06 };
  });
  return {
    centre, items, hidden: left.length + right.length - (shown.size - 1),
    edges: drawn.map((e): BoardEdge => ({ id: `${e.src_id}|${e.dst_id}`, from: e.src_id, to: e.dst_id, inferred: isInferred(e.provenance), tone: "accent" })),
  };
}

export function LinksView() {
  const { route, model, inset, sheet, revision, go } = useApp();
  const id = route.id;
  const load = useLoad(id ? `${id}@${revision}` : null, async () => linkBoard(await api.ego(id!), model));

  if (!id) return <PickSymbol view="links" />;
  if (load.state === "error") return <NoSymbol failed={load} />;
  if (load.state === "loading") return <Waiting what="links" />;
  const { centre, items, edges, hidden } = load.data;
  if (items.length <= 1) {
    return (
      <Empty icon="links" title="No links found">
        <p>Nothing in the indexed code calls, uses or tests this symbol. It may be an entry point, or unused.</p>
      </Empty>
    );
  }
  return (
    <>
      <Board items={items} edges={edges} frame={centre} inset={inset} sheet={sheet} label="Direct links" onOpen={(n) => go({ id: n })} />
      {hidden > 0 && (
        <p className="board-note">Showing the most connected {items.length - 1}. The panel lists {plural(hidden, "more symbol")}.</p>
      )}
    </>
  );
}

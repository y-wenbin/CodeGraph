import type { FlowStep } from "./types";

/** Lists of symbols as the server sends them: by file, with what the symbols of a file share written once. */

/** A list by file. A field beside `symbols` holds for every symbol that has none of its own. */
export type ByFile<T> = Array<{ file: string; symbols: object[] } & Partial<Omit<T, "name" | "line" | "id">>>;

interface Sent {
  file: string;
  name: string;
  kind: string;
  line: number;
  scope?: string;
  id?: string;
}

export interface Listed {
  node_id: string;
  name: string;
  kind: string;
  location: string;
}

/** The rule that the server states in its MCP instructions and in `the-cartographer --help`. */
function idOf({ id, kind, file, scope, name }: Sent): string {
  if (id) return id;
  if (kind === "file" || kind === "ui_surface") return `${kind}::${file}`;
  if (["table", "route", "event", "ticket"].includes(kind)) return `${kind}::${name}`;
  return [kind, file, scope, name].filter(Boolean).join("::");
}

/** One entry for each symbol, with every field it has or shares. */
export function flatten<T extends Listed>(list: ByFile<T>): T[] {
  return list.flatMap(({ symbols, ...shared }) =>
    symbols.map((symbol) => {
      const { file, line, scope, id, ...rest } = { ...shared, ...symbol } as unknown as Sent;
      return { ...rest, node_id: idOf({ file, line, scope, id, ...rest }), location: `${file}:${line}` } as unknown as T;
    })
  );
}

export const nearestFirst = <T extends { depth: number }>(entries: T[]): T[] => [...entries].sort((a, b) => a.depth - b.depth);

/** What a trace sends for each step: the symbol it leads to, and where it comes from. */
export interface SentStep extends Listed {
  depth: number;
  /** The name of the entry or of another step's symbol, or its id where several have that name. */
  from: string;
  edge_kind: string;
  provenance: string;
}

/** The steps level by level, with those of one symbol together, as a trace is played. */
export function stepsOf(trace: { entry_id: string; entry_name: string; steps: ByFile<SentStep> }): FlowStep[] {
  const sent = nearestFirst(flatten(trace.steps));
  const byName = new Map([[trace.entry_name, trace.entry_id], ...sent.map((s): [string, string] => [s.name, s.node_id])]);
  const steps = sent.map(({ node_id, name, kind, location, from, ...link }): FlowStep => ({
    ...link, from_id: byName.get(from) ?? from, to_id: node_id, to_name: name, to_kind: kind, to_location: location,
  }));
  const reachedAt = new Map([[trace.entry_id, 0]]);
  const ordered: FlowStep[] = [];
  for (const depth of new Set(steps.map((s) => s.depth))) {
    const level = steps.filter((s) => s.depth === depth).sort((a, b) => reachedAt.get(a.from_id)! - reachedAt.get(b.from_id)!);
    for (const { to_id } of level) if (!reachedAt.has(to_id)) reachedAt.set(to_id, reachedAt.size);
    ordered.push(...level);
  }
  return ordered;
}

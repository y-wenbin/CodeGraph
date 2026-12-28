import { groupOf, isInferred } from "./model";
import { plural } from "./shell";
import type { Completeness, FlowStep, ImpactEntry, ImpactReport, SnapshotEdge, Unresolved } from "./types";

/**
 * The one-sentence answer at the top of Flow, Impact and Changes. Every word is a count or a name
 * from the graph. Nothing here judges: a reader decides what is safe. Names come back in backticks.
 */

const quote = (name: string) => `\`${name.replaceAll("`", "")}\``;

/** A comma keeps the outer "and" apart from one inside a part: "writes to a and b, and reads c". */
const list = (parts: string[]) => {
  const and = parts.some((p) => p.includes(" and ")) ? ", and " : " and ";
  return [parts.slice(0, -1).join(", "), ...parts.slice(-1)].filter(Boolean).join(and);
};

/** Up to three names read well in a sentence; past that, two and a count. */
const named = (names: string[]) =>
  list(names.length > 3 ? [...names.slice(0, 2).map(quote), `${names.length - 2} more`] : names.map(quote));

/** The answer, then what limits it. */
const sentences = (answer: string, limits: Array<string | false>, { status, reasons = [] }: Partial<Completeness> = {}) => {
  const unexplained = status === "partial" && reasons.length === 0 && "This result is partial, so there may be more";
  const gaps = status === "partial" || status === "not_found" ? reasons.map((r) => r.message.replace(/\.$/, "")) : [];
  return [answer, ...limits, unexplained, ...gaps].filter(Boolean).join(". ") + ".";
};

/** A request that stands for no symbol, or for more than one. */
export function unresolvedConclusion({ status, requested, candidates_total: total }: Unresolved): string {
  if (status === "ambiguous") return `${quote(requested)} can mean ${plural(total, "symbol")}.`;
  return `The graph has nothing called ${quote(requested)}.${total > 0 ? ` ${plural(total, "name is", "names are")} close to it.` : ""}`;
}

const inferredLinks = (links: Array<{ provenance: string }>) => {
  const n = links.filter((l) => isInferred(l.provenance)).length;
  return n > 0 && `${n} of ${plural(links.length, "link")} ${n === 1 ? "is" : "are"} inferred, not read from source`;
};

/** What a flow does besides running code, most consequential first. */
const EFFECTS: Array<[kind: string, says: string]> = [
  ["CONTAINS_UI", "shows"],
  ["IMPLEMENTED_BY", "is implemented by"],
  ["CALLS_ROUTE", "requests"],
  ["EXPOSES_ROUTE", "exposes"],
  ["WRITES_TABLE", "writes to"],
  ["READS_TABLE", "reads"],
  ["PUBLISHES_EVENT", "publishes"],
  ["SUBSCRIBES_EVENT", "listens to"],
];

export function flowConclusion({ entry, steps, packageOf, gaps }: {
  entry: { id: string; name: string };
  steps: FlowStep[];
  packageOf: (id: string) => string | null;
  gaps?: Completeness;
}): string {
  const name = quote(entry.name);
  if (gaps?.status === "not_found") return sentences(`The graph has no flow for ${name}`, [], gaps);
  if (steps.length === 0) {
    const nothing = gaps?.status === "partial" ? `No step to show from ${name}` : `The index holds nothing that ${name} calls or uses`;
    return sentences(nothing, [], gaps);
  }
  const code = new Map(steps.filter((s) => groupOf(s.to_kind) === "code" && s.to_id !== entry.id).map((s) => [s.to_id, s.to_kind]));
  const says: string[] = [];
  if (code.size > 0) {
    const callable = [...code.values()].every((k) => k === "function" || k === "method");
    const packages = new Set([...code.keys()].map(packageOf));
    const across = packages.size > 1 && !packages.has(null) ? ` across ${packages.size} packages` : "";
    says.push(`reaches ${plural(code.size, callable ? "function" : "symbol")}${across}`);
  }
  for (const [kind, verb] of EFFECTS) {
    const names = [...new Set(steps.filter((s) => s.edge_kind === kind).map((s) => s.to_name))];
    if (names.length > 0) says.push(`${verb} ${named(names)}`);
  }
  const others = new Set(steps.map((s) => s.to_id).filter((to) => to !== entry.id)).size;
  const answer = `${name} ${list(says) || (others > 0 ? `leads to ${plural(others, "linked item")}` : "only calls itself")}`;
  return sentences(answer, [inferredLinks(steps)], gaps);
}

/** What a change to `subject` reaches. Tests have a list and a count of their own, and so do files. */
export function reachedBy(subject: string, affected: ImpactEntry[]): { symbols: ImpactEntry[]; tests: ImpactEntry[] } {
  const others = affected.filter((a) => a.node_id !== subject && a.kind !== "file" && a.kind !== "module");
  return { symbols: others.filter((a) => a.kind !== "test"), tests: others.filter((a) => a.kind === "test") };
}

export function impactConclusion({ name, depth, reached, tests, unsure, moduleOf, gaps }: {
  name: string;
  depth: number;
  /** The symbols of `reachedBy`. */
  reached: ImpactEntry[];
  tests: number;
  /** How many of `reached` rest on an inferred link. */
  unsure: number;
  moduleOf: (id: string) => string | null;
  gaps?: Partial<ImpactReport>;
}): string {
  const members = gaps?.members_included ?? 0;
  const subject = members === 0 ? quote(name) : `${quote(name)} or its ${members === 1 ? "member" : `${members} members`}`;
  // Tests are searched further than the rest, nearest first, so those that were left out are the furthest.
  const furthest = gaps?.omitted?.tests_to_run ? (gaps.tests_max_depth ?? 0) : Math.max(0, ...(gaps?.tests_to_run ?? []).map((t) => t.depth));
  const isFar = furthest > depth;
  const covered = tests === 0 ? "no test was found that reaches it" : `${plural(tests, "test reaches", "tests reach")} it${isFar ? ` in up to ${plural(furthest, "step")}` : ""}`;
  const within = `Within ${plural(depth, "step")}`;
  const say = (found: string) => (isFar ? `${found}. ${covered}` : `${found}; ${covered}`);
  if (reached.length === 0) return sentences(say(`${within}, nothing else in the index depends on ${subject}`), [], gaps);
  const callers = reached.every((r) => r.via_kind === "CALLS");
  const modules = new Set(reached.map((r) => moduleOf(r.node_id)));
  const where = modules.has(null) ? "" : ` in ${plural(modules.size, "module")}`;
  const what = plural(reached.length, callers ? "caller" : "dependent symbol");
  const least = gaps?.omitted?.affected_symbols ? "at least " : "";
  return sentences(say(`${within}, changing ${subject} reaches ${least}${what}${where}`), [
    unsure > 0 && `${unsure} of ${what} ${unsure === 1 ? "rests" : "rest"} on an inferred link`,
  ], gaps);
}

export function changesConclusion({ base, files, added, removed, moduleOf, gaps }: {
  base: string;
  /** Files changed since a git ref. A snapshot stores links only, so it cannot say. */
  files?: number;
  added: SnapshotEdge[];
  removed: SnapshotEdge[];
  moduleOf: (id: string) => string | null;
  gaps?: Completeness;
}): string {
  const crossing = added.filter((e) => {
    const [from, to] = [moduleOf(e.src_id), moduleOf(e.dst_id)];
    return from !== null && to !== null && from !== to;
  }).length;
  const between = crossing > 0 ? ` (${crossing} between modules)` : "";
  const says = files === undefined ? [] : [files === 0 ? "no files changed" : `${plural(files, "file")} changed`];
  if (added.length + removed.length === 0) says.push("no links were added or removed");
  if (added.length > 0) says.push(`${plural(added.length, "link was", "links were")} added${between}`);
  if (removed.length > 0) says.push(`${plural(removed.length, "link was", "links were")} removed`);
  return sentences(`Compared with ${quote(base)}, ${list(says)}`, [inferredLinks([...added, ...removed])], gaps);
}

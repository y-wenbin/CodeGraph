import { isMark, provenanceBit, provenanceLayerOf, type Model, type ModelNode } from "../model";
import { OLD_PROJECT_DIR } from "../oldName";
import { elevationOf } from "./elevation";

/** How many group colours exist. Later groups share the neutral one: a repeated hue would lie. */
export const TONES = 7;

export interface Sym {
  node: ModelNode;
  group: number;
  section: number;
  file: number;
  /** 0 to 1, from `elevationOf`. */
  height: number;
}

/** A package, or a module when the repository has only one package. */
export interface Group {
  id: string;
  name: string;
  /** 1 to TONES, or 0 for neutral. */
  tone: number;
  sections: number[];
  count: number;
  /** Links between symbols that cross into and out of this group. */
  usedBy: number;
  uses: number;
}

/** A module, or a file when modules are already the groups. */
export interface Section {
  id: string;
  name: string;
  group: number;
  files: number[];
  count: number;
}

export interface FileSpan {
  path: string;
  section: number;
  /** Members are contiguous in `Atlas.syms`, in source order. */
  start: number;
  end: number;
}

export interface Thread {
  from: number;
  to: number;
  count: number;
  provMask: number;
}

/** The repository as drawn: every symbol once, ordered group by group, module by module, file by file. */
export interface Atlas {
  syms: Sym[];
  /** Position in `syms` by model index; -1 when the node is not drawn. */
  slot: Int32Array;
  groups: Group[];
  sections: Section[];
  files: FileSpan[];
  /** Links added up between files. */
  threads: Thread[];
  /** Links added up between sections; `sectionLinks[a].get(b)` is how much a uses b. */
  sectionLinks: Array<Map<number, number>>;
  /**
   * How much of b's surface a relies on: the number of different symbols, not of calls. One helper
   * called 300 times says less about structure than ten functions called once each. Two sections
   * that share nothing but a single everyday helper do not count as related.
   */
  reach: Array<Map<number, number>>;
  /** What a group is called in this repository. */
  groupWord: "package" | "module";
}

/** Links that say one thing needs another. Two files changing together is not a dependency. */
export const isDependency = (kind: string): boolean => kind !== "CONTAINS" && kind !== "CO_CHANGES_WITH" && kind !== "RELATED";

const LOOSE = "loose";
/** Features and tickets are kept in The Cartographer's own folder. To a reader they are the product. */
const nameOf = (name: string) => (name === LOOSE ? "Product and design" : name === ".cartographer" || name === OLD_PROJECT_DIR ? "Product" : name);

/** Orders items so that the most strongly linked end up beside each other. */
function chain(ids: number[], weight: (a: number, b: number) => number, size: (a: number) => number): number[] {
  if (ids.length < 3) return ids;
  const rest = [...ids].sort((a, b) => size(b) - size(a) || a - b);
  const out = [rest.shift()!];
  while (rest.length > 0) {
    let best = 0;
    let bestW = -1;
    let front = false;
    for (let i = 0; i < rest.length; i++) {
      const head = weight(out[0], rest[i]);
      const tail = weight(out[out.length - 1], rest[i]);
      if (Math.max(head, tail) > bestW) {
        bestW = Math.max(head, tail);
        best = i;
        front = head > tail;
      }
    }
    const [next] = rest.splice(best, 1);
    if (front) out.unshift(next);
    else out.push(next);
  }
  return out;
}

/** The result depends only on the graph, so the same repository always draws the same map. */
export function buildAtlas(model: Model): Atlas {
  const marks = model.nodes.filter(isMark);
  const domainOf = (n: ModelNode) => model.domainOf(n) ?? LOOSE;
  const single = new Set(marks.map(domainOf).filter((d) => d !== LOOSE)).size < 2;
  const fileOf = (n: ModelNode) => n.file || `${n.kind}s`;
  const groupId = (n: ModelNode) => (single ? n.module ?? LOOSE : domainOf(n));
  const sectionId = (n: ModelNode) => (single || n.module === null ? fileOf(n) : n.module);

  // 1. Name everything, in a stable order.
  const tree = new Map<string, Map<string, Map<string, ModelNode[]>>>();
  for (const n of marks) {
    const g = tree.get(groupId(n)) ?? new Map<string, Map<string, ModelNode[]>>();
    tree.set(groupId(n), g);
    const s = g.get(sectionId(n)) ?? new Map<string, ModelNode[]>();
    g.set(sectionId(n), s);
    const f = s.get(fileOf(n));
    if (f) f.push(n);
    else s.set(fileOf(n), [n]);
  }
  const sizeOf = (g: Map<string, Map<string, ModelNode[]>>) => [...g.values()].reduce((t, s) => t + [...s.values()].reduce((u, f) => u + f.length, 0), 0);
  const groupKeys = [...tree.keys()].sort((a, b) => sizeOf(tree.get(b)!) - sizeOf(tree.get(a)!) || a.localeCompare(b));
  const gAt = new Map(groupKeys.map((k, i) => [k, i]));
  const sectionKeys = groupKeys.flatMap((g) => [...tree.get(g)!.keys()].sort().map((s) => ({ g, s, key: `${g}\n${s}` })));
  const sAt = new Map(sectionKeys.map((k, i) => [k.key, i]));
  const sectionOf = (n: ModelNode) => sAt.get(`${groupId(n)}\n${sectionId(n)}`)!;

  // 2. Add up links between groups and between sections, to decide who sits beside whom.
  const sectionLinks = sectionKeys.map(() => new Map<number, number>());
  const groupLinks = groupKeys.map(() => new Map<number, number>());
  const used = sectionKeys.map(() => new Map<number, Set<number>>());
  const bump = (m: Map<number, number>, k: number) => m.set(k, (m.get(k) ?? 0) + 1);
  const drawn = new Uint8Array(model.nodes.length);
  for (const n of marks) drawn[n.index] = 1;
  const links = model.edges.filter((e) => isDependency(e.kind) && e.src !== e.dst && drawn[e.src] && drawn[e.dst]);
  for (const e of links) {
    const [a, b] = [model.nodes[e.src], model.nodes[e.dst]];
    const [sa, sb] = [sectionOf(a), sectionOf(b)];
    if (sa !== sb) {
      bump(sectionLinks[sa], sb);
      const set = used[sa].get(sb) ?? new Set<number>();
      used[sa].set(sb, set.add(e.dst));
    }
    if (groupId(a) !== groupId(b)) bump(groupLinks[gAt.get(groupId(a))!], gAt.get(groupId(b))!);
  }
  const reach = used.map((m) => new Map([...m].filter(([, set]) => set.size > 1 || !model.nodes[[...set][0]].hub).map(([b, set]) => [b, set.size])));
  const both = (m: Array<Map<number, number>>) => (a: number, b: number) => (m[a].get(b) ?? 0) + (m[b].get(a) ?? 0);
  const total = (m: Array<Map<number, number>>, to: number) => m.reduce((t, x) => t + (x.get(to) ?? 0), 0);

  // 3. Lay every symbol out in one line. Each group, section and file is one run of it.
  const highest = Math.max(1e-6, ...marks.map((n) => Math.max(0, elevationOf(n))));
  const groups: Group[] = groupKeys.map((id, i) => ({
    id,
    name: nameOf((single ? model.modules.get(id)?.name : model.domains.find((d) => d.id === id)?.name) ?? id),
    tone: i < TONES ? i + 1 : 0,
    sections: [],
    count: sizeOf(tree.get(id)!),
    usedBy: total(groupLinks, i),
    uses: [...groupLinks[i].values()].reduce((a, b) => a + b, 0),
  }));
  const sections: Section[] = sectionKeys.map(({ g, s }) => ({
    id: s,
    name: model.modules.get(s)?.name ?? s.replace(/\.[a-z]+$/i, ""),
    group: gAt.get(g)!,
    files: [],
    count: [...tree.get(g)!.get(s)!.values()].reduce((t, f) => t + f.length, 0),
  }));
  const syms: Sym[] = [];
  const files: FileSpan[] = [];
  const slot = new Int32Array(model.nodes.length).fill(-1);
  for (const g of chain(groups.map((_, i) => i), both(groupLinks), (i) => groups[i].count)) {
    const mine = sections.flatMap((s, i) => (s.group === g ? [i] : []));
    groups[g].sections = chain(mine, both(sectionLinks), (i) => sections[i].count);
    for (const s of groups[g].sections) {
      for (const [path, nodes] of [...tree.get(groups[g].id)!.get(sections[s].id)!].sort((a, b) => a[0].localeCompare(b[0]))) {
        nodes.sort((a, b) => a.line - b.line || a.id.localeCompare(b.id));
        sections[s].files.push(files.length);
        files.push({ path, section: s, start: syms.length, end: syms.length + nodes.length });
        for (const node of nodes) {
          slot[node.index] = syms.length;
          syms.push({ node, group: g, section: s, file: files.length - 1, height: Math.max(0, elevationOf(node)) / highest });
        }
      }
    }
  }

  const pairs = new Map<number, number>();
  const pairMasks = new Map<number, number>();
  for (const e of links) {
    const [a, b] = [syms[slot[e.src]].file, syms[slot[e.dst]].file];
    if (a !== b) {
      const key = a * files.length + b;
      bump(pairs, key);
      pairMasks.set(key, (pairMasks.get(key) ?? 0) | provenanceBit(provenanceLayerOf(e.provenance)));
    }
  }
  const threads = [...pairs].map(([key, count]) => ({
    from: Math.floor(key / files.length),
    to: key % files.length,
    count,
    provMask: pairMasks.get(key) ?? 0,
  }));
  threads.sort((a, b) => b.count - a.count || a.from - b.from || a.to - b.to);
  return { syms, slot, groups, sections, files, threads, sectionLinks, reach, groupWord: single ? "module" : "package" };
}

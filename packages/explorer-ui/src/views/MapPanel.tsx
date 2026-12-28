import { useMemo, useState } from "react";
import { api } from "../api";
import { MOST_THREADS, type ColorBy, type Layout } from "../chart/engine";
import { restsOn, trunkOf } from "../chart/tree";
import type { Atlas, Group } from "../chart/atlas";
import { Icon, Mark } from "../components/Icon";
import {
  GROUP_LABEL,
  PROVENANCE_LAYERS,
  PROVENANCE_LAYER_LABEL,
  provenanceLayerOf,
  shortName,
  untested,
  type Group as Kind,
  type ProvenanceLayer,
} from "../model";
import { plural, useApp, useLoad } from "../shell";

export const KINDS: Kind[] = ["code", "interface", "contract", "data", "product", "test"];
/** From here on, a symbol without a test is worth pointing out. */
const WIDELY_USED = 5;

export interface Highlight {
  key: string;
  ids: Set<string>;
  caption: string;
}

interface Props {
  atlas: Atlas;
  layout: Layout;
  colorBy: ColorBy;
  onColorBy: (by: ColorBy) => void;
  hidden: { groups: Set<string>; kinds: Set<Kind>; provenances: Set<ProvenanceLayer> };
  onHidden: (next: { groups: Set<string>; kinds: Set<Kind>; provenances: Set<ProvenanceLayer> }) => void;
  focused: string | null;
  onFocus: (group: string | null) => void;
  highlight: Highlight | null;
  onHighlight: (h: Highlight | null) => void;
  onClose: () => void;
}

const flip = <T,>(set: Set<T>, item: T): Set<T> => {
  const next = new Set(set);
  if (!next.delete(item)) next.add(item);
  return next;
};

/** What the map means, what stands out in it, and what is on it. */
export function MapPanel({ atlas, layout, colorBy, onColorBy, hidden, onHidden, focused, onFocus, highlight, onHighlight, onClose }: Props) {
  const { model, revision, select } = useApp();
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const health = useLoad(`health@${revision}`, () => api.health());
  const word = atlas.groupWord;

  const trunk = useMemo(() => atlas.sections[trunkOf(restsOn(atlas))]?.name ?? "", [atlas]);

  const findings = useMemo(() => {
    const found: Array<Highlight & { title: string; note: string }> = [];
    const cycles = health.state === "ready" ? health.data.circular_dependencies : [];
    if (cycles.length > 0) {
      const files = new Set(cycles.flat().map((f) => f.replace(/^file::/, "")));
      const title = plural(cycles.length, "import cycle");
      found.push({ key: "cycles", title, note: `${files.size} files import each other in a loop`, caption: title, ids: new Set(model.nodes.filter((n) => files.has(n.file)).map((n) => n.id)) });
    }
    const bare = untested(model).filter((n) => n.fanIn >= WIDELY_USED);
    if (bare.length > 0) {
      const title = `${plural(bare.length, "symbol")} with no direct test`;
      found.push({ key: "bare", title, note: `Each has ${WIDELY_USED} or more others depending on it`, caption: `${plural(bare.length, "widely used symbol")} with no direct test`, ids: new Set(bare.map((n) => n.id)) });
    }
    return found;
  }, [health, model]);

  const tallest = useMemo(() => [...atlas.syms].sort((a, b) => b.height - a.height).slice(0, 3), [atlas]);
  const kinds = useMemo(() => {
    const c = new Map<Kind, number>();
    for (const s of atlas.syms) c.set(s.node.group, (c.get(s.node.group) ?? 0) + 1);
    return KINDS.filter((k) => c.has(k)).map((k) => ({ kind: k, count: c.get(k)! }));
  }, [atlas]);

  const about: Record<Layout, [title: string, how: string]> = {
    ring: ["What depends on what", `Each spike is a symbol. The taller it is, the more depends on it. Threads join files that use each other${colorBy === "group" ? `, in the colour of the ${word} they lead to` : ""}.`],
    web: ["What belongs together", `Linked symbols pull each other close. ${colorBy === "group" ? "Grey links" : "Paler links"} cross between ${word}s, so a cluster with many of them is hard to change alone.`],
    tree: ["What rests on what", `Each layer needs the ones below it, and layer 0 needs nothing. The trunk is ${shortName(trunk)}, which most others depend on. Every speck on a branch is one link.`],
  };
  const [title, how] = about[layout];
  const fileCount = new Set(atlas.files.map((f) => f.path)).size;
  const provCounts = useMemo(() => {
    const counts = new Map<ProvenanceLayer, number>();
    for (const e of model.edges) {
      if (e.kind === "CONTAINS") continue;
      const layer = provenanceLayerOf(e.provenance);
      counts.set(layer, (counts.get(layer) ?? 0) + 1);
    }
    return counts;
  }, [model]);
  const some = hidden.groups.size > 0 || hidden.kinds.size > 0 || hidden.provenances.size > 0;
  const toggle = (id: string) => setOpen((o) => flip(o as Set<string>, id));

  return (
    <aside className="map-panel" data-no-pan aria-label="About this map">
      <header>
        <h2>{title}</h2>
        <button type="button" className="icon-btn" aria-label="Hide this panel" onClick={onClose}><Icon name="close" /></button>
      </header>
      <div className="map-panel-body">
        <p className="how">{how}</p>
        <p className="quiet">
          {plural(atlas.syms.length, "symbol")} in {plural(fileCount, "file")}, with {plural(atlas.threads.length, "link")} between files.
          {layout === "ring" && atlas.threads.length > MOST_THREADS && ` The strongest ${MOST_THREADS.toLocaleString("en-US")} are drawn.`}
        </p>

        {findings.length > 0 && (
          <section>
            <h3>Worth a look</h3>
            <div className="rows">
              {findings.map((f) => (
                <button key={f.key} type="button" className="row" aria-pressed={highlight?.key === f.key} onClick={() => onHighlight(highlight?.key === f.key ? null : f)}>
                  <span className="warn"><Icon name="warn" size={16} /></span>
                  <span className="row-main"><span className="row-title">{f.title}</span><span className="row-sub">{f.note}</span></span>
                </button>
              ))}
            </div>
          </section>
        )}

        <section>
          <h3>Most depended on</h3>
          <div className="rows">
            {tallest.map(({ node, group }) => (
              <button key={node.id} type="button" className="row slim" title={`${node.name} — ${plural(node.fanIn, "dependent")}`} onClick={() => select(node.id)}>
                <span className={colorBy === "group" ? `toned p-${atlas.groups[group].tone}` : ""}><Mark group={node.group} /></span>
                <span className="row-title mono">{node.name}</span>
                <span className="row-note">{plural(node.fanIn, "dependent")}</span>
              </button>
            ))}
          </div>
        </section>

        <section>
          <div className="section-head">
            <h3>Colour by</h3>
            <div className="choices" role="radiogroup" aria-label="Colour by">
              {(["group", "kind"] as const).map((c) => (
                <button key={c} type="button" role="radio" aria-checked={colorBy === c} onClick={() => onColorBy(c)}>{c === "group" ? word.charAt(0).toUpperCase() + word.slice(1) : "Kind"}</button>
              ))}
            </div>
          </div>
          {colorBy === "kind" ? (
            <ul className="parts">
              {kinds.map(({ kind, count }) => (
                <li key={kind} className="part" data-off={hidden.kinds.has(kind) || undefined}>
                  <div className="part-head">
                    <Tick on={!hidden.kinds.has(kind)} label={GROUP_LABEL[kind]} className={`g-${kind}`} onChange={() => onHidden({ ...hidden, kinds: flip(hidden.kinds, kind) })} />
                    <span className="part-name plain"><span className="part-title"><Mark group={kind} /> {GROUP_LABEL[kind]}</span></span>
                    <span className="row-note">{count.toLocaleString("en-US")}</span>
                  </div>
                </li>
              ))}
            </ul>
          ) : (
            <>
              <ul className="parts">
                {atlas.groups.map((g) => (
                  <GroupRow key={g.id} atlas={atlas} group={g} open={open} onOpen={toggle} off={hidden.groups.has(g.id)} focused={focused === g.id}
                    onToggle={() => onHidden({ ...hidden, groups: flip(hidden.groups, g.id) })} onFocus={() => onFocus(focused === g.id ? null : g.id)} />
                ))}
              </ul>
              {atlas.groups.some((g) => g.tone === 0) && <p className="quiet">The largest {atlas.groups.filter((g) => g.tone > 0).length} {word}s have their own colour. The rest share grey.</p>}
            </>
          )}
          {some && <button type="button" className="text-btn" onClick={() => onHidden({ groups: new Set(), kinds: new Set(), provenances: new Set() })}>Show everything</button>}
        </section>

        <section>
          <h3>Provenance layers</h3>
          <div className="prov-chips" role="group" aria-label="Filter links by provenance">
            {PROVENANCE_LAYERS.map((layer) => {
              const active = !hidden.provenances.has(layer);
              const count = provCounts.get(layer) ?? 0;
              return (
                <button
                  key={layer}
                  type="button"
                  className={`prov-chip prov-${layer}`}
                  aria-pressed={active}
                  onClick={() => onHidden({ ...hidden, provenances: flip(hidden.provenances, layer) })}
                >
                  <span>{PROVENANCE_LAYER_LABEL[layer]}</span>
                  {count > 0 && <span className="count">{count.toLocaleString("en-US")}</span>}
                </button>
              );
            })}
          </div>
        </section>

        <section>
          <h3>{colorBy === "group" ? "Shapes" : "Lines"}</h3>
          <div className="shapes">
            {colorBy === "group" && kinds.map(({ kind }) => <span key={kind}><Mark group={kind} /> {GROUP_LABEL[kind]}</span>)}
            <span><svg width="26" height="8" aria-hidden="true"><path d="M1 4h24" stroke="currentColor" strokeWidth="1.8" strokeDasharray="5 4" /></svg> Inferred link</span>
          </div>
        </section>
      </div>
    </aside>
  );
}

function Tick({ on, label, className, onChange }: { on: boolean; label: string; className: string; onChange: () => void }) {
  return (
    <label className={`tick ${className}`}>
      <input type="checkbox" checked={on} onChange={onChange} aria-label={`Show ${label}`} />
      <Icon name="check" size={12} />
    </label>
  );
}

function GroupRow({ atlas, group, open, onOpen, off, focused, onToggle, onFocus }: {
  atlas: Atlas; group: Group; open: ReadonlySet<string>; onOpen: (id: string) => void; off: boolean; focused: boolean; onToggle: () => void; onFocus: () => void;
}) {
  const { select } = useApp();
  const expanded = open.has(group.id);
  const name = shortName(group.name);
  return (
    <li className={`part p-${group.tone}`} data-off={off || undefined}>
      <div className="part-head" data-focused={focused || undefined}>
        <Tick on={!off} label={name} className="" onChange={onToggle} />
        <button type="button" className="part-name" aria-pressed={focused} title={`Light up ${group.name} on the map`} onClick={onFocus}>
          <span className="part-title">{name}</span>
          <span className="row-sub">{group.usedBy + group.uses === 0 ? "No links to others" : `Used by ${group.usedBy.toLocaleString("en-US")}, uses ${group.uses.toLocaleString("en-US")}`}</span>
        </button>
        <span className="row-note">{group.count.toLocaleString("en-US")}</span>
        <button type="button" className="icon-btn small" aria-expanded={expanded} aria-label={`${expanded ? "Hide" : "Show"} what is in ${name}`} onClick={() => onOpen(group.id)}><Icon name="chevron" size={16} /></button>
      </div>
      {expanded && (
        <ul className="inside">
          {group.sections.map((i) => {
            const s = atlas.sections[i];
            const key = `${group.id}/${s.id}`;
            const shown = open.has(key);
            return (
              <li key={key}>
                <button type="button" className="leaf" aria-expanded={shown} onClick={() => onOpen(key)}><Icon name="chevron" size={14} /> <span>{shortName(s.name)}</span> <span className="count">{s.count}</span></button>
                {shown && (
                  <ul className="inside">
                    {s.files.flatMap((f) => atlas.syms.slice(atlas.files[f].start, atlas.files[f].end)).sort((a, b) => b.height - a.height).map(({ node }) => (
                      <li key={node.id}><button type="button" className="leaf" onClick={() => select(node.id)}><span className="toned"><Mark group={node.group} size={9} /></span> <span>{node.name}</span></button></li>
                    ))}
                  </ul>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </li>
  );
}

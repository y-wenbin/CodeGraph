import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api, messageOf } from "../api";
import { kindLabel, suggestions, type ModelNode } from "../model";
import { plural, useApp, VIEWS, type View } from "../shell";
import { PICK } from "./bits";
import { Icon, Mark, type IconName } from "./Icon";

interface Item {
  key: string;
  section: string;
  title: string;
  sub: string;
  icon?: IconName;
  node?: ModelNode;
  run: (alt: boolean) => void;
}

const MAX_HITS = 12;

const RECENT = "cartographer.recent";
const readRecent = (): string[] => {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(RECENT) ?? "[]");
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
};
export const pushRecent = (id: string) => {
  try {
    localStorage.setItem(RECENT, JSON.stringify([id, ...readRecent().filter((r) => r !== id)].slice(0, 6)));
  } catch {
    // Private windows may refuse storage; recents are a convenience, not a feature.
  }
};

type Found = { query: string } & ({ shown: number; total: number } | { error: unknown });

/** What the rows of a finished search do not say. */
export function SearchNote({ found }: { found: Found }) {
  const text =
    "error" in found ? messageOf(found.error)
    : found.shown === 0 ? `No symbol matches “${found.query}”. Try part of its name, or the text on a button.`
    : found.total > MAX_HITS ? `Showing the best ${found.shown} of ${plural(found.total, "match", "matches")}. Type more to narrow them down.`
    : null;
  return text && <p className="quiet finder-none" role="status">{text}</p>;
}

/** `opens` is the view a chosen symbol opens in; without it, the search also offers views and actions. */
export function Finder({ opens, onClose, actions }: { opens: View | null; onClose: () => void; actions: Array<{ title: string; sub: string; icon: IconName; run: () => void }> }) {
  const { model, go, route } = useApp();
  const dialog = useRef<HTMLDialogElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const glow = useRef<HTMLSpanElement>(null);
  const [text, setText] = useState("");
  const [hits, setHits] = useState<ModelNode[]>([]);
  const [found, setFound] = useState<Found | null>(null);
  const [at, setAt] = useState(0);
  const query = text.trim();

  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  useEffect(() => {
    setAt(0);
    if (!query) {
      setHits([]);
      setFound(null);
      return;
    }
    let live = true;
    const t = setTimeout(() => {
      api.locate(query, MAX_HITS).then(
        (r) => {
          if (!live) return;
          const shown = r.hits.map((h) => model.byId.get(h.node_id)).filter((n): n is ModelNode => n !== undefined && n.kind !== "module");
          setHits(shown);
          setFound({ query, shown: shown.length, total: r.total });
        },
        (error: unknown) => {
          if (!live) return;
          setHits([]);
          setFound({ query, error });
        }
      );
    }, 70);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [query, model]);

  const items = useMemo(() => {
    const out: Item[] = [];
    const symbol = (section: string) => (n: ModelNode) =>
      out.push({
        key: `${section}${n.id}`, section, title: n.name, sub: n.file ? `${kindLabel(n.kind)} in ${n.file}` : kindLabel(n.kind), node: n,
        run: (alt) => go({ id: n.id, view: alt ? "impact" : opens ?? (["links", "flow", "impact"].includes(route.view) ? route.view : "map") }),
      });
    const match = (s: string) => s.toLowerCase().includes(query.toLowerCase());
    if (!query) {
      const recent = readRecent().map((id) => model.byId.get(id)).filter((n): n is ModelNode => n !== undefined);
      if (recent.length > 0) recent.slice(0, 5).forEach(symbol("Recent"));
      else suggestions(model, 5).forEach(symbol("Good places to start"));
    } else hits.forEach(symbol("Symbols"));
    if (opens) return out;
    for (const v of VIEWS) if (!query || match(v.name) || match(v.asks)) out.push({ key: v.id, section: "Go to", title: v.name, sub: v.asks, icon: v.icon, run: () => go({ view: v.id }) });
    for (const a of actions) if (!query || match(a.title)) out.push({ key: a.title, section: "Do", title: a.title, sub: a.sub, icon: a.icon, run: a.run });
    return out;
  }, [query, hits, model, actions, go, opens, route.view]);

  useLayoutEffect(() => {
    const el = list.current?.querySelector<HTMLElement>(`[data-i="${at}"]`);
    if (!glow.current) return;
    glow.current.style.opacity = el ? "1" : "0";
    if (!el) return;
    glow.current.style.transform = `translateY(${el.offsetTop}px)`;
    glow.current.style.height = `${el.offsetHeight}px`;
    el.scrollIntoView({ block: "nearest" });
  }, [at, items]);

  const run = (i: number, alt: boolean) => {
    const item = items[i];
    if (!item) return;
    dialog.current?.close();
    item.run(alt);
  };

  let section = "";
  return (
    <dialog ref={dialog} className="finder" aria-label="Find anything" onClose={onClose} onClick={(e) => e.target === dialog.current && dialog.current.close()}>
      <div className="finder-field">
        <Icon name="search" />
        <input
          autoFocus value={text} placeholder={(opens && PICK[opens]?.title) ?? "Find a symbol, button, ticket or view"} aria-label="Find" role="combobox" aria-expanded="true" aria-controls="finder-list" aria-activedescendant={`find-${at}`} spellCheck={false} autoComplete="off"
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") setAt((i) => Math.min(items.length - 1, i + 1));
            else if (e.key === "ArrowUp") setAt((i) => Math.max(0, i - 1));
            else if (e.key === "Enter" && !e.nativeEvent.isComposing) run(at, e.metaKey || e.ctrlKey);
            else return;
            e.preventDefault();
          }}
        />
        <kbd>Esc</kbd>
      </div>
      <div className="finder-list" id="finder-list" role="listbox" aria-label="Results" ref={list}>
        <span className="glow" ref={glow} aria-hidden="true" />
        {items.map((it, i) => {
          const head = it.section !== section ? it.section : null;
          section = it.section;
          return (
            <div key={it.key} role="presentation">
              {head && <h3 role="presentation">{head}</h3>}
              <div id={`find-${i}`} data-i={i} role="option" aria-selected={i === at} className="find-row" onPointerMove={() => i !== at && setAt(i)} onClick={(e) => run(i, e.metaKey || e.ctrlKey)}>
                {it.node ? <Mark group={it.node.group} size={13} /> : <Icon name={it.icon!} size={17} />}
                <span className="find-title">{it.title}</span>
                <span className="find-sub">{it.sub}</span>
              </div>
            </div>
          );
        })}
        {found?.query === query && <SearchNote found={found} />}
      </div>
      <footer><span><kbd>↵</kbd> Open</span><span><kbd>⌘ ↵</kbd> See its impact</span><span><kbd>↑</kbd><kbd>↓</kbd> Move</span></footer>
    </dialog>
  );
}

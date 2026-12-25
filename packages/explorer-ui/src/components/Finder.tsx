import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api } from "../api";
import { kindLabel, suggestions, type ModelNode } from "../model";
import { useApp, VIEWS } from "../shell";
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

const RECENT = "codegraph.recent";
export const readRecent = (): string[] => {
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

export function Finder({ onClose, actions }: { onClose: () => void; actions: Array<{ title: string; sub: string; icon: IconName; run: () => void }> }) {
  const { model, go, route } = useApp();
  const dialog = useRef<HTMLDialogElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const glow = useRef<HTMLSpanElement>(null);
  const [text, setText] = useState("");
  const [hits, setHits] = useState<ModelNode[]>([]);
  const [searched, setSearched] = useState("");
  const [at, setAt] = useState(0);
  const query = text.trim();

  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  useEffect(() => {
    setAt(0);
    if (!query) {
      setHits([]);
      setSearched("");
      return;
    }
    let live = true;
    const t = setTimeout(() => {
      api.locate(query, 12).then(
        (r) => {
          if (!live) return;
          setHits(r.map((h) => model.byId.get(h.node.id)).filter((n): n is ModelNode => n !== undefined && n.kind !== "module"));
          setSearched(query);
        },
        () => live && setSearched(query)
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
        run: (alt) => go({ id: n.id, view: alt ? "impact" : ["links", "flow", "impact"].includes(route.view) ? route.view : "map" }),
      });
    const match = (s: string) => s.toLowerCase().includes(query.toLowerCase());
    if (!query) {
      const recent = readRecent().map((id) => model.byId.get(id)).filter((n): n is ModelNode => n !== undefined);
      if (recent.length > 0) recent.slice(0, 5).forEach(symbol("Recent"));
      else suggestions(model, 5).forEach(symbol("Good places to start"));
    } else hits.forEach(symbol("Symbols"));
    for (const v of VIEWS) if (!query || match(v.name) || match(v.asks)) out.push({ key: v.id, section: "Go to", title: v.name, sub: v.asks, icon: v.icon, run: () => go({ view: v.id }) });
    for (const a of actions) if (!query || match(a.title)) out.push({ key: a.title, section: "Do", title: a.title, sub: a.sub, icon: a.icon, run: a.run });
    return out;
  }, [query, hits, model, actions, go, route.view]);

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
          autoFocus value={text} placeholder="Find a symbol, button, ticket or view" aria-label="Find" role="combobox" aria-expanded="true" aria-controls="finder-list" aria-activedescendant={`find-${at}`} spellCheck={false} autoComplete="off"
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
        {query && searched === query && hits.length === 0 && <p className="quiet finder-none">No symbol matches “{query}”. Try part of its name, or the text on a button.</p>}
      </div>
      <footer><span><kbd>↵</kbd> Open</span><span><kbd>⌘ ↵</kbd> See its impact</span><span><kbd>↑</kbd><kbd>↓</kbd> Move</span></footer>
    </dialog>
  );
}

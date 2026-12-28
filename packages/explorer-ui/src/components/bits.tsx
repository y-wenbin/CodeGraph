import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { HttpError, messageOf, ServerDown } from "../api";
import { unresolvedConclusion } from "../conclusions";
import { plural, useApp, type Load, type View } from "../shell";
import { groupOf, kindLabel, suggestions, type Group, type ModelNode } from "../model";
import { Icon, Mark, type IconName } from "./Icon";

interface RowNote {
  note?: ReactNode;
  noteTone?: "action" | "warn";
  /** Has a line of its own, because it can be as long as a name. */
  via?: string;
}

/** A row that opens something of the graph. */
export function Row({ group, title, sub, tip, note, noteTone, via, onClick }: RowNote & { group: Group; title: string; sub?: string; tip?: string; onClick: () => void }) {
  return (
    <button type="button" className="row" title={tip} onClick={onClick}>
      <Mark group={group} />
      <span className="row-main">
        <span className="row-title">{title}</span>
        {sub !== undefined && <span className="row-sub">{sub}</span>}
        {via !== undefined && <span className="row-via">via {via}</span>}
      </span>
      {note !== undefined && <span className={noteTone ? `row-note ${noteTone}` : "row-note"}>{note}</span>}
    </button>
  );
}

export function SymbolRow({ node, onClick, ...notes }: RowNote & { node: ModelNode; onClick?: () => void }) {
  const { select } = useApp();
  const at = node.file && `${node.file}:${node.line}`;
  return <Row group={node.group} title={node.name} sub={at || kindLabel(node.kind)} tip={at ? `${node.name} — ${at}` : node.name} onClick={onClick ?? (() => select(node.id))} {...notes} />;
}

/** Shows the first few rows and says exactly how many more there are. */
export function Rows<T>({ items, first = 6, render }: { items: T[]; first?: number; render: (item: T) => ReactNode }) {
  const [all, setAll] = useState(false);
  const shown = all ? items : items.slice(0, first);
  return (
    <>
      <div className="rows">{shown.map(render)}</div>
      {items.length > first && (
        <button type="button" className="text-btn" onClick={() => setAll(!all)}>
          {all ? "Show fewer" : `Show ${items.length - first} more`}
        </button>
      )}
    </>
  );
}

/** Tabs with one shared underline that slides and stretches between them. */
export function Tabs<T extends string>({ tabs, value, onChange, label }: {
  tabs: Array<{ id: T; name: string; count?: number }>;
  value: T;
  onChange: (id: T) => void;
  label: string;
}) {
  const bar = useRef<HTMLDivElement>(null);
  const line = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const el = bar.current?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (!el || !line.current) return;
    line.current.style.transform = `translateX(${el.offsetLeft}px) scaleX(${el.offsetWidth / 100})`;
  });
  return (
    <div
      className="tabs"
      role="tablist"
      aria-label={label}
      ref={bar}
      onKeyDown={(e) => {
        const step = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        if (!step) return;
        const at = tabs.findIndex((t) => t.id === value);
        const next = tabs[(at + step + tabs.length) % tabs.length];
        onChange(next.id);
        bar.current?.querySelector<HTMLElement>(`[data-tab="${next.id}"]`)?.focus();
      }}
    >
      {tabs.map((t) => (
        <button key={t.id} type="button" role="tab" data-tab={t.id} aria-selected={t.id === value} tabIndex={t.id === value ? 0 : -1} onClick={() => onChange(t.id)}>
          {t.name}
          {t.count ? <span className="count">{t.count}</span> : null}
        </button>
      ))}
      <span className="tab-line" ref={line} aria-hidden="true" />
    </div>
  );
}

/** A view's one-sentence answer, from `conclusions.ts`. Names arrive in backticks. */
export function Conclusion({ as: Tag = "p", text }: { as?: "h1" | "h2" | "p"; text: string }) {
  return <Tag className="conclusion">{text.split("`").map((part, i) => (i % 2 ? <strong key={i}>{part}</strong> : part))}</Tag>;
}

export function Empty({ icon, title, children }: { icon: IconName; title: string; children?: ReactNode }) {
  return (
    <div className="empty">
      <Icon name={icon} size={28} />
      <h2>{title}</h2>
      {children}
    </div>
  );
}

export function Command({ text }: { text: string }) {
  const { copy } = useApp();
  return (
    <div className="command">
      <code>{text}</code>
      <button type="button" className="icon-btn" aria-label="Copy command" onClick={() => copy(text, "Command")}>
        <Icon name="copy" size={16} />
      </button>
    </div>
  );
}

export const PICK: Partial<Record<View, { title: string; body: string }>> = {
  links: { title: "Choose a symbol to see its links", body: "You’ll see what it calls, what calls it, and the tables, routes and tests it touches." },
  flow: { title: "Choose where the flow starts", body: "Pick a button, a route or a function, and follow what runs, step by step." },
  impact: { title: "Choose what you plan to change", body: "You’ll see everything that depends on it, and which tests to run." },
};

/** Symbol views are never dead ends: with nothing selected they offer real starting points. */
export function PickSymbol({ view }: { view: View }) {
  const { model, go, find } = useApp();
  const pick = PICK[view]!;
  const list = suggestions(model);
  return (
    <div className="pick">
      <h2>{pick.title}</h2>
      <p>{pick.body}</p>
      <button type="button" className="btn primary" onClick={() => find(view)}>
        Find a symbol <kbd>⌘K</kbd>
      </button>
      {list.length > 0 && (
        <>
          <h3>Good places to start</h3>
          <div className="rows">
            {list.map((n) => (
              <SymbolRow key={n.id} node={n} note={plural(n.fanOut + n.fanIn, "link")} onClick={() => go({ id: n.id })} />
            ))}
          </div>
        </>
      )}
    </div>
  );
}

export function Problem({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  const isDown = error instanceof ServerDown;
  return (
    <Empty icon="warn" title={isDown ? "Can’t reach The Cartographer’s server" : "This view didn’t load"}>
      <p>{messageOf(error)}{isDown && " Start it in your repository, and this page loads again by itself."}</p>
      {isDown && <div className="command"><code>the-cartographer serve</code></div>}
      <button type="button" className="btn" onClick={onRetry}>Try again</button>
    </Empty>
  );
}

/** Why a view of one symbol has nothing to show, with the symbols that may be meant. */
export function NoSymbol({ failed: { error, retry } }: { failed: Extract<Load<unknown>, { state: "error" }> }) {
  const { go } = useApp();
  const unresolved = error instanceof HttpError ? error.unresolved : undefined;
  if (!unresolved) return <Problem error={error} onRetry={retry} />;
  const { candidates, candidates_total: total } = unresolved;
  return (
    <div className="pick">
      <h2>{unresolved.status === "ambiguous" ? "More than one symbol matches" : "This symbol isn’t in the graph"}</h2>
      <Conclusion text={unresolvedConclusion(unresolved)} />
      {candidates.length > 0 && (
        <>
          <h3>{total > candidates.length ? `The closest ${candidates.length} of ${total}` : "Did you mean"}</h3>
          <div className="rows">
            {candidates.map((c) => (
              <Row key={c.id} group={groupOf(c.kind)} title={c.name} sub={c.location} tip={c.id} onClick={() => go({ id: c.id })} />
            ))}
          </div>
        </>
      )}
    </div>
  );
}

export function Waiting({ what }: { what: string }) {
  // Most answers arrive in a few milliseconds; say nothing unless it is genuinely slow.
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const t = setTimeout(() => setSlow(true), 400);
    return () => clearTimeout(t);
  }, []);
  return <div className="waiting" role="status">{slow ? `Loading ${what}…` : ""}</div>;
}

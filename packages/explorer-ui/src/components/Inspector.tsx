import { useEffect, useId, useMemo, useRef, useState } from "react";
import { api } from "../api";
import { isInferred, kindLabel, provenanceLabel, verb, type ModelNode } from "../model";
import { plural, useApp, useLoad, VIEWS } from "../shell";
import type { AgentConcept, AgentLink, Annotation, NodeKnowledgeView, NodeProductContext, ProductRef } from "../types";
import { Rows, SymbolRow, Tabs } from "./bits";
import { Icon, Mark } from "./Icon";

type Tab = "about" | "code" | "notes" | "connect";

export function Inspector({ node, onClose }: { node: ModelNode; onClose: () => void }) {
  const { model, route, go, copy, revision } = useApp();
  const [tab, setTab] = useState<Tab>("about");
  const body = useRef<HTMLDivElement>(null);
  const detail = useLoad(`${node.id}@${revision}`, () => api.ego(node.id, 1));
  const ego = detail.state === "ready" && detail.data.center.id === node.id ? detail.data : null;
  const notes = ego?.annotations ?? [];
  const product = ego?.product_context ?? null;
  const knowledge = ego?.agent_knowledge ?? null;
  const knowledgeCount = (knowledge?.concepts.length ?? 0) + (knowledge?.links.length ?? 0);

  // Braces matter: newer browsers return a promise from scrollTo, and React would call it as a cleanup.
  useEffect(() => {
    body.current?.scrollTo(0, 0);
  }, [node.id, tab]);

  const relations = useMemo(() => {
    const groups = new Map<string, Array<{ node: ModelNode; provenance: string }>>();
    const add = (key: string, i: number, provenance: string) => {
      const list = groups.get(key) ?? [];
      if (!list.some((r) => r.node.index === i)) list.push({ node: model.nodes[i], provenance });
      groups.set(key, list);
    };
    for (const i of model.into[node.index]) {
      const e = model.edges[i];
      if (e.src !== node.index && e.kind !== "CONTAINS") add(verb(e.kind, "in"), e.src, e.provenance);
    }
    for (const i of model.out[node.index]) {
      const e = model.edges[i];
      if (e.dst !== node.index && e.kind !== "CONTAINS") add(verb(e.kind), e.dst, e.provenance);
    }
    return [...groups];
  }, [model, node]);

  const hasSource = node.file !== "" && !node.file.startsWith(".");
  const center = ego?.center;
  const summary = center?.docstring || "";

  return (
    <aside className="inspector" aria-label={`${node.name} details`}>
      <header>
        <div className="inspector-title">
          <Mark group={node.group} size={14} />
          <h2 title={node.name}>{node.name}</h2>
          <button type="button" className="icon-btn" aria-label="Close details" onClick={onClose}><Icon name="close" /></button>
        </div>
        <div className="inspector-meta">
          <span>{kindLabel(node.kind)}</span>
          {node.file && (
            <button type="button" className="text-btn" title={`Copy ${node.file}:${node.line}`} onClick={() => copy(`${node.file}:${node.line}`, "Location")}>
              {node.file}:{node.line}
            </button>
          )}
        </div>
        <div className="lens" role="group" aria-label="See this symbol in">
          {VIEWS.filter((v) => v.scope === "symbol" || v.id === "map").map((v) => (
            <button key={v.id} type="button" aria-current={route.view === v.id ? "page" : undefined} onClick={() => go({ view: v.id, id: node.id })} title={v.asks}>
              <Icon name={v.icon} size={16} /> {v.name}
            </button>
          ))}
        </div>
      </header>
      <Tabs
        label="Symbol details" value={tab} onChange={setTab}
        tabs={[
          { id: "about", name: "About" },
          ...(hasSource ? [{ id: "code" as const, name: "Code" }] : []),
          { id: "notes", name: "Notes", count: notes.length + knowledgeCount },
          { id: "connect", name: "Connect" },
        ]}
      />
      <div className="inspector-body" ref={body} key={`${node.id}/${tab}`} role="tabpanel">
        {tab === "about" && (
          <>
            {summary && <p>{summary}</p>}
            {center?.signature && <pre className="signature">{center.signature}</pre>}
            <dl className="facts">
              <div><dt>Depends on it</dt><dd>{node.fanIn}</dd></div>
              <div><dt>It depends on</dt><dd>{node.fanOut}</dd></div>
              <div><dt>Tests</dt><dd className={node.tests === 0 && node.group === "code" ? "warn" : ""}>{node.tests}</dd></div>
            </dl>
            {node.hub && <p className="callout">A shared utility that much of the code calls. Its links are left out of clustering so they don’t pull unrelated code together.</p>}
            {relations.map(([name, list]) => (
              <section key={name}>
                <h3>{name} <span className="count">{list.length}</span></h3>
                <Rows items={list} first={5} render={(r) => <SymbolRow key={r.node.id} node={r.node} note={isInferred(r.provenance) ? <span title={provenanceLabel(r.provenance)}>Inferred</span> : undefined} />} />
              </section>
            ))}
            {relations.length === 0 && <p className="quiet">No links to other symbols were found.</p>}
            <section>
              <h3>Hand this to your coding agent</h3>
              <p className="quiet">Copies a command that returns its callers, tests and notes in about 1,500 tokens.</p>
              <button type="button" className="btn small" onClick={() => copy(`codegraph context ${JSON.stringify(node.id)} --intent edit --budget 1500`, "Agent command")}><Icon name="copy" size={15} /> Copy agent command</button>
            </section>
          </>
        )}
        {tab === "code" && <Code node={node} end={center?.end_line} />}
        {tab === "notes" && <Notes node={node} notes={notes} knowledge={knowledge} />}
        {tab === "connect" && <Connect key={node.id} node={node} product={product} />}
      </div>
    </aside>
  );
}

function Code({ node, end }: { node: ModelNode; end?: number }) {
  const { revision, copy } = useApp();
  const last = end ?? node.line + node.loc - 1;
  const load = useLoad(`${node.file}@${node.line}@${last}@${revision}`, () => api.fileSlice(node.file, Math.max(1, node.line - 4), last + 6));
  if (load.state === "error") return <p className="quiet">Couldn’t open {node.file}. It may have moved since the last index.</p>;
  if (load.state === "loading") return null;
  const own = load.data.lines.filter((l) => l.num >= node.line && l.num <= last);
  return (
    <>
      <div className="code" tabIndex={0} role="region" aria-label={`Source of ${node.name}`}>
        {load.data.lines.map((l) => (
          <div key={l.num} className={l.num >= node.line && l.num <= last ? "own" : ""}><span>{l.num}</span><code>{l.text || " "}</code></div>
        ))}
      </div>
      <button type="button" className="btn small" onClick={() => copy(own.map((l) => l.text).join("\n"), "Code")}><Icon name="copy" size={15} /> Copy {plural(own.length, "line")}</button>
    </>
  );
}

const NOTE_KINDS = [
  { id: "note", name: "Note" },
  { id: "warning", name: "Warning" },
  { id: "adr", name: "Decision" },
];

function Notes({ node, notes, knowledge }: { node: ModelNode; notes: Annotation[]; knowledge: NodeKnowledgeView | null }) {
  const { toast } = useApp();
  const [text, setText] = useState("");
  const [kind, setKind] = useState("note");
  const [busy, setBusy] = useState(false);
  const [reviewingId, setReviewingId] = useState<string | null>(null);
  const field = useId();
  const concepts: AgentConcept[] = knowledge?.concepts ?? [];
  const links: AgentLink[] = knowledge?.links ?? [];

  const review = async (item_type: "concept" | "link", id: string, action: "approve" | "dismiss") => {
    setReviewingId(id);
    try {
      await api.reviewKnowledge({ item_type, id, action });
      toast(action === "approve" ? "Approved agent knowledge" : "Dismissed agent knowledge");
    } catch (err) {
      toast(`Review failed: ${err instanceof Error ? err.message : err}`, "bad");
    } finally {
      setReviewingId(null);
    }
  };

  return (
    <>
      {(concepts.length > 0 || links.length > 0) && (
        <section className="agent-section">
          <h3>Agent knowledge <span className="count">{concepts.length + links.length}</span></h3>
          {concepts.map((c) => (
            <article key={c.id} className={`note agent-card ${c.stale ? "stale" : c.approved ? "approved" : ""}`}>
              <div className="agent-card-head">
                <strong>{c.name}</strong>
                <span className={`chip ${c.stale ? "warn" : c.approved ? "good" : ""}`}>
                  {c.stale ? "Stale" : c.approved ? "Approved" : "Agent"}
                </span>
              </div>
              <p>{c.summary}</p>
              {c.rationale && <p className="quiet">{c.rationale}</p>}
              {c.stale && c.stale_reason && <p className="quiet warn">{c.stale_reason}</p>}
              <footer>{c.source_file}:{c.line} · <code>{c.verified_commit}</code></footer>
              <div className="card-actions">
                {!c.approved && (
                  <button type="button" className="btn small primary" disabled={reviewingId === c.id} onClick={() => review("concept", c.id, "approve")}>
                    Approve
                  </button>
                )}
                <button type="button" className="btn small" disabled={reviewingId === c.id} onClick={() => review("concept", c.id, "dismiss")}>
                  Dismiss
                </button>
              </div>
            </article>
          ))}
          {links.map((l) => (
            <article key={l.id} className={`note agent-card ${l.stale ? "stale" : l.approved ? "approved" : ""}`}>
              <div className="agent-card-head">
                <strong>{l.kind.toLowerCase().replace(/_/g, " ")}</strong>
                <span className={`chip ${l.stale ? "warn" : l.approved ? "good" : ""}`}>
                  {l.stale ? "Stale" : l.approved ? "Approved" : "Agent"}
                </span>
              </div>
              <p className="quiet mono">{l.src_id} → {l.dst_id}</p>
              {l.rationale && <p>{l.rationale}</p>}
              {l.stale && l.stale_reason && <p className="quiet warn">{l.stale_reason}</p>}
              <footer>{l.source_file}:{l.line} · <code>{l.verified_commit}</code></footer>
              <div className="card-actions">
                {!l.approved && (
                  <button type="button" className="btn small primary" disabled={reviewingId === l.id} onClick={() => review("link", l.id, "approve")}>
                    Approve
                  </button>
                )}
                <button type="button" className="btn small" disabled={reviewingId === l.id} onClick={() => review("link", l.id, "dismiss")}>
                  Dismiss
                </button>
              </div>
            </article>
          ))}
        </section>
      )}
      {notes.length === 0 && concepts.length === 0 && links.length === 0 && (
        <p className="quiet">No notes here yet. What should the next person, or their agent, know before touching this?</p>
      )}
      {notes.map((a) => (
        <article key={a.id} className={`note ${a.kind}`}>
          <h3>{NOTE_KINDS.find((k) => k.id === a.kind)?.name ?? a.kind}</h3>
          <p>{a.body}</p>
          <footer>{a.author === "human-ui" ? "Added in the explorer" : a.author}, {new Date(a.updated_at * 1000).toLocaleDateString(undefined, { dateStyle: "medium" })}</footer>
        </article>
      ))}
      <form
        className="form"
        onSubmit={async (e) => {
          e.preventDefault();
          if (!text.trim() || busy) return;
          setBusy(true);
          try {
            await api.addAnnotation({ target_id: node.id, body: text.trim(), kind, author: "human-ui" });
            setText("");
            toast("Note pinned");
          } catch (err) {
            toast(`Note not saved: ${err instanceof Error ? err.message : err}`, "bad");
          } finally {
            setBusy(false);
          }
        }}
      >
        <div className="choices" role="radiogroup" aria-label="Kind of note">
          {NOTE_KINDS.map((k) => <button key={k.id} type="button" role="radio" aria-checked={kind === k.id} onClick={() => setKind(k.id)}>{k.name}</button>)}
        </div>
        <label htmlFor={field}>Your note</label>
        <textarea id={field} rows={3} value={text} onChange={(e) => setText(e.target.value)} placeholder="Always check the idempotency key before inserting." />
        <button type="submit" className="btn primary" disabled={!text.trim() || busy}>Pin note</button>
        <p className="quiet">Saved to .codegraph/annotations.yaml. Commit it, and agents read it too.</p>
      </form>
    </>
  );
}

function Connect({ node, product }: { node: ModelNode; product: NodeProductContext | null }) {
  const { toast, model } = useApp();
  const [form, setForm] = useState({ feature: "", ticket: "", design: "" });
  const [busy, setBusy] = useState(false);
  const features = useMemo(() => model.nodes.filter((n) => n.kind === "feature").map((n) => n.name), [model]);
  const base = useId();
  const groups: Array<[string, ProductRef[] | undefined]> = [
    ["Features", product?.features], ["Designs", product?.prototypes], ["Tickets", product?.tickets], ["Flags", product?.feature_flags],
  ];
  const any = groups.some(([, l]) => l && l.length > 0);
  const input = (key: keyof typeof form, label: string, hint: string, extra: React.InputHTMLAttributes<HTMLInputElement> = {}) => (
    <>
      <label htmlFor={base + key}>{label}</label>
      <input id={base + key} value={form[key]} placeholder={hint} onChange={(e) => setForm({ ...form, [key]: e.target.value })} {...extra} />
    </>
  );
  return (
    <>
      {!any && <p className="quiet">Not connected to a feature, design or ticket yet.</p>}
      {groups.map(([name, list]) => list && list.length > 0 && (
        <section key={name}>
          <h3>{name}</h3>
          <div className="rows">
            {list.map((p) => {
              const known = model.byId.get(p.id);
              return (
                <div key={p.id} className="row-pair">
                  {known ? <SymbolRow node={known} note={p.status} /> : <div className="row static"><span className="row-title">{p.name}</span></div>}
                  {p.url?.startsWith("https://") && (
                    <a className="icon-btn" href={p.url} target="_blank" rel="noreferrer" aria-label={`Open ${p.name} in a new tab`}><Icon name="external" size={15} /></a>
                  )}
                </div>
              );
            })}
          </div>
        </section>
      ))}
      <form
        className="form"
        onSubmit={async (e) => {
          e.preventDefault();
          const name = form.feature.trim();
          if (!name || busy) return;
          setBusy(true);
          try {
            const slug = name.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-|-$/g, "");
            await api.linkProduct({ feature_id: slug || "feature", feature_name: name, symbol: node.id, ticket_id: form.ticket.trim() || undefined, design_url: form.design.trim() || undefined });
            setForm({ feature: "", ticket: "", design: "" });
            toast(`Connected to ${name}`);
          } catch (err) {
            toast(`Not connected: ${err instanceof Error ? err.message : err}`, "bad");
          } finally {
            setBusy(false);
          }
        }}
      >
        <h3>Connect {node.name}</h3>
        {input("feature", "Feature", "Express checkout", { list: `${base}list`, required: true })}
        <datalist id={`${base}list`}>{features.map((f) => <option key={f} value={f} />)}</datalist>
        {input("ticket", "Ticket, if there is one", "ENG-142")}
        {input("design", "Design link, if there is one", "https://figma.com/design/…", { type: "url" })}
        <button type="submit" className="btn primary" disabled={!form.feature.trim() || busy}>Connect</button>
        <p className="quiet">Saved to .codegraph/product.yaml.</p>
      </form>
    </>
  );
}

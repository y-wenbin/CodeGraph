import { useState } from "react";
import { api, HttpError } from "../api";
import { Command, Conclusion, Empty, Problem, Row, Rows, Waiting } from "../components/bits";
import { Icon } from "../components/Icon";
import { changesConclusion } from "../conclusions";
import { isInferred, verb } from "../model";
import { plural, useApp, useLoad } from "../shell";

/** Everything this repository can be compared with. */
export function useBases() {
  const { revision } = useApp();
  return useLoad(`bases@${revision}`, async () => {
    const [snaps, git] = await Promise.all([api.snapshots(), api.gitRefs()]);
    return { snapshots: snaps.snapshots, gitRefs: git.refs };
  });
}

export function ChangesView() {
  const { revision, model, route, go, showOverlay, select } = useApp();
  const [customRef, setCustomRef] = useState("");
  const meta = useBases();

  const snaps = meta.state === "ready" ? meta.data.snapshots : [];
  const gitRefs = meta.state === "ready" ? meta.data.gitRefs : [];
  const chosen = route.base ?? (snaps[0] ? `snapshot:${snaps[0].name}` : gitRefs[0] ? `git:${gitRefs[0].name}` : null);
  const fromGit = chosen?.startsWith("git:") ?? false;
  const base = chosen?.slice(chosen.indexOf(":") + 1) ?? "";

  const diff = useLoad(
    chosen && `${chosen}@${revision}`,
    // The previous answer stays on screen while the next loads, so it keeps the name it was compared with.
    async () => ({ comparedWith: base, ...(await (fromGit ? api.gitDiff(base) : api.diff(base))) })
  );

  if (meta.state === "error") return <Problem error={meta.error} onRetry={meta.retry} />;
  if (meta.state === "loading") return <Waiting what="snapshots and git refs" />;
  if (!chosen) {
    return (
      <Empty icon="changes" title="Save a snapshot or commit to compare against">
        <p>Take a snapshot or work inside a git repository with history. This view then shows every link added or removed, cycle deltas, and impacted tests.</p>
        <Command text="the-cartographer snapshot baseline" />
      </Empty>
    );
  }
  // An address can name a branch or snapshot that is gone; trying again falls back to the default.
  if (diff.state === "error") {
    return <Problem error={diff.error} onRetry={route.base && diff.error instanceof HttpError ? () => go({ base: null }) : diff.retry} />;
  }
  if (diff.state === "loading") return <Waiting what="changes" />;
  const useful = (e: { kind: string }) => e.kind !== "CONTAINS";
  const added = diff.data.diff.added_edges.filter(useful);
  const removed = diff.data.diff.removed_edges.filter(useful);
  const cycles = diff.data.circular_dependencies.length;
  const wt = diff.data.walkthrough;
  const gone = removed.filter((e) => !model.byId.has(e.src_id) || !model.byId.has(e.dst_id)).length;
  const overlayCaption = `Since ${diff.data.comparedWith}: ${added.length} added, ${removed.length - gone} removed${gone > 0 ? `. ${gone} more ended at deleted symbols` : ""}`;
  /** What was removed is in no view. */
  const open = (id: string) => model.byId.has(id) && select(id);
  const label = (id: string) => model.byId.get(id)?.name ?? id.split("::").pop() ?? id;
  const conclusion = changesConclusion({
    base: diff.data.comparedWith, files: wt?.changed_files.length, added, removed, moduleOf: (id) => model.byId.get(id)?.module ?? null, gaps: wt,
  });
  const lines = (edges: typeof added, sign: "added" | "removed") => (
    <section className="card">
      <h3>{plural(edges.length, `link ${sign}`, `links ${sign}`)}</h3>
      {edges.length === 0 && <p>None.</p>}
      <Rows
        items={edges} first={12}
        render={(e) => (
          <button key={`${e.src_id}|${e.dst_id}|${e.kind}`} type="button" className={`row ${sign}`} onClick={() => open(e.src_id)}>
            <span className="sign" aria-hidden="true">{sign === "added" ? "+" : "−"}</span>
            <span className="row-main"><span className="row-title">{label(e.src_id)} <em>{verb(e.kind).toLowerCase()}</em> {label(e.dst_id)}</span></span>
            {isInferred(e.provenance) && <span className="row-note">Inferred</span>}
          </button>
        )}
      />
    </section>
  );
  return (
    <div className="page">
      <header>
        <Conclusion as="h1" text={conclusion} />
        <div className="header-tools">
          <label>
            Compared with
            <select value={chosen} onChange={(e) => go({ base: e.target.value })}>
              {snaps.length > 0 && (
                <optgroup label="Saved snapshots">
                  {snaps.map((s) => (
                    <option key={`snapshot:${s.name}`} value={`snapshot:${s.name}`}>
                      {s.name}{s.git_head ? ` (${s.git_head.slice(0, 7)})` : ""}
                    </option>
                  ))}
                </optgroup>
              )}
              {gitRefs.length > 0 && (
                <optgroup label="Git refs">
                  {gitRefs.map((r) => (
                    <option key={`git:${r.name}`} value={`git:${r.name}`}>
                      {r.label}
                    </option>
                  ))}
                </optgroup>
              )}
              {fromGit && !gitRefs.some((r) => r.name === base) && (
                <option value={chosen}>Git ref: {base}</option>
              )}
            </select>
          </label>
          <form
            className="ref-form"
            onSubmit={(e) => {
              e.preventDefault();
              const trimmed = customRef.trim();
              if (trimmed) {
                go({ base: `git:${trimmed}` });
                setCustomRef("");
              }
            }}
          >
            <input
              type="text"
              value={customRef}
              onChange={(e) => setCustomRef(e.target.value)}
              placeholder="Git ref (e.g. main, HEAD~2)"
              aria-label="Compare against custom git ref"
            />
            <button type="submit" className="btn small" disabled={!customRef.trim()}>Diff ref</button>
          </form>
          {added.length + removed.length > 0 && (
            <button type="button" className="btn primary" onClick={() => showOverlay({ added: added.map((e) => [e.src_id, e.dst_id]), removed: removed.map((e) => [e.src_id, e.dst_id]) }, overlayCaption)}>Show on the map</button>
          )}
        </div>
      </header>
      <p className={cycles > 0 ? "verdict warn" : "verdict good"}>
        <Icon name={cycles > 0 ? "warn" : "check"} size={16} />
        {wt && (wt.new_cycles.length > 0 || wt.resolved_cycles.length > 0)
          ? `Cycle delta: +${wt.new_cycles.length} new, −${wt.resolved_cycles.length} resolved (${plural(cycles, "cycle")} total).`
          : cycles > 0
            ? `${plural(cycles, "import cycle")} in the current code. Health shows where.`
            : "No import cycles in the current code."}
      </p>
      <div className="cards">
        {lines(added, "added")}
        {lines(removed, "removed")}
        {wt && wt.tests_to_run.length > 0 && (
          <section className="card">
            <h3>Recommended tests to run ({wt.tests_to_run.length})</h3>
            <Rows
              items={wt.tests_to_run}
              first={10}
              render={(t) => <Row key={t.node_id} group="test" title={t.name} sub={t.location} onClick={() => open(t.node_id)} />}
            />
          </section>
        )}
        {wt && (wt.affected_features.length > 0 || wt.affected_ui_elements.length > 0 || wt.affected_prototypes.length > 0 || wt.related_tickets.length > 0) && (
          <section className="card">
            <h3>Impacted product, UI &amp; tickets</h3>
            <Rows
              items={[
                ...wt.affected_features.map((f) => ({ id: f.id, label: `Feature: ${f.name}`, group: "product" as const })),
                ...wt.affected_ui_elements.map((u) => ({ id: u.id, label: `UI: ${u.name}`, group: "interface" as const })),
                ...wt.affected_prototypes.map((p) => ({ id: p.id, label: `Prototype: ${p.name}`, group: "interface" as const })),
                ...wt.related_tickets.map((t) => ({ id: t.id, label: `Ticket: ${t.name}`, group: "product" as const })),
              ]}
              first={12}
              render={(item) => <Row key={item.id} group={item.group} title={item.label} onClick={() => open(item.id)} />}
            />
          </section>
        )}
      </div>
    </div>
  );
}

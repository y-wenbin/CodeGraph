import { useEffect, useRef, useState } from "react";
import { Owl } from "../brand/Owl";
import { plural } from "../shell";
import type { ReposResponse, StatsResponse } from "../types";
import { Icon } from "./Icon";

/** A menu that a press outside of it, or Escape, closes. */
function useMenu() {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !root.current?.contains(e.target as Node)) setOpen(false);
      if (e instanceof KeyboardEvent && e.key === "Escape") e.stopPropagation();
    };
    addEventListener("pointerdown", away);
    addEventListener("keydown", away, { capture: true });
    return () => {
      removeEventListener("pointerdown", away);
      removeEventListener("keydown", away, { capture: true });
    };
  }, [open]);
  return { open, setOpen, root };
}

export function ExportMenu({ onExportPng, onExportHtml }: { onExportPng: () => void; onExportHtml: () => void }) {
  const { open, setOpen, root } = useMenu();
  return (
    <div className="repo" ref={root}>
      <button type="button" className="btn small" aria-expanded={open} onClick={() => setOpen(!open)}>
        Export <Icon name="chevron" size={14} />
      </button>
      <div className="menu menu-right" data-open={open || undefined} inert={!open}>
        <button type="button" className="row" onClick={() => { setOpen(false); onExportHtml(); }}>
          <Icon name="external" size={15} />
          <span className="row-main"><span className="row-title">Offline HTML</span><span className="row-sub">Self-contained single-file viewer</span></span>
        </button>
        <button type="button" className="row" onClick={() => { setOpen(false); onExportPng(); }}>
          <Icon name="map" size={15} />
          <span className="row-main"><span className="row-title">Map PNG</span><span className="row-sub">High-DPI image of current map</span></span>
        </button>
      </div>
    </div>
  );
}

export function RepoMenu({ repos, stats, onReindex, onSwitchRepo }: { repos: ReposResponse | null; stats: StatsResponse | null; onReindex: () => void; onSwitchRepo: (repoId: string, repoName: string) => void }) {
  const { open, setOpen, root } = useMenu();
  const others = repos?.repos.filter((r) => r.repo_id !== repos.active_repo_id) ?? [];
  return (
    <div className="repo" ref={root}>
      <button type="button" className="repo-btn" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Owl size={40} />
        {stats ? <span>{stats.repo}</span> : <span className="wordmark"><span>The</span> Cartographer</span>} <Icon name="chevron" size={16} />
      </button>
      <div className="menu" data-open={open || undefined} inert={!open}>
        {stats && (
          <div className="menu-head">
            <strong>{stats.repo}</strong>
            <span>{plural(stats.stats.files, "file")}, {plural(stats.stats.nodes, "symbol")}, {plural(stats.stats.edges, "link")}</span>
          </div>
        )}
        <button type="button" className="row" onClick={() => { setOpen(false); onReindex(); }}><Icon name="refresh" size={16} /><span className="row-title">Update the index</span></button>
        {others.length > 0 && (
          <>
            <h3>Switch repository</h3>
            <p className="quiet">Opens in place without restarting the server.</p>
            {others.slice(0, 8).map((r) => (
              <button key={r.repo_id} type="button" className="row" title={r.repo_root}
                onClick={() => { setOpen(false); onSwitchRepo(r.repo_id, r.repo_name); }}>
                <span className="row-main"><span className="row-title">{r.repo_name}</span><span className="row-sub">{r.repo_root}</span></span>
              </button>
            ))}
          </>
        )}
      </div>
    </div>
  );
}

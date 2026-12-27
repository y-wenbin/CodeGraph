import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api, getActiveRepo, HttpError, setActiveRepo } from "./api";
import { Empty, Problem } from "./components/bits";
import { Finder, pushRecent } from "./components/Finder";
import { Owl } from "./brand/Owl";
import { Icon } from "./components/Icon";
import { Inspector } from "./components/Inspector";
import { buildModel, type Model } from "./model";
import { plural, Shell, useMedia, useRoute, VIEWS, WIDE, type AppContext, type View } from "./shell";
import type { CapabilityProfile, ReposResponse, StatsResponse } from "./types";
import { MapView, type MapFocus } from "./views/MapView";
import { ChangesView, DataView, HealthView, ProductView } from "./views/RepoViews";
import { FlowView, ImpactView, LinksView } from "./views/SymbolViews";

type Theme = "system" | "light" | "dark";
interface Toast { id: number; text: string; tone: "good" | "bad" }

const PANEL = 392;

export const App: React.FC = () => {
  const [route, go] = useRoute();
  const [model, setModel] = useState<Model | null>(null);
  const [stats, setStats] = useState<StatsResponse | null>(null);
  const [caps, setCaps] = useState<CapabilityProfile | null>(null);
  const [repos, setRepos] = useState<ReposResponse | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [live, setLive] = useState<"connecting" | "live" | "lost">("connecting");
  const [revision, setRevision] = useState(0);
  const [finding, setFinding] = useState(false);
  const [helping, setHelping] = useState(false);
  const [focus, setFocus] = useState<MapFocus | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [theme, setTheme] = useState<Theme>(() => (localStorage.getItem("codegraph.theme") as Theme | null) ?? "system");
  const systemDark = useMedia("(prefers-color-scheme: dark)");
  const wide = useMedia(WIDE);
  const dark = theme === "system" ? systemDark : theme === "dark";
  const nextToast = useRef(1);

  // A layout effect, so the colours are in place before the map's own effect reads them.
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    localStorage.setItem("codegraph.theme", theme);
  }, [dark, theme]);

  const toast = useCallback((text: string, tone: "good" | "bad" = "good") => {
    setToasts((t) => [...t.slice(-2), { id: nextToast.current++, text, tone }]);
  }, []);

  const refresh = useCallback(async () => {
    const load = () => Promise.all([api.graph(), api.stats(), api.capabilities(), api.repos()]);
    try {
      const [g, s, c, r] = await load().catch((e: unknown) => {
        // A bookmarked or open project can be deleted; the server's own project is still there.
        if (!getActiveRepo() || !(e instanceof HttpError) || e.status !== 404) throw e;
        setActiveRepo(null);
        const url = new URL(window.location.href);
        url.searchParams.delete("repo");
        window.history.replaceState(null, "", url);
        toast("That project is no longer indexed", "bad");
        return load();
      });
      setModel(buildModel(g));
      setStats(s);
      setCaps(c);
      setRepos(r);
      setFailed(null);
      setRevision((n) => n + 1);
    } catch (e) {
      setFailed(e instanceof Error ? e.message : String(e));
    }
  }, [toast]);

  useEffect(() => {
    void refresh();
    const events = new EventSource("/api/events");
    let dropped = false;
    events.addEventListener("connected", () => {
      setLive("live");
      // Anything may have changed while the server was away.
      if (dropped) void refresh();
      dropped = false;
    });
    events.addEventListener("reindex", () => void refresh());
    events.onerror = () => {
      dropped = true;
      setLive("lost");
    };
    return () => events.close();
  }, [refresh]);

  const reindex = useCallback(async (): Promise<void> => {
    try {
      await api.reindex();
      toast("Index is up to date");
    } catch (e) {
      toast(`Indexing failed: ${e instanceof Error ? e.message : e}`, "bad");
    }
  }, [toast]);

  const switchRepo = useCallback((repoId: string, repoName: string) => {
    setActiveRepo(repoId);
    const url = new URL(window.location.href);
    url.searchParams.set("repo", repoId);
    window.history.replaceState(null, "", url.toString());
    setFocus(null);
    go({ view: "map", id: null });
    void refresh().then(() => toast(`Switched to ${repoName}`));
  }, [go, refresh, toast]);

  const exportPng = useCallback(() => {
    const cv = document.querySelector<HTMLCanvasElement>(".chart canvas");
    if (!cv) {
      toast("Switch to Map view to export PNG", "bad");
      return;
    }
    const a = document.createElement("a");
    a.href = cv.toDataURL("image/png");
    a.download = `${stats?.repo ?? "codegraph"}-map.png`;
    a.click();
    toast("PNG downloaded");
  }, [stats, toast]);

  const exportHtml = useCallback(() => {
    const a = document.createElement("a");
    a.href = api.exportHtmlUrl();
    a.download = `${stats?.repo ?? "codegraph"}-codegraph.html`;
    a.click();
    toast("Offline HTML exported");
  }, [stats, toast]);

  const select = useCallback((id: string | null) => {
    if (id) pushRecent(id);
    go({ id });
  }, [go]);

  useEffect(() => {
    const open = () => setFinding(true);
    const key = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setFinding((v) => !v);
        return;
      }
      const typing = e.target instanceof HTMLElement && e.target.closest("input, textarea, select, [contenteditable]");
      if (typing || e.metaKey || e.ctrlKey || e.altKey || document.querySelector("dialog[open]")) return;
      if (e.key === "/") {
        e.preventDefault();
        setFinding(true);
      } else if (e.key === "?") setHelping(true);
      else if (e.key === "Escape") go({ id: null });
      else if (/^[1-8]$/.test(e.key)) go({ view: VIEWS[Number(e.key) - 1].id });
    };
    addEventListener("keydown", key);
    addEventListener("codegraph:find", open);
    return () => {
      removeEventListener("keydown", key);
      removeEventListener("codegraph:find", open);
    };
  }, [go]);

  const selected = route.id && model ? model.byId.get(route.id) : undefined;
  // Impact has its own side panel about the same symbol; two would leave no room for the rings.
  const inspecting = selected && route.view !== "impact" ? selected : undefined;
  const inset = inspecting && wide ? PANEL : 0;
  const sheet = inspecting && !wide ? 0.54 : 0;

  useEffect(() => {
    const view = VIEWS.find((v) => v.id === route.view)!;
    document.title = `${selected ? `${selected.name}, ` : ""}${view.name} | CodeGraph Explorer`;
  }, [route.view, selected]);

  const context = useMemo<AppContext | null>(() => model && {
    model, caps, route, revision, inset, sheet, go, select, toast,
    copy: (text, what) => {
      navigator.clipboard.writeText(text).then(() => toast(`${what} copied`), () => toast("Your browser blocked copying", "bad"));
    },
    spotlight: (ids, caption) => {
      setFocus({ ids: new Set(ids), overlay: null, caption });
      go({ view: "map", id: null });
    },
    showOverlay: (overlay, caption) => {
      setFocus({ ids: null, overlay, caption });
      go({ view: "map", id: null });
    },
  }, [model, caps, route, revision, inset, sheet, go, select, toast]);

  const actions = useMemo(() => [
    { title: "Update the index", sub: "Read the files again now", icon: "refresh" as const, run: (): void => void reindex() },
    { title: "Export offline HTML", sub: "Download a self-contained single-file viewer", icon: "external" as const, run: exportHtml },
    { title: "Export map as PNG", sub: "Save the current map canvas as an image", icon: "map" as const, run: exportPng },
    { title: dark ? "Use the light theme" : "Use the dark theme", sub: "Change how everything looks", icon: dark ? ("sun" as const) : ("moon" as const), run: () => setTheme(dark ? "light" : "dark") },
    { title: "Keyboard shortcuts", sub: "See every key", icon: "help" as const, run: () => setHelping(true) },
  ], [dark, exportHtml, exportPng, reindex]);

  return (
    <Shell.Provider value={context}>
      <div className="app">
        <header className="topbar">
          <RepoMenu repos={repos} stats={stats} onReindex={() => void reindex()} onSwitchRepo={switchRepo} />
          <button type="button" className="find" onClick={() => setFinding(true)}>
            <Icon name="search" size={16} /> <span>Find anything</span> <kbd>⌘K</kbd>
          </button>
          <div className="topbar-end">
            <span className={`status ${live}`} role="status" title={live === "live" ? "Edits to your files appear here as you save them" : "Waiting for the CodeGraph server"}>
              {live === "live" ? "Live" : live === "lost" ? "Reconnecting" : "Connecting"}
            </span>
            <ExportMenu onExportPng={exportPng} onExportHtml={exportHtml} />
            <button type="button" className="icon-btn" aria-label="Keyboard shortcuts" onClick={() => setHelping(true)}><Icon name="help" /></button>
            <button type="button" className="icon-btn" aria-label={dark ? "Use the light theme" : "Use the dark theme"} onClick={() => setTheme(dark ? "light" : "dark")}><Icon name={dark ? "sun" : "moon"} /></button>
          </div>
        </header>
        <Rail view={route.view} onGo={(view) => go({ view })} selected={selected?.name} />
        <main className="stage" style={{ "--inset": `${inset}px` } as React.CSSProperties}>
          {failed && !model ? (
            <Empty icon="warn" title="Can’t reach the CodeGraph server">
              <p>Start it in your repository, then try again.</p>
              <div className="command"><code>codegraph serve</code></div>
              <button type="button" className="btn primary" onClick={() => void refresh()}>Try again</button>
            </Empty>
          ) : !model || !context ? (
            <div className="surveying" role="status"><Owl size={260} waking /><span className="sr-only">Loading the graph</span></div>
          ) : (
            <>
              <Guard resetKey={`${route.view}/${route.id}/${revision}`}>
              <div className="view" key={route.view}>
                {route.view === "map" && <MapView focus={focus} onClearFocus={() => setFocus(null)} theme={dark ? "dark" : "light"} />}
                {route.view === "data" && <DataView />}
                {route.view === "product" && <ProductView />}
                {route.view === "health" && <HealthView />}
                {route.view === "changes" && <ChangesView />}
                {route.view === "links" && <LinksView />}
                {route.view === "flow" && <FlowView />}
                {route.view === "impact" && <ImpactView />}
              </div>
              </Guard>
              {inspecting && <Inspector node={inspecting} onClose={() => select(null)} />}
              {route.id && !selected && (
                <div className="focus-bar" role="status">
                  <span>That symbol is no longer in the code.</span>
                  <button type="button" className="btn small" onClick={() => select(null)}>Clear</button>
                </div>
              )}
            </>
          )}
        </main>
        {finding && context && <Finder onClose={() => setFinding(false)} actions={actions} />}
        {helping && <Help onClose={() => setHelping(false)} />}
        <div className="toasts" role="log" aria-live="polite">
          {toasts.map((t) => <ToastCard key={t.id} toast={t} onDone={() => setToasts((all) => all.filter((x) => x.id !== t.id))} />)}
        </div>
      </div>
    </Shell.Provider>
  );
};

/** One broken view must not take the rest of the explorer with it. Moving anywhere else resets it. */
class Guard extends React.Component<{ resetKey: string; children: React.ReactNode }, { key: string; error: Error | null }> {
  state = { key: this.props.resetKey, error: null as Error | null };
  static getDerivedStateFromError(error: Error) {
    return { error };
  }
  static getDerivedStateFromProps(props: { resetKey: string }, state: { key: string; error: Error | null }) {
    return props.resetKey === state.key ? null : { key: props.resetKey, error: null };
  }
  render() {
    return this.state.error ? <Problem message={this.state.error.message} onRetry={() => this.setState({ error: null })} /> : this.props.children;
  }
}

function Rail({ view, onGo, selected }: { view: View; onGo: (v: View) => void; selected?: string }) {
  const item = (v: (typeof VIEWS)[number]) => (
    <button key={v.id} type="button" aria-current={view === v.id ? "page" : undefined} onClick={() => onGo(v.id)} title={v.asks}>
      <Icon name={v.icon} size={19} /> <span>{v.name}</span>
    </button>
  );
  const at = VIEWS.findIndex((v) => v.id === view);
  return (
    <nav className="rail" aria-label="Views" style={{ "--at": at, "--group": VIEWS[at].scope === "symbol" ? 1 : 0 } as React.CSSProperties}>
      <span className="rail-mark" aria-hidden="true" />
      {VIEWS.filter((v) => v.scope === "repo").map(item)}
      <h2 title={selected}>{selected ?? "One symbol"}</h2>
      {VIEWS.filter((v) => v.scope === "symbol").map(item)}
    </nav>
  );
}

function ExportMenu({ onExportPng, onExportHtml }: { onExportPng: () => void; onExportHtml: () => void }) {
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

function RepoMenu({ repos, stats, onReindex, onSwitchRepo }: { repos: ReposResponse | null; stats: StatsResponse | null; onReindex: () => void; onSwitchRepo: (repoId: string, repoName: string) => void }) {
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
  const others = repos?.repos.filter((r) => r.repo_id !== repos.active_repo_id) ?? [];
  return (
    <div className="repo" ref={root}>
      <button type="button" className="repo-btn" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Owl size={40} />
        <span>{stats?.repo ?? "CodeGraph"}</span> <Icon name="chevron" size={16} />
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

const KEYS: Array<[string[], string]> = [
  [["⌘", "K"], "Find anything"],
  [["1", "–", "8"], "Switch view"],
  [["←", "↑", "↓", "→"], "Move between symbols on the map"],
  [["R", "W", "T"], "Show the map as a ring, web or tree"],
  [["+", "−"], "Zoom"],
  [["0"], "See the whole map"],
  [["Esc"], "Clear the selection"],
  [["Drag"], "Pan, turn the tree, or pull a symbol to feel what it’s tied to"],
  [["Scroll"], "Zoom toward the pointer"],
];

function Help({ onClose }: { onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    ref.current?.showModal();
  }, []);
  return (
    <dialog ref={ref} className="help" aria-labelledby="help-title" onClose={onClose} onClick={(e) => e.target === ref.current && ref.current.close()}>
      <header><h2 id="help-title">Keyboard and pointer</h2><button type="button" className="icon-btn" aria-label="Close" onClick={() => ref.current?.close()}><Icon name="close" /></button></header>
      <dl>{KEYS.map(([keys, what]) => <div key={what}><dt>{keys.map((k) => (k === "–" ? " to " : <kbd key={k}>{k}</kbd>))}</dt><dd>{what}</dd></div>)}</dl>
    </dialog>
  );
}

/** Leaves after 3.2 seconds, unless someone is reading or has focused it. */
function ToastCard({ toast, onDone }: { toast: Toast; onDone: () => void }) {
  const [held, setHeld] = useState(false);
  const done = useRef(onDone);
  done.current = onDone;
  useEffect(() => {
    if (held) return;
    const t = setTimeout(() => done.current(), toast.tone === "bad" ? 6400 : 3200);
    return () => clearTimeout(t);
  }, [held, toast.tone]);
  return (
    <div className={`toast ${toast.tone}`} onPointerEnter={() => setHeld(true)} onPointerLeave={() => setHeld(false)} onFocus={() => setHeld(true)} onBlur={() => setHeld(false)}>
      <Icon name={toast.tone === "good" ? "check" : "warn"} size={16} /> {toast.text}
      <button type="button" className="icon-btn" aria-label="Dismiss" onClick={onDone}><Icon name="close" size={14} /></button>
    </div>
  );
}



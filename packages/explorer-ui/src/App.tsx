import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api, getActiveRepo, HttpError, messageOf, setActiveRepo } from "./api";
import { Problem } from "./components/bits";
import { Finder, pushRecent } from "./components/Finder";
import { Owl } from "./brand/Owl";
import { Icon } from "./components/Icon";
import { Inspector } from "./components/Inspector";
import { ExportMenu, RepoMenu } from "./components/Menus";
import { buildModel, type Model } from "./model";
import { followServer, Shell, useMedia, useRoute, VIEWS, WIDE, type AppContext, type View } from "./shell";
import type { CapabilityProfile, ReposResponse, StatsResponse } from "./types";
import { ChangesView } from "./views/ChangesView";
import { DataView } from "./views/DataView";
import { FlowView } from "./views/FlowView";
import { HealthView } from "./views/HealthView";
import { ImpactView } from "./views/ImpactView";
import { LinksView } from "./views/LinksView";
import { MapView, type MapFocus } from "./views/MapView";
import { ProductView } from "./views/ProductView";
import { StartView } from "./views/StartView";

type Theme = "system" | "light" | "dark";
interface Toast { id: number; text: string; tone: "good" | "bad" }

const PANEL = 392;

function download(href: string, name: string): void {
  const a = document.createElement("a");
  a.href = href;
  a.download = name;
  a.click();
}

export const App: React.FC = () => {
  const [route, go] = useRoute();
  const [model, setModel] = useState<Model | null>(null);
  const [stats, setStats] = useState<StatsResponse | null>(null);
  const [caps, setCaps] = useState<CapabilityProfile | null>(null);
  const [repos, setRepos] = useState<ReposResponse | null>(null);
  const [failed, setFailed] = useState<unknown>(null);
  const [live, setLive] = useState<"connecting" | "live" | "lost">("connecting");
  const [revision, setRevision] = useState(0);
  const [finding, setFinding] = useState<View | "any" | null>(null);
  const [helping, setHelping] = useState(false);
  const [focus, setFocus] = useState<MapFocus | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [theme, setTheme] = useState<Theme>(() => (localStorage.getItem("cartographer.theme") as Theme | null) ?? "system");
  const systemDark = useMedia("(prefers-color-scheme: dark)");
  const wide = useMedia(WIDE);
  const dark = theme === "system" ? systemDark : theme === "dark";
  const nextToast = useRef(1);

  // A layout effect, so the colours are in place before the map's own effect reads them.
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    localStorage.setItem("cartographer.theme", theme);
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
      setFailed(e);
    }
  }, [toast]);

  useEffect(() => {
    void refresh();
    const events = new EventSource("/api/events");
    followServer(events, (there) => setLive(there ? "live" : "lost"), () => void refresh());
    return () => events.close();
  }, [refresh]);

  const reindex = useCallback(async () => {
    try {
      await api.reindex();
      toast("Index is up to date");
    } catch (e) {
      toast(`Indexing failed: ${messageOf(e)}`, "bad");
    }
  }, [toast]);

  const switchRepo = useCallback((repoId: string, repoName: string) => {
    setActiveRepo(repoId);
    setFocus(null);
    go({ view: "start", id: null });
    void refresh().then(() => toast(`Switched to ${repoName}`));
  }, [go, refresh, toast]);

  const exportPng = useCallback(() => {
    const cv = document.querySelector<HTMLCanvasElement>(".chart canvas");
    if (!cv) {
      toast("Switch to Map view to export PNG", "bad");
      return;
    }
    download(cv.toDataURL("image/png"), `${stats?.repo ?? "the-cartographer"}-map.png`);
    toast("PNG downloaded");
  }, [stats, toast]);

  const exportHtml = useCallback(() => {
    download(api.exportHtmlUrl(), `${stats?.repo ?? "the-cartographer"}-cartographer.html`);
    toast("Offline HTML exported");
  }, [stats, toast]);

  const select = useCallback((id: string | null) => {
    if (id) pushRecent(id);
    go({ id });
  }, [go]);

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setFinding((v) => (v ? null : "any"));
        return;
      }
      const typing = e.target instanceof HTMLElement && e.target.closest("input, textarea, select, [contenteditable]");
      if (typing || e.metaKey || e.ctrlKey || e.altKey || document.querySelector("dialog[open]")) return;
      if (e.key === "/") {
        e.preventDefault();
        setFinding("any");
      } else if (e.key === "?") setHelping(true);
      else if (e.key === "Escape") go({ id: null });
      else if (/^[1-8]$/.test(e.key)) go({ view: VIEWS[Number(e.key)].id });
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [go]);

  const selected = route.id && model ? model.byId.get(route.id) : undefined;
  // Impact has its own side panel about the same symbol; two would leave no room for the rings.
  const inspecting = selected && route.view !== "impact" ? selected : undefined;
  const inset = inspecting && wide ? PANEL : 0;
  const sheet = inspecting && !wide ? 0.54 : 0;

  useEffect(() => {
    const view = VIEWS.find((v) => v.id === route.view)!;
    document.title = `${selected ? `${selected.name}, ` : ""}${view.name} | The Cartographer Explorer`;
  }, [route.view, selected]);

  const context = useMemo<AppContext | null>(() => model && {
    model, caps, route, revision, inset, sheet, go, select, toast,
    find: (view) => setFinding(view ?? "any"),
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
          <button type="button" className="find" onClick={() => setFinding("any")}>
            <Icon name="search" size={16} /> <span>Find anything</span> <kbd>⌘K</kbd>
          </button>
          <div className="topbar-end">
            <span className={`status ${live}`} role="status" title={live === "live" ? "Edits to your files appear here as you save them" : "Waiting for The Cartographer’s server"}>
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
            <Problem error={failed} onRetry={() => void refresh()} />
          ) : !model || !context ? (
            <div className="surveying" role="status"><Owl size={260} waking /><span className="sr-only">Loading the graph</span></div>
          ) : (
            <>
              <Guard resetKey={`${route.view}/${route.id}/${revision}`}>
                <div className="view" key={route.view}>
                  {route.view === "start" && <StartView />}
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
        {finding && context && <Finder opens={finding === "any" ? null : finding} onClose={() => setFinding(null)} actions={actions} />}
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
    return this.state.error ? <Problem error={this.state.error} onRetry={() => this.setState({ error: null })} /> : this.props.children;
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

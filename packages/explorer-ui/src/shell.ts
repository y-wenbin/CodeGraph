import { createContext, useContext, useEffect, useState } from "react";
import type { IconName } from "./components/Icon";
import type { Overlay } from "./chart/engine";
import type { Model } from "./model";
import type { CapabilityProfile } from "./types";

export type View =
  | "start" | "map" | "data" | "product" | "health" | "changes"
  | "links" | "flow" | "impact";

export interface ViewInfo {
  id: View;
  name: string;
  /** The question this view answers, in the reader's words. */
  asks: string;
  icon: IconName;
  scope: "repo" | "symbol";
}

/** Start sits at 0, so the number keys match the rest: 1 is Map. */
export const VIEWS: ViewInfo[] = [
  { id: "start", name: "Start", asks: "What do you want to know?", icon: "start", scope: "repo" },
  { id: "map", name: "Map", asks: "How is this codebase put together?", icon: "map", scope: "repo" },
  { id: "data", name: "Data", asks: "Who reads and writes each table?", icon: "data", scope: "repo" },
  { id: "product", name: "Product", asks: "Is every feature designed, built and tested?", icon: "product", scope: "repo" },
  { id: "health", name: "Health", asks: "Where is this codebase fragile?", icon: "health", scope: "repo" },
  { id: "changes", name: "Changes", asks: "What did this work do to the structure?", icon: "changes", scope: "repo" },
  { id: "links", name: "Links", asks: "What is this directly connected to?", icon: "links", scope: "symbol" },
  { id: "flow", name: "Flow", asks: "What happens when this runs?", icon: "flow", scope: "symbol" },
  { id: "impact", name: "Impact", asks: "What could break if I change this?", icon: "impact", scope: "symbol" },
];

export interface Route {
  view: View;
  id: string | null;
  /** What Changes compares with: `git:main` or `snapshot:baseline`. */
  base: string | null;
}

/** An empty address opens Start. Any other address opens what it names, or the map. */
export function parseRoute(hash: string): Route {
  const [, name = "", id = "", base = ""] = hash.split("/");
  const view = VIEWS.find((v) => v.id === name)?.id ?? (name || id ? "map" : "start");
  return {
    view,
    id: id && view !== "start" ? decodeURIComponent(id) : null,
    base: base && view === "changes" ? decodeURIComponent(base) : null,
  };
}

export function routeHash({ view, id, base }: Route): string {
  if (view === "start") return "#/";
  const parts = view === "changes" && base ? [view, id ?? "", base] : id ? [view, id] : [view];
  return `#/${parts.map(encodeURIComponent).join("/")}`;
}

/** The address bar holds the view and symbol, so Back works and any screen can be shared. */
export function useRoute(): [Route, (next: Partial<Route>) => void] {
  const [route, setRoute] = useState(() => parseRoute(location.hash));
  useEffect(() => {
    const sync = () => setRoute(parseRoute(location.hash));
    addEventListener("hashchange", sync);
    return () => removeEventListener("hashchange", sync);
  }, []);
  return [route, navigate];
}

function navigate(next: Partial<Route>): void {
  const from = parseRoute(location.hash);
  const hash = routeHash({ ...from, ...next });
  // "" and "#/" are the same place; moving between them would add a dead step to Back.
  if (hash !== routeHash(from)) location.hash = hash;
}

export interface AppContext {
  model: Model;
  caps: CapabilityProfile | null;
  route: Route;
  /** Goes up by one each time the graph changes on disk; views refetch on it. */
  revision: number;
  /** Pixels the inspector covers on the right, and the share of the height its phone sheet covers. */
  inset: number;
  sheet: number;
  go: (next: Partial<Route>) => void;
  select: (id: string | null) => void;
  /** Opens the search. With a view, it offers only symbols and opens the choice there. */
  find: (view?: View) => void;
  toast: (text: string, tone?: "good" | "bad") => void;
  copy: (text: string, what: string) => void;
  /** Opens the map with only these symbols lit. */
  spotlight: (ids: Iterable<string>, caption: string) => void;
  showOverlay: (overlay: Overlay, caption: string) => void;
}

export const Shell = createContext<AppContext | null>(null);

export function useApp(): AppContext {
  const app = useContext(Shell);
  if (!app) throw new Error("useApp must be used inside the app shell");
  return app;
}

export type Load<T> = { state: "loading" } | { state: "error"; error: unknown; retry: () => void } | { state: "ready"; data: T };

/** Fetches on key change. The previous answer stays on screen until the next arrives, so nothing flashes. */
export function useLoad<T>(key: string | null, load: () => Promise<T>): Load<T> & { stale: boolean } {
  const [result, setResult] = useState<{ key: string | null; load: Load<T> }>({ key: null, load: { state: "loading" } });
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (key === null) return;
    let live = true;
    load().then(
      (data) => live && setResult({ key, load: { state: "ready", data } }),
      (error: unknown) => live && setResult({ key, load: { state: "error", error, retry: () => setAttempt((n) => n + 1) } })
    );
    return () => {
      live = false;
    };
    // `load` is a fresh closure every render; `key` is what identifies the request.
  }, [key, attempt]);
  return { ...result.load, stale: result.key !== key };
}

/** Reports whether the server is there, and calls `onChange` when the graph changed or may have while it was away. */
export function followServer(events: EventTarget, onLive: (live: boolean) => void, onChange: () => void): void {
  let dropped = false;
  events.addEventListener("connected", () => {
    onLive(true);
    if (dropped) onChange();
    dropped = false;
  });
  events.addEventListener("reindex", onChange);
  events.addEventListener("error", () => {
    dropped = true;
    onLive(false);
  });
}

/** Wide enough for a panel beside the view; below this, panels become sheets. */
export const WIDE = "(min-width: 1000px)";

export function useMedia(query: string): boolean {
  const [on, setOn] = useState(() => matchMedia(query).matches);
  useEffect(() => {
    const m = matchMedia(query);
    const sync = () => setOn(m.matches);
    sync();
    m.addEventListener("change", sync);
    return () => m.removeEventListener("change", sync);
  }, [query]);
  return on;
}

export const plural = (n: number, one: string, many = `${one}s`): string =>
  `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

export const baseName = (path: string): string => path.split("/").pop() ?? path;

export const placeOf = (file: string, line: number): string => (file ? `${baseName(file)}:${line}` : "");

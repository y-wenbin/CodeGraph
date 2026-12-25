import { createContext, useContext, useEffect, useState } from "react";
import type { IconName } from "./components/Icon";
import type { Overlay } from "./chart/engine";
import type { Model } from "./model";
import type { CapabilityProfile } from "./types";

export type View =
  | "map" | "data" | "product" | "health" | "changes"
  | "links" | "flow" | "impact";

export interface ViewInfo {
  id: View;
  name: string;
  /** The question this view answers, in the reader's words. */
  asks: string;
  icon: IconName;
  scope: "repo" | "symbol";
}

export const VIEWS: ViewInfo[] = [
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
}

function parse(hash: string): Route {
  const [, view = "map", id = ""] = hash.split("/");
  return {
    view: VIEWS.some((v) => v.id === view) ? (view as View) : "map",
    id: id ? decodeURIComponent(id) : null,
  };
}

/** The address bar holds the view and symbol, so Back works and any screen can be shared. */
export function useRoute(): [Route, (next: Partial<Route>) => void] {
  const [route, setRoute] = useState(() => parse(location.hash));
  useEffect(() => {
    const sync = () => setRoute(parse(location.hash));
    addEventListener("hashchange", sync);
    return () => removeEventListener("hashchange", sync);
  }, []);
  return [route, navigate];
}

function navigate(next: Partial<Route>): void {
  const to = { ...parse(location.hash), ...next };
  location.hash = `/${to.view}${to.id ? `/${encodeURIComponent(to.id)}` : ""}`;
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

export type Load<T> = { state: "loading" } | { state: "error"; message: string } | { state: "ready"; data: T };

/** Fetches on key change. The previous answer stays on screen until the next arrives, so nothing flashes. */
export function useLoad<T>(key: string | null, load: () => Promise<T>): Load<T> & { stale: boolean } {
  const [result, setResult] = useState<{ key: string | null; load: Load<T> }>({ key: null, load: { state: "loading" } });
  useEffect(() => {
    if (key === null) return;
    let live = true;
    load().then(
      (data) => live && setResult({ key, load: { state: "ready", data } }),
      (e: unknown) =>
        live && setResult({ key, load: { state: "error", message: e instanceof Error ? e.message : String(e) } })
    );
    return () => {
      live = false;
    };
    // `load` is a fresh closure every render; `key` is what identifies the request.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return { ...result.load, stale: result.key !== key };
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

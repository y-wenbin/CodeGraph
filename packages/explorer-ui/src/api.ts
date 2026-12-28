import { flatten, nearestFirst, stepsOf, type ByFile, type SentStep } from "./lists";
import type {
  ArchitectureHealth,
  CapabilityProfile,
  DesignDriftReport,
  EgoGraphResponse,
  FeatureCoverage,
  FullGraph,
  GitRefEntry,
  GraphDiff,
  ImpactEntry,
  ImpactReport,
  LocateHit,
  PrWalkthroughSummary,
  ProductMapResult,
  ReposResponse,
  Snapshot,
  SourceSlice,
  StatsResponse,
  TraceFlowResult,
  Unresolved,
  UxTraceResult,
} from "./types";

let activeRepoId = typeof window === "undefined" ? null : new URLSearchParams(window.location.search).get("repo");

export const getActiveRepo = (): string | null => activeRepoId;

/** The project of every request from now on, which the address keeps. `null` is the server's own. */
export function setActiveRepo(repoId: string | null): void {
  activeRepoId = repoId;
  const url = new URL(window.location.href);
  if (repoId) url.searchParams.set("repo", repoId);
  else url.searchParams.delete("repo");
  window.history.replaceState(null, "", url);
}

function withRepo(url: string): string {
  if (!activeRepoId) return url;
  const sep = url.includes("?") ? "&" : "?";
  return `${url}${sep}repo=${encodeURIComponent(activeRepoId)}`;
}

export const messageOf = (error: unknown): string => (error instanceof Error ? error.message : String(error));

/** There was no answer at all, unlike an `HttpError`. The browser only says "Failed to fetch". */
export class ServerDown extends Error {
  constructor() {
    super("The Cartographer’s server is not running, or can’t be reached.");
  }
}

export class HttpError extends Error {
  readonly status: number;
  /** Set when the server knows no single symbol for the request. */
  readonly unresolved?: Unresolved;

  constructor(status: number, body: string) {
    super(`HTTP ${status}: ${body}`);
    this.status = status;
    this.unresolved = readUnresolved(body);
  }
}

function readUnresolved(body: string): Unresolved | undefined {
  try {
    const answer = JSON.parse(body) as Partial<Unresolved> | null;
    return Array.isArray(answer?.candidates) ? (answer as Unresolved) : undefined;
  } catch {
    return undefined;
  }
}

async function send(url: string, init?: RequestInit): Promise<Response> {
  try {
    return await fetch(withRepo(url), init);
  } catch {
    throw new ServerDown();
  }
}

async function get(url: string): Promise<Response> {
  const res = await send(url);
  if (!res.ok) throw new HttpError(res.status, await res.text());
  return res;
}

async function post<T>(url: string, payload?: object): Promise<T> {
  const body = payload && { headers: { "Content-Type": "application/json" }, body: JSON.stringify(payload) };
  const res = await send(url, { method: "POST", ...body });
  if (!res.ok) throw new Error(await res.text());
  return res.json() as Promise<T>;
}

/** An answer whose list `K` is still by file. */
type Sent<T, K extends keyof T, Entry> = Omit<T, K> & Record<K, ByFile<Entry>>;

const impactOf = (sent: Sent<ImpactReport, "affected_symbols" | "tests_to_run", ImpactEntry>): ImpactReport => ({
  ...sent, affected_symbols: nearestFirst(flatten(sent.affected_symbols)), tests_to_run: nearestFirst(flatten(sent.tests_to_run)),
});

const traceOf = <T extends { entry_id: string; entry_name: string; steps: ByFile<SentStep> }>({ steps, ...rest }: T) => ({ ...rest, steps: stepsOf({ ...rest, steps }) });

const getJson = async <T>(url: string): Promise<T> => (await get(url)).json() as Promise<T>;

export const api = {
  exportHtmlUrl: () => withRepo("/api/export/html"),
  stats: () => getJson<StatsResponse>("/api/stats"),
  graph: () => getJson<FullGraph>("/api/graph"),
  repos: () => getJson<ReposResponse>("/api/repos"),
  snapshots: () => getJson<{ snapshots: Snapshot[] }>("/api/snapshots"),
  gitRefs: () => getJson<{ refs: GitRefEntry[] }>("/api/git-refs"),
  diff: (base: string) => getJson<GraphDiff>(`/api/diff?base=${encodeURIComponent(base)}`),
  gitDiff: async (base: string): Promise<GraphDiff> => {
    const { walkthrough, ...diff } = await getJson<Omit<GraphDiff, "walkthrough"> & { walkthrough: Sent<PrWalkthroughSummary, "tests_to_run", ImpactEntry> }>(
      `/api/git-diff?base=${encodeURIComponent(base)}`
    );
    return { ...diff, walkthrough: { ...walkthrough, tests_to_run: nearestFirst(flatten(walkthrough.tests_to_run)) } };
  },
  featureCoverage: () => getJson<FeatureCoverage>("/api/feature-coverage"),
  capabilities: () => getJson<CapabilityProfile>("/api/capabilities"),
  product: () => getJson<ProductMapResult>("/api/product"),
  /** Further than `trace`: a click crosses more layers before it reaches data than a function does. */
  traceUx: (q: string) => getJson<Sent<UxTraceResult, "steps", SentStep>>(`/api/trace-ux?q=${encodeURIComponent(q)}&depth=8`).then(traceOf),
  designDrift: () => getJson<DesignDriftReport>("/api/design-drift"),
  linkProduct: (payload: { feature_id: string; feature_name: string; symbol: string; ticket_id?: string; design_url?: string }) =>
    post("/api/product/link", payload),
  /** A symbol and what is directly linked to it. */
  ego: (id: string) => getJson<EgoGraphResponse>(`/api/ego?id=${encodeURIComponent(id)}&depth=1`),
  /** `total` counts the hits beyond `limit` too. */
  locate: async (q: string, limit: number): Promise<{ hits: LocateHit[]; total: number }> => {
    const res = await get(`/api/locate?q=${encodeURIComponent(q)}&limit=${limit}`);
    const hits = flatten((await res.json()) as ByFile<LocateHit>).sort((a, b) => b.score - a.score);
    return { hits, total: Number(res.headers.get("X-Matches-Total") ?? hits.length) };
  },
  impact: (target: string, depth: number) =>
    getJson<Parameters<typeof impactOf>[0]>(`/api/impact?target=${encodeURIComponent(target)}&depth=${depth}`).then(impactOf),
  trace: (entry: string) => getJson<Sent<TraceFlowResult, "steps", SentStep>>(`/api/trace?entry=${encodeURIComponent(entry)}&depth=6`).then(traceOf),
  health: () => getJson<ArchitectureHealth>("/api/health"),
  fileSlice: (path: string, start: number, end: number) =>
    getJson<SourceSlice>(
      `/api/file?path=${encodeURIComponent(path)}&start=${start}&end=${end}`
    ),
  addAnnotation: (payload: { target_id: string; body: string; kind: string; author: string }) =>
    post("/api/annotations", payload),
  reviewKnowledge: (payload: { item_type: "concept" | "link"; id: string; action: "approve" | "dismiss" }) =>
    post("/api/knowledge/review", payload),
  reindex: () => post("/api/reindex"),
};

import type {
  Annotation,
  ArchitectureHealth,
  ArchMapResult,
  CapabilityProfile,
  DesignDriftReport,
  EgoGraphResponse,
  FeatureCoverage,
  FullGraph,
  GitRefEntry,
  GraphDiff,
  ImpactReport,
  KnowledgeManifest,
  LocateHit,
  ModuleDetail,
  ProductMapResult,
  ReposResponse,
  Snapshot,
  SourceSlice,
  StatsResponse,
  TraceFlowResult,
  UxTraceResult,
} from "./types";

let activeRepoId: string | null =
  typeof window !== "undefined"
    ? new URLSearchParams(window.location.search).get("repo")
    : null;

export function getActiveRepo(): string | null {
  return activeRepoId;
}

export function setActiveRepo(repoId: string | null): void {
  activeRepoId = repoId && repoId.trim() ? repoId.trim() : null;
}

function withRepo(url: string): string {
  if (!activeRepoId) return url;
  const sep = url.includes("?") ? "&" : "?";
  return `${url}${sep}repo=${encodeURIComponent(activeRepoId)}`;
}

export class HttpError extends Error {
  readonly status: number;

  constructor(status: number, body: string) {
    super(`HTTP ${status}: ${body}`);
    this.status = status;
  }
}

async function getJson<T>(url: string): Promise<T> {
  const res = await fetch(withRepo(url));
  if (!res.ok) throw new HttpError(res.status, await res.text());
  return res.json() as Promise<T>;
}

export const api = {
  exportHtmlUrl: () => withRepo("/api/export/html"),
  stats: () => getJson<StatsResponse>("/api/stats"),
  graph: () => getJson<FullGraph>("/api/graph"),
  repos: () => getJson<ReposResponse>("/api/repos"),
  snapshots: () => getJson<{ snapshots: Snapshot[] }>("/api/snapshots"),
  gitRefs: () => getJson<{ refs: GitRefEntry[] }>("/api/git-refs"),
  diff: (base: string) => getJson<GraphDiff>(`/api/diff?base=${encodeURIComponent(base)}`),
  gitDiff: (base: string) => getJson<GraphDiff>(`/api/git-diff?base=${encodeURIComponent(base)}`),
  featureCoverage: () => getJson<FeatureCoverage>("/api/feature-coverage"),
  capabilities: () => getJson<CapabilityProfile>("/api/capabilities"),
  arch: (level: "domains" | "modules" = "domains") =>
    getJson<ArchMapResult>(`/api/arch?level=${encodeURIComponent(level)}`),
  product: () => getJson<ProductMapResult>("/api/product"),
  traceUx: (q: string, depth = 8) =>
    getJson<UxTraceResult>(`/api/trace-ux?q=${encodeURIComponent(q)}&depth=${depth}`),
  designDrift: () => getJson<DesignDriftReport>("/api/design-drift"),
  linkProduct: async (payload: {
    feature_id: string;
    feature_name: string;
    symbol?: string;
    ticket_id?: string;
    design_url?: string;
  }) => {
    const res = await fetch(withRepo("/api/product/link"), {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    if (!res.ok) throw new Error(await res.text());
    return res.json();
  },
  moduleDetail: (id: string) =>
    getJson<ModuleDetail>(`/api/module?id=${encodeURIComponent(id)}`),
  ego: (id: string, depth = 1) =>
    getJson<EgoGraphResponse>(`/api/ego?id=${encodeURIComponent(id)}&depth=${depth}`),
  locate: (q: string, limit = 15) =>
    getJson<LocateHit[]>(`/api/locate?q=${encodeURIComponent(q)}&limit=${limit}`),
  impact: (target: string, depth = 3) =>
    getJson<ImpactReport>(`/api/impact?target=${encodeURIComponent(target)}&depth=${depth}`),
  trace: (entry: string, depth = 6) =>
    getJson<TraceFlowResult>(`/api/trace?entry=${encodeURIComponent(entry)}&depth=${depth}`),
  health: () => getJson<ArchitectureHealth>("/api/health"),
  fileSlice: (path: string, start: number, end: number) =>
    getJson<SourceSlice>(
      `/api/file?path=${encodeURIComponent(path)}&start=${start}&end=${end}`
    ),
  addAnnotation: async (payload: {
    target_id: string;
    body: string;
    kind: string;
    author: string;
  }): Promise<{ saved: Annotation; total: number }> => {
    const res = await fetch(withRepo("/api/annotations"), {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    if (!res.ok) throw new Error(await res.text());
    return res.json();
  },
  knowledge: () => getJson<KnowledgeManifest>("/api/knowledge"),
  reviewKnowledge: async (payload: {
    item_type: "concept" | "link";
    id: string;
    action: "approve" | "dismiss";
  }) => {
    const res = await fetch(withRepo("/api/knowledge/review"), {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    if (!res.ok) throw new Error(await res.text());
    return res.json();
  },
  reindex: async (): Promise<{ revision: number }> => {
    const res = await fetch(withRepo("/api/reindex"), { method: "POST" });
    if (!res.ok) throw new Error(await res.text());
    return res.json();
  },
};

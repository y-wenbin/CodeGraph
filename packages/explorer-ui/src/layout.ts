import ELKApi, { type ELK as ElkInstance, type ElkNode } from "elkjs/lib/elk-api.js";
import elkWorkerUrl from "elkjs/lib/elk-worker.min.js?url";

export interface VisualNode {
  id: string;
  label: string;
  subtitle: string;
  kind: string;
  badge?: string;
  highlighted?: boolean;
  isCenter?: boolean;
}

export interface VisualEdge {
  id: string;
  source: string;
  target: string;
  label: string;
  provenance?: string;
}

export interface PositionedNode extends VisualNode {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface PositionedEdge extends VisualEdge {
  points: Array<{ x: number; y: number }>;
}

export interface LayoutGraphResult {
  width: number;
  height: number;
  nodes: PositionedNode[];
  edges: PositionedEdge[];
  truncatedCount: number;
}

const MAX_RENDERED_NODES = 48;
let elkPromise: Promise<ElkInstance> | null = null;

export function getElkWorkerUrl(): string {
  return elkWorkerUrl;
}

/**
 * Constructs a classic (non-module) Web Worker ELK engine compatible across
 * Chrome, Safari, Firefox, Edge, and embedded WebViews.
 */
export function createBrowserElk(
  workerFactory?: (url?: string) => Worker
): ElkInstance {
  return new ELKApi({
    workerUrl: elkWorkerUrl,
    algorithms: ["layered"],
    workerFactory:
      workerFactory ??
      ((url?: string) => {
        // Classic script worker (no `{ type: "module" }`) works identically across
        // Chrome 4+, Safari 4+, Firefox 3.5+, and Edge 12+.
        return new Worker(url ?? elkWorkerUrl);
      }),
  });
}

async function getElk(): Promise<ElkInstance> {
  if (!elkPromise) {
    elkPromise = (async () => {
      if (import.meta.env.MODE === "test") {
        // Node/Vitest environment has no browser Web Worker global.
        // Vite statically replaces `import.meta.env.MODE` with `"production"` during
        // `vite build`, dead-code-eliminating `elk.bundled.js` from browser bundles.
        const { default: BundledELK } = await import("elkjs/lib/elk.bundled.js");
        return new BundledELK({ algorithms: ["layered"] });
      }
      if (typeof Worker !== "undefined") {
        return createBrowserElk();
      }
      throw new Error("Web Workers are not available in this browser environment.");
    })().catch((err) => {
      elkPromise = null;
      throw err;
    });
  }
  return elkPromise;
}

/**
 * Slices large node sets to the semantic-zoom budget (<=48 nodes) and runs
 * ELK's deterministic layered algorithm off the main thread via Web Worker
 * so the UI stays responsive and never produces a hairball.
 */
export async function layoutSemanticSlice(
  rawNodes: VisualNode[],
  rawEdges: VisualEdge[],
  direction: "RIGHT" | "DOWN" = "RIGHT"
): Promise<LayoutGraphResult> {
  const truncatedCount = Math.max(0, rawNodes.length - MAX_RENDERED_NODES);
  const slicedNodes = rawNodes.slice(0, MAX_RENDERED_NODES);
  const allowed = new Set(slicedNodes.map((n) => n.id));
  const slicedEdges = rawEdges
    .filter((e) => allowed.has(e.source) && allowed.has(e.target) && e.source !== e.target)
    .slice(0, 120);

  if (slicedNodes.length === 0) {
    return { width: 640, height: 320, nodes: [], edges: [], truncatedCount };
  }

  const elkGraph: ElkNode = {
    id: "root",
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.direction": direction,
      "elk.spacing.nodeNode": "28",
      "elk.layered.spacing.nodeNodeBetweenLayers": "64",
      "elk.edgeRouting": "ORTHOGONAL",
    },
    children: slicedNodes.map((n) => ({
      id: n.id,
      width: Math.max(176, Math.min(260, n.label.length * 8 + 70)),
      height: 58,
    })),
    edges: slicedEdges.map((e) => ({
      id: e.id,
      sources: [e.source],
      targets: [e.target],
    })),
  };

  const elk = await getElk();
  const laid = await elk.layout(elkGraph);
  const nodeMeta = new Map(slicedNodes.map((n) => [n.id, n]));
  const edgeMeta = new Map(slicedEdges.map((e) => [e.id, e]));

  const nodes: PositionedNode[] = (laid.children ?? []).map((c) => {
    const meta = nodeMeta.get(c.id)!;
    return {
      ...meta,
      x: c.x ?? 0,
      y: c.y ?? 0,
      width: c.width ?? 190,
      height: c.height ?? 58,
    };
  });

  const nodePos = new Map(nodes.map((n) => [n.id, n]));
  const edges: PositionedEdge[] = (laid.edges ?? []).map((e) => {
    const meta = edgeMeta.get(e.id)!;
    const pts: Array<{ x: number; y: number }> = [];
    for (const sec of e.sections ?? []) {
      pts.push(sec.startPoint);
      for (const bp of sec.bendPoints ?? []) {
        pts.push(bp);
      }
      pts.push(sec.endPoint);
    }
    if (pts.length === 0) {
      const s = nodePos.get(meta.source);
      const t = nodePos.get(meta.target);
      if (s && t) {
        pts.push({ x: s.x + s.width, y: s.y + s.height / 2 });
        pts.push({ x: t.x, y: t.y + t.height / 2 });
      }
    }
    return { ...meta, points: pts };
  });

  return {
    width: Math.max(640, (laid.width ?? 640) + 64),
    height: Math.max(360, (laid.height ?? 360) + 64),
    nodes,
    edges,
    truncatedCount,
  };
}

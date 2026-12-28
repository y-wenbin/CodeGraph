import ELKApi, { type ELK as ElkInstance } from "elkjs/lib/elk-api.js";
import elkWorkerUrl from "elkjs/lib/elk-worker.min.js?url";

export interface LayoutNode {
  id: string;
  label: string;
}

export interface LayoutEdge {
  id: string;
  source: string;
  target: string;
}

export interface LaidOutNode extends LayoutNode {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** More cards than this are no longer readable, and slow to place. */
const MAX_NODES = 48;
const MAX_EDGES = 120;
const CARD_HEIGHT = 58;

/** A classic worker, because the script of ELK is not a module. */
export function createBrowserElk(workerFactory = (url?: string) => new Worker(url ?? elkWorkerUrl)): ElkInstance {
  return new ELKApi({ workerUrl: elkWorkerUrl, algorithms: ["layered"], workerFactory });
}

let elk: Promise<ElkInstance> | null = null;

function getElk(): Promise<ElkInstance> {
  elk ??= startElk().catch((error) => {
    elk = null;
    throw error;
  });
  return elk;
}

async function startElk(): Promise<ElkInstance> {
  // Node has no web workers. A build replaces MODE, which keeps this large file out of the bundle.
  if (import.meta.env.MODE === "test") {
    const { default: BundledELK } = await import("elkjs/lib/elk.bundled.js");
    return new BundledELK({ algorithms: ["layered"] });
  }
  return createBrowserElk();
}

/** Places the first `MAX_NODES` nodes in layers from left to right, so that every link points right. */
export async function layoutSemanticSlice(nodes: LayoutNode[], edges: LayoutEdge[]): Promise<LaidOutNode[]> {
  const placed = new Map(nodes.slice(0, MAX_NODES).map((n) => [n.id, n]));
  if (placed.size === 0) return [];
  const drawn = edges
    .filter((e) => placed.has(e.source) && placed.has(e.target) && e.source !== e.target)
    .slice(0, MAX_EDGES);

  const laid = await (await getElk()).layout({
    id: "root",
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.direction": "RIGHT",
      "elk.spacing.nodeNode": "28",
      "elk.layered.spacing.nodeNodeBetweenLayers": "64",
      "elk.edgeRouting": "ORTHOGONAL",
    },
    children: [...placed.values()].map((n) => ({
      id: n.id,
      width: Math.max(176, Math.min(260, n.label.length * 8 + 70)),
      height: CARD_HEIGHT,
    })),
    edges: drawn.map((e) => ({ id: e.id, sources: [e.source], targets: [e.target] })),
  });
  return (laid.children ?? []).map(({ id, x = 0, y = 0, width = 176, height = CARD_HEIGHT }) => ({ ...placed.get(id)!, x, y, width, height }));
}

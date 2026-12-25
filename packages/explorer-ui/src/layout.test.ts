import { describe, expect, it } from "vitest";
import {
  createBrowserElk,
  getElkWorkerUrl,
  layoutSemanticSlice,
  type VisualEdge,
  type VisualNode,
} from "./layout";

describe("ELK Semantic-Zoom Layout Engine", () => {
  it("backtest: lays out httpx-like 6-domain graph cleanly without overlaps", async () => {
    const domains: VisualNode[] = [
      { id: "client", label: "client.py", subtitle: "26 symbols", kind: "domain" },
      { id: "models", label: "models.py", subtitle: "31 symbols", kind: "domain" },
      { id: "transport", label: "transport.py", subtitle: "20 symbols", kind: "domain" },
      { id: "auth", label: "auth.py", subtitle: "15 symbols", kind: "domain" },
      { id: "exceptions", label: "exceptions.py", subtitle: "20 symbols", kind: "domain" },
      { id: "utils", label: "utils.py", subtitle: "10 symbols", kind: "domain" },
    ];
    const edges: VisualEdge[] = [
      { id: "e1", source: "client", target: "models", label: "18" },
      { id: "e2", source: "client", target: "transport", label: "12" },
      { id: "e3", source: "client", target: "auth", label: "7" },
      { id: "e4", source: "transport", target: "exceptions", label: "5" },
      { id: "e5", source: "models", target: "utils", label: "4" },
    ];

    const res = await layoutSemanticSlice(domains, edges, "RIGHT");
    expect(res.nodes).toHaveLength(6);
    expect(res.edges).toHaveLength(5);
    expect(res.truncatedCount).toBe(0);
    // Verify no two nodes share identical bounding coordinates
    const coords = new Set(res.nodes.map((n) => `${Math.round(n.x)},${Math.round(n.y)}`));
    expect(coords.size).toBe(6);
  });

  it("forward stress test: handles 10,000-node input cleanly via semantic zoom slicing in <500ms", async () => {
    const nodes: VisualNode[] = [];
    const edges: VisualEdge[] = [];
    for (let i = 0; i < 10_000; i++) {
      nodes.push({
        id: `sym_${i}`,
        label: `symbol_${i}`,
        subtitle: `src/mod_${i % 50}.ts:${i}`,
        kind: i % 5 === 0 ? "class" : "function",
      });
      if (i > 0 && i % 3 === 0) {
        edges.push({
          id: `e_${i}`,
          source: `sym_${i - 1}`,
          target: `sym_${i}`,
          label: "CALLS",
        });
      }
    }

    const t0 = performance.now();
    const res = await layoutSemanticSlice(nodes, edges, "RIGHT");
    const elapsed = performance.now() - t0;

    expect(res.nodes.length).toBeLessThanOrEqual(48);
    expect(res.truncatedCount).toBe(10_000 - 48);
    expect(elapsed).toBeLessThan(500);
  });

  it("forward test: Zoom 0 Product & Design map lays out Ticket -> Feature -> Prototype -> Button -> Route cleanly", async () => {
    const nodes: VisualNode[] = [
      { id: "ticket::LARK-88", label: "LARK-88", subtitle: "lark_bitable", kind: "ticket", badge: "IN PROGRESS" },
      { id: "feature::checkout", label: "Express Checkout", subtitle: "2 code · 1 UI", kind: "feature", badge: "FEATURE" },
      { id: "proto::claude", label: "Checkout Artifact", subtitle: "claude_artifact", kind: "prototype", badge: "CLAUDE" },
      { id: "proto::framer", label: "Checkout Framer", subtitle: "framer", kind: "prototype", badge: "FRAMER" },
      { id: "ui::pay", label: "Pay Now", subtitle: "ui_element", kind: "ui_element" },
      { id: "route::orders", label: "POST /api/orders", subtitle: "route", kind: "route" },
    ];
    const edges: VisualEdge[] = [
      { id: "e1", source: "feature::checkout", target: "ticket::LARK-88", label: "TRACKED_BY" },
      { id: "e2", source: "feature::checkout", target: "proto::claude", label: "DESIGNED_IN" },
      { id: "e3", source: "feature::checkout", target: "proto::framer", label: "DESIGNED_IN" },
      { id: "e4", source: "ui::pay", target: "feature::checkout", label: "IMPLEMENTS" },
      { id: "e5", source: "ui::pay", target: "route::orders", label: "CALLS_ROUTE" },
    ];
    const res = await layoutSemanticSlice(nodes, edges, "RIGHT");
    expect(res.nodes).toHaveLength(6);
    expect(res.edges).toHaveLength(5);
  });

  it("cross-browser Web Worker test: uses classic non-module Worker with elk-worker.min.js URL", async () => {
    const workerUrl = getElkWorkerUrl();
    expect(workerUrl).toContain("elk-worker.min.js");

    let seenUrl: string | undefined;
    let terminated = false;
    const posted: Array<{ id: number; cmd: string; algorithms?: string[]; graph?: unknown }> = [];

    const fakeWorker = {
      onmessage: null as ((ev: MessageEvent) => void) | null,
      postMessage(msg: { id: number; cmd: string; algorithms?: string[]; graph?: unknown }) {
        posted.push(msg);
        queueMicrotask(() => {
          fakeWorker.onmessage?.({
            data: { id: msg.id, data: msg.cmd === "layout" ? msg.graph : {} },
          } as MessageEvent);
        });
      },
      terminate() {
        terminated = true;
      },
    };

    const elk = createBrowserElk((url) => {
      seenUrl = url;
      return fakeWorker as unknown as Worker;
    });

    expect(seenUrl).toBe(workerUrl);
    expect(posted[0]?.cmd).toBe("register");
    expect(posted[0]?.algorithms).toEqual(["layered"]);

    const res = await elk.layout({
      id: "root",
      children: [{ id: "n1", width: 180, height: 58 }],
    });
    expect(res.id).toBe("root");
    expect(posted.some((m) => m.cmd === "layout")).toBe(true);

    elk.terminateWorker();
    expect(terminated).toBe(true);
  });

  it("regression: DAG-filtered ego star keeps callers strictly left and callees strictly right", async () => {
    const nodes: VisualNode[] = [
      { id: "walk", label: "walk", subtitle: "extract.rs:290", kind: "method", isCenter: true },
      { id: "parse_source_file", label: "parse_source_file", subtitle: "Calls this", kind: "function" },
      { id: "walk_children", label: "walk_children", subtitle: "Calls & called by this", kind: "method" },
      { id: "try_extract_call", label: "try_extract_call", subtitle: "Called by this", kind: "method" },
    ];
    // Only DAG-oriented edges (incoming -> center -> outgoing/bidirectional) are passed to ELK.
    const edges: VisualEdge[] = [
      { id: "e1", source: "parse_source_file", target: "walk", label: "calls" },
      { id: "e2", source: "walk", target: "walk_children", label: "calls" },
      { id: "e3", source: "walk", target: "try_extract_call", label: "calls" },
    ];
    const res = await layoutSemanticSlice(nodes, edges, "RIGHT");
    const byId = new Map(res.nodes.map((n) => [n.id, n]));
    const center = byId.get("walk")!;
    expect(byId.get("parse_source_file")!.x).toBeLessThan(center.x);
    expect(byId.get("walk_children")!.x).toBeGreaterThan(center.x);
    expect(byId.get("try_extract_call")!.x).toBeGreaterThan(center.x);
  });
});

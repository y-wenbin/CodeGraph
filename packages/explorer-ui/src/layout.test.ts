import { describe, expect, it } from "vitest";
import { createBrowserElk, layoutSemanticSlice, type LaidOutNode, type LayoutEdge } from "./layout";

const nodes = (...ids: string[]) => ids.map((id) => ({ id, label: id }));
const links = (...pairs: Array<[string, string]>): LayoutEdge[] => pairs.map(([source, target]) => ({ id: `${source}|${target}`, source, target }));
const overlap = (a: LaidOutNode, b: LaidOutNode) =>
  a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

describe("layered layout", () => {
  it("lets no two cards overlap and every link point right", async () => {
    const graphs: Array<[string[], Array<[string, string]>]> = [
      [
        ["client", "models", "transport", "auth", "exceptions", "utils"],
        [["client", "models"], ["client", "transport"], ["client", "auth"], ["transport", "exceptions"], ["models", "utils"]],
      ],
      [
        ["LARK-88", "Express Checkout", "Checkout Artifact", "Checkout Framer", "Pay Now", "POST /api/orders"],
        [["Express Checkout", "LARK-88"], ["Express Checkout", "Checkout Artifact"], ["Express Checkout", "Checkout Framer"], ["Pay Now", "Express Checkout"], ["Pay Now", "POST /api/orders"]],
      ],
    ];
    for (const [ids, pairs] of graphs) {
      const laid = await layoutSemanticSlice(nodes(...ids), links(...pairs));
      expect(laid.map((n) => n.id)).toEqual(ids);
      expect(laid.filter((a, i) => laid.slice(i + 1).some((b) => overlap(a, b)))).toEqual([]);
      const x = (id: string) => laid.find((n) => n.id === id)!.x;
      for (const [from, to] of pairs) expect(x(from), `${from} -> ${to}`).toBeLessThan(x(to));
    }
  });

  it("places the first 48 of 10,000 nodes in under 500 ms", async () => {
    const ids = Array.from({ length: 10_000 }, (_, i) => `symbol_${i}`);
    const pairs = ids.flatMap((id, i): Array<[string, string]> => (i > 0 && i % 3 === 0 ? [[ids[i - 1], id]] : []));
    const started = performance.now();
    const laid = await layoutSemanticSlice(nodes(...ids), links(...pairs));
    expect(performance.now() - started).toBeLessThan(500);
    expect(laid.map((n) => n.id)).toEqual(ids.slice(0, 48));
  });

  it("keeps callers left of the subject and callees right", async () => {
    const laid = await layoutSemanticSlice(
      nodes("walk", "parse_source_file", "walk_children", "try_extract_call"),
      links(["parse_source_file", "walk"], ["walk", "walk_children"], ["walk", "try_extract_call"])
    );
    const [centre, caller, ...callees] = laid.map((n) => n.x);
    expect(caller).toBeLessThan(centre);
    for (const x of callees) expect(x).toBeGreaterThan(centre);
  });

  it("starts a classic worker with the script of ELK, for the one algorithm in use", async () => {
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

    expect(seenUrl).toContain("elk-worker.min.js");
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
});

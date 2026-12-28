import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "./api";
import { Problem } from "./components/bits";
import { SearchNote } from "./components/Finder";
import { followServer, useLoad, type Load } from "./shell";

/** Hooks without a page: state is kept by position, and effects run when their inputs change. */
const hooks = vi.hoisted(() => ({ slots: [] as unknown[], at: 0 }));
vi.mock("react", async (original) => ({
  ...(await original<typeof import("react")>()),
  useState: (initial: unknown) => {
    const i = hooks.at++;
    if (!(i in hooks.slots)) hooks.slots[i] = initial;
    const set = (next: unknown) => { hooks.slots[i] = typeof next === "function" ? next(hooks.slots[i]) : next; };
    return [hooks.slots[i], set];
  },
  useEffect: (run: () => void, inputs: unknown[]) => {
    const i = hooks.at++;
    const before = hooks.slots[i] as unknown[] | undefined;
    hooks.slots[i] = inputs;
    if (!before || inputs.some((x, n) => x !== before[n])) run();
  },
}));

const settled = () => new Promise((resolve) => setTimeout(resolve));

/** What a view has after it rendered, its request ended, and it rendered again. */
async function show(revision: number) {
  const render = () => {
    hooks.at = 0;
    return useLoad(`health@${revision}`, () => api.health());
  };
  render();
  await settled();
  return render();
}

const pageOf = (load: Load<unknown>) => {
  if (load.state !== "error") throw new Error(`the view is ${load.state}`);
  return renderToStaticMarkup(createElement(Problem, { error: load.error, onRetry: load.retry }));
};

const offline = () => Promise.reject(new TypeError("Failed to fetch"));

afterEach(() => {
  hooks.slots = [];
  vi.unstubAllGlobals();
});

describe("a view whose request failed", () => {
  it("says that the server is down, and how to start it", async () => {
    vi.stubGlobal("fetch", offline);
    const page = pageOf(await show(1));
    expect(page).toContain("The Cartographer’s server is not running, or can’t be reached.");
    expect(page).toContain("the-cartographer serve");
    expect(page).toContain("Try again");
    expect(page).not.toContain("Failed to fetch");
  });

  it("shows the message of a server that did answer", async () => {
    vi.stubGlobal("fetch", async () => new Response("no such column: x", { status: 500 }));
    const page = pageOf(await show(1));
    expect(page).toContain("This view didn’t load");
    expect(page).toContain("HTTP 500: no such column: x");
    expect(page).not.toContain("the-cartographer serve");
  });

  it("loads again on request", async () => {
    vi.stubGlobal("fetch", offline);
    const failed = await show(1);
    vi.stubGlobal("fetch", async () => Response.json({ ok: true }));
    if (failed.state === "error") failed.retry();
    expect(await show(1)).toMatchObject({ state: "ready", data: { ok: true } });
  });

  it("loads again by itself when the server is back", async () => {
    let revision = 1;
    const events = new EventTarget();
    const seen: boolean[] = [];
    followServer(events, (live) => seen.push(live), () => revision++);
    events.dispatchEvent(new Event("connected"));
    expect(revision).toBe(1);

    vi.stubGlobal("fetch", offline);
    events.dispatchEvent(new Event("error"));
    expect((await show(revision)).state).toBe("error");

    vi.stubGlobal("fetch", async () => Response.json({ ok: true }));
    events.dispatchEvent(new Event("connected"));
    expect(await show(revision)).toMatchObject({ state: "ready", data: { ok: true } });
    expect(seen).toEqual([true, false, true]);
  });
});

describe("a search", () => {
  const search = async (answer: () => Promise<Response>) => {
    vi.stubGlobal("fetch", answer);
    const found = await api.locate("pay", 12).then(
      ({ hits, total }) => ({ query: "pay", shown: hits.length, total }),
      (error: unknown) => ({ query: "pay", error })
    );
    return renderToStaticMarkup(createElement(SearchNote, { found }));
  };

  it("says that the server is down", async () => {
    const note = await search(offline);
    expect(note).toContain("The Cartographer’s server is not running, or can’t be reached.");
    expect(note).not.toContain("No symbol matches");
  });

  it("shows the message of a server that did answer", async () => {
    const note = await search(async () => new Response("no such column: x", { status: 500 }));
    expect(note).toContain("HTTP 500: no such column: x");
    expect(note).not.toContain("No symbol matches");
  });

  it("finds nothing only when the server says so", async () => {
    expect(await search(async () => Response.json([]))).toContain("No symbol matches “pay”");
  });
});

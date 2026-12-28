import { expect, it } from "vitest";
import { carryOverSettings } from "./oldName";

function storage(entries: Record<string, string>) {
  const kept = new Map(Object.entries(entries));
  const store = {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => void kept.set(key, value),
    removeItem: (key: string) => void kept.delete(key),
  };
  return { kept, store: store as unknown as Storage };
}

it("carries the settings kept under the old name over once", () => {
  const { kept, store } = storage({ "codegraph.theme": "dark", "codegraph.layout": "tree", "cartographer.layout": "web", "codegraph.other": "x" });
  carryOverSettings(store);
  const expected = { "cartographer.theme": "dark", "cartographer.layout": "web", "codegraph.other": "x" };
  expect(Object.fromEntries(kept)).toEqual(expected);
  store.setItem("cartographer.theme", "light");
  carryOverSettings(store);
  expect(store.getItem("cartographer.theme")).toBe("light");
});

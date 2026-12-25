import type { ModelNode } from "../model";

const TESTABLE = new Set(["function", "method", "class", "struct"]);

/**
 * How tall a symbol stands. This decides what "tall" means on every map: the length of its spike
 * in the ring, its size in the web, and how low it sits on the trunk of the tree. People read
 * height as "handle with care", so it weighs dependents (`fanIn`), git `churn`, and missing tests,
 * while dampening ubiquitous utility hubs (`hub`) so loggers don't tower over domain architecture.
 */
export function elevationOf(n: ModelNode): number {
  const fan = Math.log2(1 + Math.max(0, n.fanIn));
  const churnBoost = 0.35 * Math.log2(1 + Math.max(0, n.churn));
  const base = fan + churnBoost;
  if (base <= 0) return 0;
  if (n.hub) return base * 0.32;
  const untestedPenalty = TESTABLE.has(n.kind) && n.tests === 0 && n.fanIn > 0 ? 1.35 : 1.0;
  return base * untestedPenalty;
}

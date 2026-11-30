import type { ModelUsage } from "./host";

/** Most tool steps one agent run takes before it pauses (`agent::MAX_STEPS` in kestrel-core). */
export const MAX_STEPS = 30;

export type RunCost =
  | { kind: "free" }
  /** Average list-price cost of one model call on this model this month, and the run's ceiling. */
  | { kind: "priced"; perStep: number; atMost: number; samples: number }
  /** Paid model with no priced use yet: say so instead of guessing. */
  | { kind: "unknown" };

const isFreeName = (provider: string, model: string) =>
  provider === "ollama" || /[:/]free$/i.test(model) || /^kilo-auto\/free/i.test(model);

/** What a run on `provider`/`model` costs, from this month's real use. Never a guess. */
export function runCost(rows: ModelUsage[], provider: string, model: string): RunCost {
  if (isFreeName(provider, model)) return { kind: "free" };
  const want = model.toLowerCase();
  const hit = rows.filter(
    (r) => r.provider === provider && (r.model.toLowerCase().startsWith(want) || want.startsWith(r.model.toLowerCase())) && r.calls > 0,
  );
  if (hit.length > 0 && hit.every((r) => r.free)) return { kind: "free" };
  const priced = hit.filter((r) => r.costUsd !== null && !r.free);
  const calls = priced.reduce((n, r) => n + r.calls, 0);
  if (calls === 0) return { kind: "unknown" };
  const perStep = priced.reduce((n, r) => n + (r.costUsd ?? 0), 0) / calls;
  return { kind: "priced", perStep, atMost: perStep * MAX_STEPS, samples: calls };
}

const money = (n: number) => (n < 0.01 ? "under 1¢" : n < 1 ? `${Math.round(n * 100)}¢` : `$${n.toFixed(2)}`);

/** One plain line for a run's cost. */
export function describeRunCost(c: RunCost): string {
  if (c.kind === "free") return "Free model: runs cost nothing.";
  if (c.kind === "unknown") return "This model has no use this month yet, so there's no cost to show. It appears after its first run.";
  return `About ${money(c.perStep)} a step on this model this month (list price). A run stops at ${MAX_STEPS} steps: ${money(c.atMost)} at most.`;
}

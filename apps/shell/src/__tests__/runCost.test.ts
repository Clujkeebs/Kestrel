import { describe, expect, it } from "vitest";
import type { ModelUsage } from "../lib/host";
import { describeRunCost, MAX_STEPS, runCost } from "../lib/runCost";

const row = (p: Partial<ModelUsage>): ModelUsage => ({
  provider: "anthropic",
  model: "claude-sonnet-5-5",
  calls: 10,
  inputTokens: 0,
  cachedTokens: 0,
  outputTokens: 0,
  costUsd: 0.5,
  free: false,
  ...p,
});

describe("runCost", () => {
  it("averages this month's real cost per step and caps a run", () => {
    const c = runCost([row({})], "anthropic", "claude-sonnet-5-5");
    expect(c).toEqual({ kind: "priced", perStep: 0.05, atMost: 0.05 * MAX_STEPS, samples: 10 });
    expect(describeRunCost(c)).toContain("5¢ a step");
    expect(describeRunCost(c)).toContain("$1.50 at most");
  });
  it("is free for free models and honest when there's no data", () => {
    expect(runCost([], "kilo", "kilo-auto/free").kind).toBe("free");
    expect(runCost([], "ollama", "llama3").kind).toBe("free");
    expect(runCost([row({ costUsd: null })], "openai", "gpt-6").kind).toBe("unknown");
    expect(runCost([row({ provider: "openai", model: "gpt-6", costUsd: null })], "openai", "gpt-6").kind).toBe("unknown");
  });
});

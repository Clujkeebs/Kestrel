/**
 * Input-token list prices (USD per 1M) used by the Token ROI meter to turn
 * cache hits into dollars. Only models with published prices are listed;
 * anything else still counts tokens but reports $0 saved — never a guess.
 */
const INPUT_PER_M: Record<string, number> = {
  "claude-fable-5-2": 8,
  "claude-fable-5-1": 10,
  "claude-fable-5": 10,
  "claude-opus-5-5": 4,
  "claude-opus-5": 5,
  "claude-opus-4-8": 5,
  "claude-sonnet-5-5": 2,
  "claude-sonnet-5": 2,
  "claude-haiku-5-5": 0.1,
};

/** Cache reads bill at ~10% of the input price on Anthropic. */
const CACHE_READ_RATIO = 0.1;

export function inputPricePerM(model: string): number | null {
  return INPUT_PER_M[model] ?? null;
}

export function cacheSavingsUsd(model: string, cachedTokens: number): number {
  const p = inputPricePerM(model);
  return p === null ? 0 : (cachedTokens * p * (1 - CACHE_READ_RATIO)) / 1_000_000;
}

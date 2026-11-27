/**
 * Defensive rehydration for zustand `persist`. Anything in localStorage may be
 * stale, hand-edited or corrupt; we only accept persisted values whose shape
 * matches the current defaults, so bad data degrades to defaults instead of
 * crashing the shell on boot.
 */
export function shapeOf(v: unknown): string {
  if (Array.isArray(v)) return "array";
  if (v === null) return "null";
  return typeof v;
}

export function safeMerge<T extends object>(persisted: unknown, current: T): T {
  if (!persisted || typeof persisted !== "object" || Array.isArray(persisted)) return current;
  const out: Record<string, unknown> = { ...(current as Record<string, unknown>) };
  for (const [k, def] of Object.entries(current as Record<string, unknown>)) {
    if (typeof def === "function") continue;
    const v = (persisted as Record<string, unknown>)[k];
    if (v === undefined) continue;
    if (shapeOf(v) === shapeOf(def) || (def === null && v !== undefined)) out[k] = v;
  }
  return out as T;
}

export const isFiniteNum = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);

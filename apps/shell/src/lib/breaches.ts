/**
 * Saved logins the last breach check flagged (ids only, never passwords), shared between
 * the Security checkup that runs the check and Passwords & cards that marks the rows.
 * Kept for this session; a fresh check replaces it.
 */
import { useSyncExternalStore } from "react";

let flagged: ReadonlySet<string> = new Set();
const listeners = new Set<() => void>();

export function setBreached(ids: string[]) {
  flagged = new Set(ids);
  listeners.forEach((l) => l());
}

export function useBreached(): ReadonlySet<string> {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => flagged,
  );
}

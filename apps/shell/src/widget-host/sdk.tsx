/**
 * The widget SDK as seen from inside the sandbox. Same API as
 * `src/widget-sdk`, but backed by postMessage snapshots from the shell.
 */
import { useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import type { FromFrame, WidgetState } from "./protocol";
import { onlyTitle } from "./bare";

let state: WidgetState = {
  realm: { name: "", slug: "", color: "#FF5500" },
  accent: "#FF5500",
  clock24: false,
  reduceMotion: false,
  agentStats: { agents: 0, ghostTabs: 0 },
  roi: { savedUsdMonth: 0, efficiencyMultiplier: 1, live: false },
};
const listeners = new Set<() => void>();

export function setState(next: WidgetState) {
  state = next;
  const root = document.documentElement;
  root.style.setProperty("--k-accent", next.accent);
  if (next.look) {
    root.dataset.theme = next.look.theme;
    for (const k of ["surface", "raised", "ink", "mute", "faint"] as const) root.style.setProperty(`--color-${k}`, next.look[k]);
  }
  listeners.forEach((l) => l());
}

export function post(msg: FromFrame) {
  window.parent.postMessage(msg, "*");
}

const useSnap = <T,>(pick: (s: WidgetState) => T): T =>
  useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => pick(state),
  );

export const useRealm = () => useSnap((s) => s.realm);
export const useAccent = () => useSnap((s) => s.accent);
export const useClock24 = () => useSnap((s) => s.clock24);
export const useReducedMotion = () => useSnap((s) => s.reduceMotion);
export const useAgentStats = () => useSnap((s) => s.agentStats);
export const useTokenRoi = () => useSnap((s) => s.roi);

export function useClock(intervalMs = 1000) {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const t = window.setInterval(() => setNow(new Date()), Math.max(250, intervalMs));
    return () => window.clearInterval(t);
  }, [intervalMs]);
  return now;
}

const APP_IDS = ["terminal", "files", "docs", "vault"];
export function openApp(id: string) {
  if (APP_IDS.includes(id)) post({ type: "openApp", id });
}

export function askKestrel(text: string) {
  post({ type: "ask", text: String(text).slice(0, 2000) });
}

// App storage (App Forge windows). Widgets get the same hook, kept in memory only.
let store: Record<string, unknown> = {};
let persistent = false;
const storeListeners = new Set<() => void>();

export function initStorage(data: Record<string, string> | undefined, isApp: boolean) {
  persistent = isApp;
  store = {};
  for (const [k, v] of Object.entries(data ?? {})) {
    try {
      store[k] = JSON.parse(v);
    } catch {
      /* skip corrupt values */
    }
  }
}

// Other apps' data, read-only (a desktop widget showing your inventory total).
const appData: Record<string, Record<string, unknown>> = {};
const asked = new Set<string>();
const appListeners = new Set<() => void>();

export function receiveAppData(app: string, data: Record<string, string>) {
  const parsed: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(data ?? {})) {
    try {
      parsed[k] = JSON.parse(v);
    } catch {
      /* skip corrupt values */
    }
  }
  appData[app] = parsed;
  appListeners.forEach((l) => l());
}

/**
 * Read a value one of your apps saved (read-only), e.g.
 * `const cards = useAppData("CardInventory", "items", [])`. Stays live as the app changes.
 */
const EMPTY: unknown[] = [];

export function useAppData<T>(app: string, key: string, given?: T): T {
  // Called with no fallback (review 136: "Cannot read properties of undefined (reading
  // 'filter')"): a list is what widgets read, so an empty one instead of undefined.
  const fallback = (given === undefined ? EMPTY : given) as T;
  if (!asked.has(app)) {
    asked.add(app);
    post({ type: "readApp", app });
  }
  return useSyncExternalStore(
    (l) => {
      appListeners.add(l);
      return () => appListeners.delete(l);
    },
    () => {
      const d = appData[app];
      if (!d) return fallback;
      if (key in d) return d[key] as T;
      // Asked for a list under a key the app doesn't use: its main list is what was meant
      // (a widget showing nothing because of a key name is worse than any guess).
      if (Array.isArray(fallback)) {
        const list = Object.entries(d).find(([k, v]) => !k.startsWith("__") && Array.isArray(v));
        if (list) return list[1] as T;
      }
      return fallback;
    },
  );
}

/**
 * An app's own totals, exactly as the app shows them at its top: `useAppTotals("Jobs").Owed`
 * → "$1,140.00". Use these for any total an app already shows, so the widget never disagrees.
 */
export function useAppTotals(app: string): Record<string, string> {
  const raw = useAppData<Record<string, unknown>>(app, "__totals", EMPTY_TOTALS);
  // Always text, so `t.Owed.replace(…)` works (review 132: a total saved as a number crashed
  // a widget with "takenIn.replace is not a function").
  return useMemo(() => totalsText(raw), [raw]);
}
/** An app's totals as text: numbers become "$1,234.00"-style text, anything else String(). */
export function totalsText(raw: Record<string, unknown> | null | undefined): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(raw ?? {})) {
    if (v == null) continue;
    out[k] = typeof v === "string" ? v : typeof v === "number" ? (Math.round(v * 100) / 100).toFixed(2) : String(v);
  }
  return out;
}
const EMPTY_TOTALS: Record<string, string> = {};

/** New data from outside (an agent changed it): swap the snapshot, re-render readers. */
export function replaceStorage(data: Record<string, string>) {
  const next: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(data)) {
    try {
      // Keep the same object for unchanged values so readers don't re-render for nothing.
      next[k] = JSON.stringify(store[k]) === v ? store[k] : JSON.parse(v);
    } catch {
      /* skip corrupt values */
    }
  }
  store = next;
  storeListeners.forEach((l) => l());
}

const KEY = /^[A-Za-z0-9_.:-]{1,64}$/;

export function useAppStorage<T>(key: string, initial: T): [T, (next: T | ((prev: T) => T)) => void] {
  if (!KEY.test(key)) throw new Error(`Invalid storage key "${key}" (letters, digits, _-.: up to 64)`);
  const value = useSyncExternalStore(
    (l) => {
      storeListeners.add(l);
      return () => storeListeners.delete(l);
    },
    () => (key in store ? (store[key] as T) : initial),
  );
  const set = (next: T | ((prev: T) => T)) => {
    const prev = (key in store ? store[key] : initial) as T;
    const v = typeof next === "function" ? (next as (p: T) => T)(prev) : next;
    store = { ...store, [key]: v };
    storeListeners.forEach((l) => l());
    if (persistent) post({ type: "store", key, value: v === undefined ? null : JSON.stringify(v) });
  };
  return [value, set];
}

export function WidgetCard({ children, className = "" }: { children: ReactNode; className?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const [bare, setBare] = useState(false);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const check = () => setBare(onlyTitle(el));
    check();
    const mo = new MutationObserver(check);
    mo.observe(el, { childList: true, subtree: true, characterData: true });
    return () => mo.disconnect();
  }, []);
  return (
    <div ref={ref} className={`k-glass rounded-[16px] p-3.5 ${className}`}>
      {children}
      {bare && (
        <div data-k-empty className="text-[12.5px] text-faint">
          Nothing here yet
        </div>
      )}
    </div>
  );
}

/** A small label. Its className is kept (review 103: widgets styled their numbers through it, and
 *  every line came out in the same faint label style). */
export function WidgetLabel({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <div className={`k-label ${className}`}>{children}</div>;
}
export * from "./kit";

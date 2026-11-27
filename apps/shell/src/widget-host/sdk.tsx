/**
 * The widget SDK as seen from inside the sandbox. Same API as
 * `src/widget-sdk`, but backed by postMessage snapshots from the shell.
 */
import { useEffect, useState, useSyncExternalStore, type ReactNode } from "react";
import type { FromFrame, WidgetState } from "./protocol";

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
  document.documentElement.style.setProperty("--k-accent", next.accent);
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

export function WidgetCard({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <div className={`k-glass rounded-[16px] p-3.5 ${className}`}>{children}</div>;
}

export function WidgetLabel({ children }: { children: ReactNode }) {
  return <div className="k-label">{children}</div>;
}

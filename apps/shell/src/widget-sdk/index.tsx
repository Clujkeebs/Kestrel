/**
 * Widget SDK — the ONLY surface that code inside `src/widgets/` may import.
 *
 * The Live Mutation Engine (Sprint 3) writes generated widgets into
 * `src/widgets/`. Keeping their imports funnelled through this stable facade
 * gives us a small, auditable blast radius: a generated widget can read
 * ambient OS state and render, but it cannot reach stores, IPC or the vault.
 */
import { useEffect, useState, type ReactNode } from "react";
import { useGhostTabs } from "../stores/ghostTabStore";
import { useActiveRealm } from "../stores/realmStore";
import { useRoi } from "../stores/roiStore";
import { useSettings } from "../stores/settingsStore";
import { useChat } from "../stores/chatStore";

export interface WidgetDefinition {
  /** Stable id; also the key for the widget's persisted desktop position. */
  id: string;
  name: string;
  component: () => ReactNode;
  /** Initial placement, given the viewport size. */
  defaultPosition: (vw: number, vh: number) => { x: number; y: number };
}

export function useRealm() {
  const r = useActiveRealm();
  return { name: r.name, slug: r.slug, color: r.accentColor };
}

export function useAccent() {
  return useSettings((s) => s.accent);
}

export function useAgentStats() {
  const ghostTabs = useGhostTabs((s) => s.sessions.length);
  const streams = useChat((s) => s.activeStreams);
  return { agents: streams, ghostTabs };
}

export function useTokenRoi() {
  const { savedUsdMonth, efficiencyMultiplier, live } = useRoi();
  return { savedUsdMonth, efficiencyMultiplier, live };
}

export function useClock(intervalMs = 1000) {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const t = window.setInterval(() => setNow(new Date()), intervalMs);
    return () => window.clearInterval(t);
  }, [intervalMs]);
  return now;
}

export function useClock24() {
  return useSettings((s) => s.clock24);
}

export function useReducedMotion() {
  return useSettings((s) => s.reduceMotion);
}

/** Frosted card primitive so generated widgets match the OS by default. */
export function WidgetCard({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <div className={`k-glass rounded-[16px] shadow-[0_18px_50px_rgb(0_0_0/0.45)] ${className}`}>{children}</div>;
}

export function WidgetLabel({ children }: { children: ReactNode }) {
  return <div className="k-label">{children}</div>;
}

/** API parity with the sandbox SDK. Built-in widgets keep this in memory (apps persist via App Forge). */
export function useAppStorage<T>(_key: string, initial: T): [T, (next: T | ((prev: T) => T)) => void] {
  const [v, setV] = useState<T>(initial);
  return [v, (next) => setV((prev) => (typeof next === "function" ? (next as (p: T) => T)(prev) : next))];
}

/** API parity with the sandbox SDK: built-in widgets read nothing from apps (they ship no app). */
export function useAppData<T>(_app: string, _key: string, fallback: T): T {
  return fallback;
}

/** API parity with the sandbox SDK: an app's own totals (none for built-in widgets). */
export function useAppTotals(_app: string): Record<string, string> {
  return {};
}

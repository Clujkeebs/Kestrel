import { create } from "zustand";
import type { GhostEvent } from "@kestrel/protocols";

/** Live background tab sessions, fed by `kestrel:ghost` events from kestrel-core. */
export interface GhostTabSession extends GhostEvent {
  updatedAt: number;
}

interface GhostTabState {
  /** Every session seen this run, newest last. Finished ones stay for Peek history. */
  all: Record<string, GhostTabSession>;
  /** Running sessions only (drives the menu-bar dot and widgets). */
  sessions: GhostTabSession[];
  /** Realm → when a login was last typed into its Browser (asks "Save password?"). */
  offers: Record<string, number>;
  handle: (e: GhostEvent) => void;
  terminateAll: () => number;
}

const running = (all: Record<string, GhostTabSession>) => Object.values(all).filter((s) => s.status === "running");

export const useGhostTabs = create<GhostTabState>()((set, get) => ({
  all: {},
  sessions: [],
  offers: {},
  handle: (e) =>
    set((s) => {
      if (e.status === "offer") return { offers: { ...s.offers, [e.realmId]: Date.now() } };
      const prev = s.all[e.id];
      // Keep the last good Peek frame when an update carries none.
      const next: GhostTabSession = { ...prev, ...e, frame: e.frame ?? prev?.frame ?? null, updatedAt: Date.now() };
      const all = { ...s.all, [e.id]: next };
      const ids = Object.keys(all);
      if (ids.length > 30) delete all[ids[0]!];
      return { all, sessions: running(all) };
    }),
  terminateAll: () => {
    const n = get().sessions.length;
    set((s) => {
      const all = { ...s.all };
      for (const r of running(all)) all[r.id] = { ...r, status: "stopped", updatedAt: Date.now() };
      return { all, sessions: [] };
    });
    return n;
  },
}));

import { create } from "zustand";

export interface GhostTabSession {
  id: string;
  site: string;
  tool: string;
  status: "running" | "paused" | "needs-takeover";
  startedAt: number;
}

/** Populated by the Ghost-Tab worker in Sprint 4. Empty until then. */
interface GhostTabState {
  sessions: GhostTabSession[];
  terminateAll: () => number;
}

export const useGhostTabs = create<GhostTabState>()((set, get) => ({
  sessions: [],
  terminateAll: () => {
    const n = get().sessions.length;
    set({ sessions: [] });
    return n;
  },
}));

import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { TeamAgent } from "@kestrel/protocols";
import { hasHost, teamApi } from "../lib/host";

/**
 * The operator's Kestrel team (kestrel-core owns it) and who the chat is talking to.
 * `activeId` null = Kestrel, the base agent. Which agent you're talking to is a per-device
 * convenience; the team itself follows the account.
 */
interface TeamState {
  agents: TeamAgent[];
  activeId: string | null;
  error: string | null;
  load: () => Promise<void>;
  setActive: (id: string | null) => void;
}

export const useTeam = create<TeamState>()(
  persist(
    (set, get) => ({
      agents: [],
      activeId: null,
      error: null,
      load: async () => {
        if (!hasHost()) return;
        try {
          const agents = await teamApi.list();
          const activeId = agents.some((a) => a.id === get().activeId) ? get().activeId : null;
          set({ agents, activeId, error: null });
        } catch (e) {
          set({ error: e instanceof Error ? e.message : String(e) });
        }
      },
      setActive: (activeId) => set({ activeId }),
    }),
    { name: "kestrel.team", version: 1, partialize: (s) => ({ activeId: s.activeId }) },
  ),
);

export const useActiveAgent = () => useTeam((s) => s.agents.find((a) => a.id === s.activeId) ?? null);

import { create } from "zustand";
import type { GeneratedWidget, Mutation } from "@kestrel/protocols";
import { mutations } from "../lib/host";

/** Mirror of kestrel-core's widget table + mutation history. */
interface MutationState {
  widgets: GeneratedWidget[];
  history: Mutation[];
  load: () => Promise<void>;
  revertLast: () => Promise<string | null>;
  remove: (name: string) => Promise<void>;
}

export const useMutations = create<MutationState>()((set, get) => ({
  widgets: [],
  history: [],
  load: async () => {
    try {
      const [widgets, history] = await Promise.all([mutations.widgets(), mutations.history(50)]);
      set({ widgets, history });
    } catch {
      /* keep what's on screen */
    }
  },
  revertLast: async () => {
    const name = await mutations.revertLast();
    await get().load();
    return name;
  },
  remove: async (name) => {
    await mutations.remove(name);
    await get().load();
  },
}));

export const canRevert = (s: MutationState) => s.history.some((m) => m.status === "applied");

import { create } from "zustand";
import { uid } from "../lib/time";

export interface ChatMessage {
  id: string;
  role: "user" | "assistant" | "system";
  content: string;
  at: number;
}

/**
 * In-memory, per-realm transcript. Sprint 1 streams `kestrel:token` events
 * into `appendDelta`; Sprint 2 persists to the realm's SQLite DB.
 */
interface ChatState {
  byRealm: Record<string, ChatMessage[]>;
  activeStreams: number;
  push: (realm: string, msg: Omit<ChatMessage, "id" | "at">) => void;
  clear: (realm: string) => void;
  cancelAll: () => number;
}

export const useChat = create<ChatState>()((set, get) => ({
  byRealm: {},
  activeStreams: 0,
  push: (realm, msg) =>
    set((s) => ({
      byRealm: { ...s.byRealm, [realm]: [...(s.byRealm[realm] ?? []), { ...msg, id: uid("m_"), at: Date.now() }] },
    })),
  clear: (realm) => set((s) => ({ byRealm: { ...s.byRealm, [realm]: [] } })),
  cancelAll: () => {
    const n = get().activeStreams;
    set({ activeStreams: 0 });
    return n;
  },
}));

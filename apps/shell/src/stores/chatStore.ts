import { create } from "zustand";
import type { ProviderId, TokenEvent } from "@kestrel/protocols";
import { chatCancel, chatStart, killSwitch } from "../lib/host";
import { uid } from "../lib/time";
import { useRoi } from "./roiStore";

export interface ChatMessage {
  id: string;
  role: "user" | "assistant" | "system";
  content: string;
  at: number;
  status?: "streaming" | "done" | "error" | "stopped";
  provider?: ProviderId;
  model?: string;
  usage?: { inputTokens: number; cachedTokens: number; outputTokens: number };
  error?: string;
}

export interface SendOptions {
  provider: ProviderId;
  model: string;
  realmName: string;
  realmRules: string;
}

interface ChatState {
  byRealm: Record<string, ChatMessage[]>;
  /** requestId → where its tokens go. */
  streams: Record<string, { realm: string; messageId: string }>;
  activeStreams: number;
  push: (realm: string, msg: Omit<ChatMessage, "id" | "at">) => string;
  send: (realm: string, text: string, opts: SendOptions) => Promise<void>;
  handleToken: (e: TokenEvent) => void;
  stop: (requestId: string) => void;
  clear: (realm: string) => void;
  cancelAll: () => Promise<number>;
}

const HISTORY_LIMIT = 40;

function patch(s: ChatState, realm: string, id: string, fn: (m: ChatMessage) => ChatMessage) {
  return { byRealm: { ...s.byRealm, [realm]: (s.byRealm[realm] ?? []).map((m) => (m.id === id ? fn(m) : m)) } };
}

/** Per-realm transcript (in memory; Sprint 2 persists to the realm's SQLite DB). */
export const useChat = create<ChatState>()((set, get) => ({
  byRealm: {},
  streams: {},
  activeStreams: 0,

  push: (realm, msg) => {
    const id = uid("m_");
    set((s) => ({ byRealm: { ...s.byRealm, [realm]: [...(s.byRealm[realm] ?? []), { ...msg, id, at: Date.now() }] } }));
    return id;
  },

  send: async (realm, text, opts) => {
    const history = (get().byRealm[realm] ?? [])
      .filter((m) => (m.role === "user" || m.role === "assistant") && m.content.trim() && m.status !== "error")
      .slice(-HISTORY_LIMIT)
      .map((m) => ({ role: m.role as "user" | "assistant", content: m.content }));
    get().push(realm, { role: "user", content: text });
    const messageId = get().push(realm, {
      role: "assistant",
      content: "",
      status: "streaming",
      provider: opts.provider,
      model: opts.model,
    });
    const requestId = uid("req_");
    set((s) => ({ streams: { ...s.streams, [requestId]: { realm, messageId } }, activeStreams: s.activeStreams + 1 }));
    try {
      await chatStart({
        requestId,
        provider: opts.provider,
        model: opts.model,
        realmName: opts.realmName,
        realmRules: opts.realmRules,
        messages: [...history, { role: "user", content: text }],
      });
    } catch (e) {
      get().handleToken({ requestId, delta: "", done: true, error: e instanceof Error ? e.message : String(e) });
    }
  },

  handleToken: (e) => {
    const route = get().streams[e.requestId];
    if (!route) return;
    set((s) => {
      const next = patch(s, route.realm, route.messageId, (m) => ({
        ...m,
        content: m.content + e.delta,
        ...(e.done
          ? {
              status: e.error ? (e.error === "Stopped." ? "stopped" : "error") : "done",
              error: e.error && e.error !== "Stopped." ? e.error : undefined,
              usage: e.usage,
            }
          : {}),
      }));
      if (!e.done) return next;
      const streams = { ...s.streams };
      delete streams[e.requestId];
      return { ...next, streams, activeStreams: Object.keys(streams).length };
    });
    if (e.done && e.usage) {
      const msg = (get().byRealm[route.realm] ?? []).find((m) => m.id === route.messageId);
      if (msg?.model) useRoi.getState().record(msg.model, e.usage);
    }
  },

  stop: (requestId) => void chatCancel(requestId),

  clear: (realm) => set((s) => ({ byRealm: { ...s.byRealm, [realm]: [] } })),

  /** Kill Switch path: Rust cancels every stream; local bubbles are closed too. */
  cancelAll: async () => {
    const { streamsCancelled } = await killSwitch().catch(() => ({ streamsCancelled: 0 }));
    const pending = Object.entries(get().streams);
    for (const [requestId] of pending) get().handleToken({ requestId, delta: "", done: true, error: "Stopped." });
    return Math.max(streamsCancelled, pending.length);
  },
}));

export function activeRequestFor(realm: string): string | null {
  const entry = Object.entries(useChat.getState().streams).find(([, r]) => r.realm === realm);
  return entry?.[0] ?? null;
}

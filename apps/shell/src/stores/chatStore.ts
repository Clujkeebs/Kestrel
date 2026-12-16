import { create } from "zustand";
import type { ApprovalRequest, ProviderId, TokenEvent, ToolEvent } from "@kestrel/protocols";
import { approvalRespond, chatCancel, chatLive, chatStart, hasHost, inServer, killSwitch, realmClear, realmMessages } from "../lib/host";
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
  tools?: ToolEvent[];
  /** The specialist who answered (none = Kestrel itself). */
  agent?: string;
}

export interface SendOptions {
  provider: ProviderId;
  model: string;
  realmId: string;
  /** A specialist on the team (null = Kestrel, the base agent). */
  agentId?: string | null;
  /** Its name, shown on the reply. */
  agentName?: string;
  /** Auto: the server picks the model for each step. */
  auto?: boolean;
}

interface ChatState {
  byRealm: Record<string, ChatMessage[]>;
  /** requestId → where its tokens go. */
  streams: Record<string, { realm: string; messageId: string; realmId?: string }>;
  activeStreams: number;
  approvals: ApprovalRequest[];
  handleTool: (e: ToolEvent) => void;
  handleApproval: (e: ApprovalRequest) => void;
  respond: (approvalId: string, allow: boolean) => void;
  push: (realm: string, msg: Omit<ChatMessage, "id" | "at">) => string;
  send: (realm: string, text: string, opts: SendOptions) => Promise<void>;
  /** Replace a realm's transcript with what kestrel-core has on disk. */
  loadHistory: (realm: string, realmId: string) => Promise<void>;
  /** Spaces whose saved chat (and any reply still running on the server) has been loaded. */
  ready: Record<string, true>;
  handleToken: (e: TokenEvent) => void;
  stop: (requestId: string) => void;
  clear: (realm: string, realmId?: string) => void;
  cancelAll: () => Promise<number>;
}

function patch(s: ChatState, realm: string, id: string, fn: (m: ChatMessage) => ChatMessage) {
  return { byRealm: { ...s.byRealm, [realm]: (s.byRealm[realm] ?? []).map((m) => (m.id === id ? fn(m) : m)) } };
}

const pendingText = new Map<string, string>();
/** When each live reply last got text: a quiet one is checked against the server. */
const lastToken = new Map<string, number>();
let watching: ReturnType<typeof setInterval> | null = null;

/**
 * A reply whose live text stopped arriving (the event stream dropped on a sleepy iPad or a
 * flaky network) catches up from the server instead of sitting empty until a reload.
 */
function watchStreams() {
  if (watching || !inServer()) return;
  watching = setInterval(() => {
    const st = useChat.getState();
    const quiet = Object.entries(st.streams).filter(([id]) => Date.now() - (lastToken.get(id) ?? 0) > 15_000);
    if (Object.keys(st.streams).length === 0) {
      if (watching) clearInterval(watching);
      watching = null;
      return;
    }
    if (quiet.length === 0) return;
    void chatLive().then((live) => {
      for (const [id, route] of quiet) {
        lastToken.set(id, Date.now());
        const l = live.find((x) => x.requestId === id);
        if (l) {
          useChat.setState((s) =>
            patch(s, route.realm, route.messageId, (m) => (l.text.length > m.content.length ? { ...m, content: l.text } : m)),
          );
        } else {
          // It finished while the stream was down: show what was saved.
          useChat.setState((s) => {
            const streams = { ...s.streams };
            delete streams[id];
            return { streams, activeStreams: Object.keys(streams).length };
          });
          lastToken.delete(id);
          if (route.realmId) void useChat.getState().loadHistory(route.realm, route.realmId);
        }
      }
    });
  }, 5_000);
}
/** The transcript without its last exchange when that was this same message and it failed. */
export function withoutFailedTry<M extends { role: string; content: string; status?: string }>(list: M[], text: string): M[] {
  const [asked, reply] = list.slice(-2);
  if (asked?.role === "user" && asked.content.trim() === text.trim() && reply?.role === "assistant" && reply.status === "error")
    return list.slice(0, -2);
  return list;
}

let flushFrame: number | ReturnType<typeof setTimeout> | null = null;

/** Per-realm transcript on screen; the desktop app loads and persists it in kestrel-core's realm DB. */
export const useChat = create<ChatState>()((set, get) => ({
  byRealm: {},
  streams: {},
  ready: {},
  activeStreams: 0,
  approvals: [],

  handleTool: (e) => {
    const route = get().streams[e.requestId];
    if (!route) return;
    set((s) =>
      patch(s, route.realm, route.messageId, (m) => {
        const tools = [...(m.tools ?? [])];
        const i = tools.findIndex((t) => t.callId === e.callId);
        if (i >= 0) tools[i] = e;
        else tools.push(e);
        return { ...m, tools };
      }),
    );
  },

  handleApproval: (e) => {
    if (!get().streams[e.requestId]) return;
    set((s) => ({ approvals: [...s.approvals.filter((a) => a.approvalId !== e.approvalId), e] }));
  },

  respond: (approvalId, allow) => {
    set((s) => ({ approvals: s.approvals.filter((a) => a.approvalId !== approvalId) }));
    void approvalRespond(approvalId, allow).catch(() => {});
  },

  push: (realm, msg) => {
    const id = uid("m_");
    set((s) => ({ byRealm: { ...s.byRealm, [realm]: [...(s.byRealm[realm] ?? []), { ...msg, id, at: Date.now() }] } }));
    return id;
  },

  send: async (realm, text, opts) => {
    // Sent again after it failed (a busy free model): the failed try goes, as it does in the
    // saved history, so the chat shows the message once (review 139: seven copies).
    set((s) => ({ byRealm: { ...s.byRealm, [realm]: withoutFailedTry(s.byRealm[realm] ?? [], text) } }));
    get().push(realm, { role: "user", content: text });
    const messageId = get().push(realm, {
      role: "assistant",
      content: "",
      status: "streaming",
      ...(opts.agentName ? { agent: opts.agentName } : {}),
      provider: opts.provider,
      model: opts.model,
    });
    const requestId = uid("req_");
    set((s) => ({
      streams: { ...s.streams, [requestId]: { realm, messageId, realmId: opts.realmId } },
      activeStreams: s.activeStreams + 1,
    }));
    lastToken.set(requestId, Date.now());
    watchStreams();
    try {
      // Rust assembles history from this realm's database rows — never from UI state.
      await chatStart({
        requestId,
        realmId: opts.realmId,
        provider: opts.provider,
        model: opts.model,
        text,
        agentId: opts.agentId ?? null,
        auto: opts.auto ?? false,
      });
    } catch (e) {
      get().handleToken({ requestId, delta: "", done: true, error: e instanceof Error ? e.message : String(e) });
    }
  },

  handleToken: (raw) => {
    lastToken.set(raw.requestId, Date.now());
    if (raw.done) lastToken.delete(raw.requestId);
    // Text arrives a few characters at a time: gather it and paint once per frame, so a fast
    // stream doesn't re-render the chat dozens of times a second (felt as lag on iPad).
    const key = raw.requestId;
    const flushing = (raw as TokenEvent & { flush?: boolean }).flush === true;
    if (!raw.done && !flushing) {
      pendingText.set(key, (pendingText.get(key) ?? "") + raw.delta);
      if (flushFrame === null) {
        const later = typeof requestAnimationFrame === "function" ? requestAnimationFrame : (f: () => void) => setTimeout(f, 16);
        flushFrame = later(() => {
          flushFrame = null;
          const all = [...pendingText.entries()];
          pendingText.clear();
          for (const [requestId, delta] of all) get().handleToken({ requestId, delta, done: false, flush: true } as TokenEvent);
        });
      }
      return;
    }
    const e = raw.done ? { ...raw, delta: (pendingText.get(key) ?? "") + raw.delta } : raw;
    if (raw.done) pendingText.delete(key);
    const route = get().streams[e.requestId];
    if (!route) return;
    set((s) => {
      const next = patch(s, route.realm, route.messageId, (m) => ({
        ...m,
        content: m.content + e.delta,
        ...(e.done
          ? {
              // A step shown as it was being written but never run (the reply stopped) goes.
              tools: m.tools?.filter((t) => t.status !== "running"),
              status: e.error ? (e.error === "Stopped." ? "stopped" : "error") : "done",
              error: e.error && e.error !== "Stopped." ? e.error : undefined,
              usage: e.usage,
            }
          : {}),
      }));
      if (!e.done) return next;
      const streams = { ...s.streams };
      delete streams[e.requestId];
      return {
        ...next,
        streams,
        activeStreams: Object.keys(streams).length,
        approvals: s.approvals.filter((a) => a.requestId !== e.requestId),
      };
    });
    if (e.done && e.usage) {
      const msg = (get().byRealm[route.realm] ?? []).find((m) => m.id === route.messageId);
      if (msg?.model) useRoi.getState().record(msg.model, e.usage);
    }
  },

  stop: (requestId) => void chatCancel(requestId),

  loadHistory: async (realm, realmId) => {
    if (!hasHost()) return;
    if (Object.values(get().streams).some((r) => r.realm === realm)) {
      set((s) => (s.ready[realm] ? s : { ready: { ...s.ready, [realm]: true } }));
      return; // don't clobber a live stream
    }
    const before = get().byRealm[realm];
    try {
      const rows = await realmMessages(realmId, 200);
      // On a slow network the person may have sent a message while this was loading:
      // never replace a transcript that changed (or started streaming) in the meantime.
      // Still marked ready: a message queued behind this one would otherwise wait forever.
      if (get().byRealm[realm] !== before || Object.values(get().streams).some((r) => r.realm === realm)) {
        set((s) => (s.ready[realm] ? s : { ready: { ...s.ready, [realm]: true } }));
        return;
      }
      const msgs: ChatMessage[] = rows.map((m) => ({
        id: `db_${m.id}`,
        role: m.role,
        content: m.content,
        at: m.at,
        status: m.role === "assistant" ? m.status : undefined,
        provider: (m.provider ?? undefined) as ProviderId | undefined,
        model: m.model ?? undefined,
        usage: m.usage ?? undefined,
        error: m.error ?? undefined,
        tools: m.tools?.length
          ? m.tools.map((t, i) => ({
              requestId: `db_${m.id}`,
              callId: `db_${m.id}_${i}`,
              name: t.name,
              summary: t.summary,
              risk: "read" as const,
              status: t.status,
              output: t.output ?? null,
            }))
          : undefined,
      }));
      set((s) => ({ byRealm: { ...s.byRealm, [realm]: msgs } }));
      // A reply still being written when this page was closed (iPad Safari drops tabs):
      // pick it back up, so it isn't lost and nobody asks again and builds it twice.
      const live = await chatLive();
      // Every approval still waiting, from any space: Today's inbox shows them all.
      for (const l of live)
        for (const a of l.approvals ?? []) set((s) => ({ approvals: [...s.approvals.filter((x) => x.approvalId !== a.approvalId), a] }));
      for (const l of live) {
        if (l.realmId !== realmId || get().streams[l.requestId]) continue;
        const messageId = get().push(realm, { role: "assistant", content: l.text, status: "streaming" });
        set((s) => ({
          streams: { ...s.streams, [l.requestId]: { realm, messageId, realmId } },
          activeStreams: s.activeStreams + 1,
        }));
        lastToken.set(l.requestId, Date.now());
        watchStreams();
      }
    } catch {
      /* keep whatever is on screen */
    }
    set((s) => (s.ready[realm] ? s : { ready: { ...s.ready, [realm]: true } }));
  },

  clear: (realm, realmId) => {
    set((s) => ({ byRealm: { ...s.byRealm, [realm]: [] } }));
    if (realmId && hasHost()) void realmClear(realmId).catch(() => {});
  },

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

import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowUp, Check, ChevronDown, Copy, Square, Trash2, X } from "lucide-react";
import type { ProviderId } from "@kestrel/protocols";
import { openApp } from "../lib/actions";
import { inTauri, MOD } from "../lib/host";
import { Markdown } from "../lib/markdown";
import { activeRequestFor, useChat, type ChatMessage } from "../stores/chatStore";
import { useActiveRealm } from "../stores/realmStore";
import { useSettings } from "../stores/settingsStore";
import { useShell } from "../stores/shellStore";
import { useVault } from "../stores/vaultStore";

const PROVIDER_LABEL: Record<ProviderId, string> = {
  anthropic: "Anthropic",
  openai: "OpenAI",
  google: "Google",
  xai: "xAI",
  ollama: "Ollama (local)",
};
const PROVIDER_ORDER: ProviderId[] = ["anthropic", "openai", "google", "xai", "ollama"];

const SUGGESTIONS = ["Price my last 10 sold comps", "Plan tomorrow around my calendar", "/mutate add a daily profit widget"];

function Orb({ size = 72, live = false }: { size?: number; live?: boolean }) {
  return (
    <div className="relative grid place-items-center" style={{ width: size, height: size }}>
      <span className="absolute inset-0 animate-k-ping rounded-full shadow-[inset_0_0_0_1px_var(--k-accent)]" />
      <span className="absolute inset-[18%] rounded-full bg-accent/10 blur-md" />
      <span className="absolute inset-[22%] rounded-full shadow-[inset_0_0_0_1.5px_color-mix(in_oklab,var(--k-accent)_70%,transparent)]" />
      <span className={`size-[22%] rounded-full bg-accent shadow-[0_0_24px_var(--k-accent)] ${live ? "" : "animate-k-pulse"}`} />
    </div>
  );
}

const fmt = (n: number) => (n >= 1000 ? `${(n / 1000).toFixed(n >= 10_000 ? 0 : 1)}k` : String(n));

function AssistantBubble({ m }: { m: ChatMessage }) {
  const [copied, setCopied] = useState(false);
  const streaming = m.status === "streaming";
  return (
    <div className="group animate-k-fade">
      <div className="mb-1 flex items-center gap-2 text-[10.5px] text-faint">
        <span
          className={`size-[6px] rounded-full ${streaming ? "animate-k-pulse bg-accent" : m.status === "error" ? "bg-danger" : "bg-ghost"}`}
        />
        <span className="font-mono">{m.model ?? "kestrel"}</span>
        {m.usage && (
          <span className="font-mono tabular-nums" title="input · cached · output tokens">
            {fmt(m.usage.inputTokens)} in · {fmt(m.usage.cachedTokens)} cached · {fmt(m.usage.outputTokens)} out
          </span>
        )}
        {m.status === "stopped" && <span>stopped</span>}
        {m.content && !streaming && (
          <button
            aria-label="Copy reply"
            onClick={() => {
              void navigator.clipboard?.writeText(m.content).then(() => {
                setCopied(true);
                window.setTimeout(() => setCopied(false), 1200);
              });
            }}
            className="ml-auto opacity-0 transition-opacity group-hover:opacity-100 hover:text-ink"
          >
            {copied ? <Check className="size-3" /> : <Copy className="size-3" />}
          </button>
        )}
      </div>
      {m.content ? (
        <div className="text-[13px] select-text [&_p]:my-2">
          <Markdown source={m.content} />
          {streaming && <span className="ml-0.5 inline-block h-[13px] w-[6px] translate-y-[2px] animate-k-blink bg-accent" />}
        </div>
      ) : streaming ? (
        <div className="flex gap-1 py-2">
          {[0, 1, 2].map((i) => (
            <span key={i} className="size-[5px] animate-k-pulse rounded-full bg-mute" style={{ animationDelay: `${i * 180}ms` }} />
          ))}
        </div>
      ) : null}
      {m.error && (
        <div className="mt-2 rounded-[9px] bg-danger/10 px-3 py-2 text-[12px] leading-relaxed text-ink/90 shadow-[inset_0_0_0_1px_rgb(255_69_58/0.25)]">
          {m.error}
          {/Vault|key/.test(m.error) && (
            <button className="ml-2 font-medium text-accent hover:underline" onClick={() => openApp("vault", { section: "providers" })}>
              Open Vault
            </button>
          )}
        </div>
      )}
    </div>
  );
}

export function AiDrawer() {
  const open = useShell((s) => s.drawerOpen);
  const realm = useActiveRealm();
  const messages = useChat((s) => s.byRealm[realm.slug]) ?? [];
  const streaming = useChat((s) => Object.values(s.streams).some((r) => r.realm === realm.slug));
  const { aiProvider, aiModels, setAiModel } = useSettings();
  const vault = useVault();
  const [picker, setPicker] = useState(false);
  const [custom, setCustom] = useState("");
  const [draft, setDraft] = useState("");
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const desktop = inTauri();
  const model = aiModels[aiProvider] ?? "";

  const pendingDraft = useShell((s) => s.drawerDraft);
  useEffect(() => {
    if (pendingDraft === null) return;
    const d = useShell.getState().takeDrawerDraft();
    if (d) setDraft(d);
  }, [pendingDraft]);
  useEffect(() => {
    if (open) {
      requestAnimationFrame(() => inputRef.current?.focus());
      void vault.refresh();
    } else setPicker(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  useEffect(() => {
    if (picker) void vault.loadModels(aiProvider);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [picker, aiProvider]);
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    // Stick to the bottom while streaming unless the user scrolled up to read.
    if (el.scrollHeight - el.scrollTop - el.clientHeight < 160) el.scrollTop = el.scrollHeight;
  }, [messages]);
  useEffect(() => {
    const el = inputRef.current;
    if (!el) return;
    el.style.height = "0px";
    el.style.height = Math.min(160, el.scrollHeight) + "px";
  }, [draft]);

  const connected = useMemo(
    () => PROVIDER_ORDER.filter((p) => p === "ollama" || vault.status?.find((s) => s.provider === p)?.hasKey),
    [vault.status],
  );

  const send = (text = draft) => {
    const t = text.trim();
    if (!t || streaming) return;
    setDraft("");
    if (t.startsWith("/mutate")) {
      const chat = useChat.getState();
      chat.push(realm.slug, { role: "user", content: t });
      chat.push(realm.slug, {
        role: "system",
        content:
          "The Live Mutation Engine arrives in Sprint 3 — it will write this as a sandboxed widget in src/widgets/ with a git snapshot and 1-click revert.",
      });
      return;
    }
    if (!model) {
      setPicker(true);
      return;
    }
    void useChat.getState().send(realm.slug, t, { provider: aiProvider, model, realmId: realm.id });
  };

  const stop = () => {
    const id = activeRequestFor(realm.slug);
    if (id) useChat.getState().stop(id);
  };

  const ml = vault.models[aiProvider];

  return (
    <aside
      aria-label="AI Drawer"
      aria-hidden={!open}
      className="k-glass-strong absolute top-[38px] right-2 bottom-2 z-[9500] flex w-[420px] max-w-[calc(100vw-16px)] flex-col overflow-hidden rounded-[16px] shadow-[0_0_0_1px_rgb(0_0_0/0.5),0_24px_80px_rgb(0_0_0/0.6)]"
      style={{
        transform: open ? "none" : "translateX(calc(100% + 16px))",
        visibility: open ? "visible" : "hidden",
        transition: open
          ? "transform 420ms var(--ease-out-quint), visibility 0s"
          : "transform 320ms cubic-bezier(0.4,0,1,1), visibility 0s linear 320ms",
      }}
    >
      {/* Header */}
      <div className="flex h-[46px] shrink-0 items-center gap-2.5 border-b border-white/[0.06] px-3.5">
        <Orb size={18} live={streaming} />
        <div className="min-w-0 flex-1 text-[13px] font-semibold tracking-[-0.01em] text-ink">Kestrel</div>
        <span className="flex h-[20px] items-center gap-1.5 rounded-full bg-white/[0.05] px-2 text-[11px] text-mute shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]">
          <span className="size-[5px] rounded-full bg-realm" />
          {realm.name}
        </span>
        {messages.length > 0 && (
          <button
            aria-label="Clear conversation"
            title="Clear conversation"
            disabled={streaming}
            onClick={() => useChat.getState().clear(realm.slug, realm.id)}
            className="grid size-7 place-items-center rounded-[7px] text-faint transition-colors hover:bg-white/[0.07] hover:text-ink disabled:opacity-30"
          >
            <Trash2 className="size-3.5" />
          </button>
        )}
        <button
          aria-label="Close drawer"
          onClick={() => useShell.getState().setDrawer(false)}
          className="grid size-7 place-items-center rounded-[7px] text-faint transition-colors hover:bg-white/[0.07] hover:text-ink"
        >
          <X className="size-4" />
        </button>
      </div>

      {/* Transcript */}
      <div ref={scrollRef} className="min-h-0 flex-1 overflow-y-auto px-4 py-4">
        {messages.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center text-center">
            <Orb size={84} />
            <div className="mt-6 text-[15px] font-semibold tracking-[-0.015em] text-ink">Hovering. Ready when you are.</div>
            <p className="mt-1.5 max-w-[290px] text-[12px] leading-relaxed text-mute">
              Everything you say here stays inside the <span className="text-ink">{realm.name}</span> realm.
              {desktop
                ? connected.length > 1 || vault.status?.some((s) => s.hasKey && s.provider !== "ollama")
                  ? " Streams straight from your provider through the Rust gateway."
                  : " Connect a provider (or run Ollama locally) and it streams live."
                : " Live streaming runs in the desktop app — this is the browser preview."}
            </p>
            {desktop && !vault.status?.some((s) => s.hasKey && s.provider !== "ollama") && (
              <button className="k-btn mt-4" onClick={() => openApp("vault", { section: "providers" })}>
                Connect a provider
              </button>
            )}
            <div className="mt-8 flex w-full flex-col gap-1.5">
              {SUGGESTIONS.map((s) => (
                <button
                  key={s}
                  onClick={() => {
                    setDraft(s);
                    inputRef.current?.focus();
                  }}
                  className="rounded-[9px] bg-white/[0.03] px-3 py-2 text-left text-[12px] text-ink/75 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.05)] transition-colors hover:bg-white/[0.06] hover:text-ink"
                >
                  {s}
                </button>
              ))}
            </div>
          </div>
        ) : (
          <div className="space-y-4">
            {messages.map((m) =>
              m.role === "user" ? (
                <div key={m.id} className="flex justify-end">
                  <div className="max-w-[85%] animate-k-pop rounded-[14px] rounded-br-[5px] bg-white/[0.08] px-3.5 py-2 text-[13px] leading-relaxed whitespace-pre-wrap text-ink shadow-[inset_0_0_0_1px_rgb(255_255_255/0.06)] select-text">
                    {m.content}
                  </div>
                </div>
              ) : m.role === "assistant" ? (
                <AssistantBubble key={m.id} m={m} />
              ) : (
                <div key={m.id} className="flex animate-k-fade gap-2.5">
                  <span className="mt-[7px] size-[6px] shrink-0 rounded-full bg-ghost" />
                  <div className="text-[12px] leading-relaxed text-mute select-text">{m.content}</div>
                </div>
              ),
            )}
          </div>
        )}
      </div>

      {/* Composer */}
      <div className="shrink-0 p-3 pt-0">
        <div className="rounded-[13px] bg-black/30 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.08)] transition-shadow focus-within:shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--k-accent)_55%,transparent),0_0_0_3px_color-mix(in_oklab,var(--k-accent)_12%,transparent)]">
          <textarea
            ref={inputRef}
            value={draft}
            rows={1}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                send();
              }
            }}
            placeholder={`Ask anything in ${realm.name}…`}
            aria-label="Message"
            className="block w-full resize-none bg-transparent px-3.5 pt-3 pb-1 text-[13px] leading-relaxed text-ink outline-none placeholder:text-faint"
          />
          <div className="relative flex items-center justify-between px-2 pb-2">
            <button
              onClick={() => setPicker((p) => !p)}
              className="flex h-6 max-w-[290px] items-center gap-1 truncate rounded-[6px] px-1.5 font-mono text-[11px] text-mute transition-colors hover:bg-white/[0.06] hover:text-ink"
            >
              <span className="truncate">{model ? `${aiProvider} · ${model}` : "Choose a model"}</span>
              <ChevronDown className="size-3 shrink-0" />
            </button>
            {picker && (
              <div className="k-glass-strong k-shadow-pop absolute bottom-[34px] left-1 flex max-h-[380px] w-[330px] animate-k-drop flex-col overflow-hidden rounded-[11px]">
                <div className="flex gap-1 overflow-x-auto border-b border-white/[0.06] p-1.5">
                  {PROVIDER_ORDER.map((p) => (
                    <button
                      key={p}
                      onClick={() => setAiModel(p, aiModels[p] ?? "")}
                      className={`flex h-6 shrink-0 items-center gap-1.5 rounded-[6px] px-2 text-[11px] transition-colors ${
                        p === aiProvider ? "bg-white/[0.1] text-ink" : "text-faint hover:text-ink"
                      }`}
                    >
                      <span className={`size-[5px] rounded-full ${connected.includes(p) ? "bg-ok" : "bg-ghost"}`} />
                      {PROVIDER_LABEL[p].replace(" (local)", "")}
                    </button>
                  ))}
                </div>
                <div className="min-h-0 flex-1 overflow-y-auto p-1">
                  {!desktop ? (
                    <div className="px-2.5 py-3 text-[11.5px] leading-relaxed text-mute">Model discovery runs in the desktop app.</div>
                  ) : !connected.includes(aiProvider) ? (
                    <div className="px-2.5 py-3 text-[11.5px] leading-relaxed text-mute">
                      No {PROVIDER_LABEL[aiProvider]} key yet.{" "}
                      <button className="text-accent hover:underline" onClick={() => openApp("vault", { section: "providers" })}>
                        Add one in Vault
                      </button>
                    </div>
                  ) : ml?.loading ? (
                    <div className="px-2.5 py-3 text-[11.5px] text-faint">
                      Asking {PROVIDER_LABEL[aiProvider]} which models this key can use…
                    </div>
                  ) : ml?.error ? (
                    <div className="px-2.5 py-3 text-[11.5px] leading-relaxed text-danger">{ml.error}</div>
                  ) : (
                    ml?.list?.map((m) => (
                      <button
                        key={m}
                        onClick={() => {
                          setAiModel(aiProvider, m);
                          setPicker(false);
                        }}
                        className={`flex h-[28px] w-full items-center justify-between rounded-[6px] px-2.5 font-mono text-[11.5px] transition-colors hover:bg-white/[0.07] ${
                          m === model ? "text-accent" : "text-ink/90"
                        }`}
                      >
                        <span className="truncate">{m}</span>
                        {m === model && <Check className="size-3 shrink-0" />}
                      </button>
                    ))
                  )}
                </div>
                <form
                  className="flex gap-1.5 border-t border-white/[0.06] p-1.5"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (custom.trim()) {
                      setAiModel(aiProvider, custom.trim());
                      setCustom("");
                      setPicker(false);
                    }
                  }}
                >
                  <input
                    value={custom}
                    onChange={(e) => setCustom(e.target.value)}
                    placeholder="or type a model id"
                    aria-label="Custom model id"
                    spellCheck={false}
                    className="k-input !h-[26px] font-mono !text-[11px]"
                  />
                  <button type="submit" className="k-btn !h-[26px] shrink-0 !text-[11px]">
                    Use
                  </button>
                </form>
              </div>
            )}
            {streaming ? (
              <button
                aria-label="Stop"
                title="Stop"
                onClick={stop}
                className="grid size-[26px] place-items-center rounded-[8px] bg-white/[0.12] text-ink transition-transform active:scale-95"
              >
                <Square className="size-3" fill="currentColor" />
              </button>
            ) : (
              <button
                aria-label="Send"
                onClick={() => send()}
                disabled={!draft.trim()}
                className="grid size-[26px] place-items-center rounded-[8px] bg-accent text-accent-ink transition-[opacity,transform] active:scale-95 disabled:opacity-25"
              >
                <ArrowUp className="size-3.5" strokeWidth={2.5} />
              </button>
            )}
          </div>
        </div>
        <div className="mt-2 flex items-center justify-between px-1 text-[10.5px] text-faint">
          <span>Enter to send · Shift+Enter for a new line</span>
          <span className="k-kbd">{MOD}J</span>
        </div>
      </div>
    </aside>
  );
}

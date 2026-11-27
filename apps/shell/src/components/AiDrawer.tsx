import { useEffect, useRef, useState } from "react";
import { ArrowUp, ChevronDown, Trash2, X } from "lucide-react";
import { openApp } from "../lib/actions";
import { MOD } from "../lib/host";
import { useChat } from "../stores/chatStore";
import { useActiveRealm } from "../stores/realmStore";
import { useShell } from "../stores/shellStore";

const MODELS = [
  { id: "claude-opus-5-5", name: "Claude Opus 5.5", tier: "Brain" },
  { id: "claude-sonnet-5-5", name: "Claude Sonnet 5.5", tier: "Brain" },
  { id: "claude-haiku-5-5", name: "Claude Haiku 5.5", tier: "Hands" },
  { id: "gpt-6.1-terra", name: "GPT-6.1 Terra", tier: "Brain" },
  { id: "gemini", name: "Gemini", tier: "Long context" },
  { id: "grok", name: "Grok", tier: "Realtime" },
  { id: "local:ollama", name: "Ollama (local)", tier: "$0" },
];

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

export function AiDrawer() {
  const open = useShell((s) => s.drawerOpen);
  const realm = useActiveRealm();
  const messages = useChat((s) => s.byRealm[realm.slug]) ?? [];
  const [model, setModel] = useState(realm.defaultBrainModel);
  const [picker, setPicker] = useState(false);
  const [draft, setDraft] = useState("");
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => setModel(realm.defaultBrainModel), [realm.slug, realm.defaultBrainModel]);
  useEffect(() => {
    if (open) requestAnimationFrame(() => inputRef.current?.focus());
    else setPicker(false);
  }, [open]);
  useEffect(() => {
    scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight, behavior: "smooth" });
  }, [messages.length]);
  useEffect(() => {
    const el = inputRef.current;
    if (!el) return;
    el.style.height = "0px";
    el.style.height = Math.min(160, el.scrollHeight) + "px";
  }, [draft]);

  const current = MODELS.find((m) => m.id === model) ?? { id: model, name: model, tier: "" };

  const send = (text = draft) => {
    const t = text.trim();
    if (!t) return;
    const { push } = useChat.getState();
    push(realm.slug, { role: "user", content: t });
    push(realm.slug, {
      role: "system",
      content: t.startsWith("/mutate")
        ? "The Live Mutation Engine arrives in Sprint 3 — it will write this as a sandboxed widget in src/widgets/ with a git snapshot and 1-click revert."
        : `No provider is connected yet, so nothing was sent. The Rust gateway streams ${current.name} token-by-token starting in Sprint 1.`,
    });
    setDraft("");
  };

  return (
    <aside
      aria-label="AI Drawer"
      aria-hidden={!open}
      className="k-glass-strong absolute top-[38px] right-2 bottom-2 z-[9500] flex w-[400px] max-w-[calc(100vw-16px)] flex-col overflow-hidden rounded-[16px] shadow-[0_0_0_1px_rgb(0_0_0/0.5),0_24px_80px_rgb(0_0_0/0.6)]"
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
        <Orb size={18} live={open} />
        <div className="min-w-0 flex-1">
          <div className="text-[13px] font-semibold tracking-[-0.01em] text-ink">Kestrel</div>
        </div>
        <span className="flex h-[20px] items-center gap-1.5 rounded-full bg-white/[0.05] px-2 text-[11px] text-mute shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]">
          <span className="size-[5px] rounded-full bg-realm" />
          {realm.name}
        </span>
        {messages.length > 0 && (
          <button
            aria-label="Clear conversation"
            title="Clear conversation"
            onClick={() => useChat.getState().clear(realm.slug)}
            className="grid size-7 place-items-center rounded-[7px] text-faint transition-colors hover:bg-white/[0.07] hover:text-ink"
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
            <p className="mt-1.5 max-w-[280px] text-[12px] leading-relaxed text-mute">
              Everything you say here stays inside the <span className="text-ink">{realm.name}</span> realm. Connect a provider and the Rust
              gateway streams it live.
            </p>
            <button className="k-btn mt-4" onClick={() => openApp("vault", { section: "providers" })}>
              Connect a provider
            </button>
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
          <div className="space-y-3">
            {messages.map((m) =>
              m.role === "user" ? (
                <div key={m.id} className="flex justify-end">
                  <div className="max-w-[85%] animate-k-pop rounded-[14px] rounded-br-[5px] bg-white/[0.08] px-3.5 py-2 text-[13px] leading-relaxed whitespace-pre-wrap text-ink shadow-[inset_0_0_0_1px_rgb(255_255_255/0.06)] select-text">
                    {m.content}
                  </div>
                </div>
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
              if (e.key === "Enter" && !e.shiftKey) {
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
              className="flex h-6 items-center gap-1 rounded-[6px] px-1.5 text-[11.5px] text-mute transition-colors hover:bg-white/[0.06] hover:text-ink"
            >
              {current.name}
              <ChevronDown className="size-3" />
            </button>
            {picker && (
              <div className="k-glass-strong k-shadow-pop absolute bottom-[34px] left-1 w-[230px] animate-k-drop rounded-[10px] p-1">
                {MODELS.map((m) => (
                  <button
                    key={m.id}
                    onClick={() => {
                      setModel(m.id);
                      setPicker(false);
                    }}
                    className={`flex h-[28px] w-full items-center justify-between rounded-[6px] px-2.5 text-[12px] transition-colors hover:bg-white/[0.07] ${
                      m.id === model ? "text-accent" : "text-ink/90"
                    }`}
                  >
                    {m.name}
                    <span className="text-[10.5px] text-faint">{m.tier}</span>
                  </button>
                ))}
              </div>
            )}
            <button
              aria-label="Send"
              onClick={() => send()}
              disabled={!draft.trim()}
              className="grid size-[26px] place-items-center rounded-[8px] bg-accent text-accent-ink transition-[opacity,transform] active:scale-95 disabled:opacity-25"
            >
              <ArrowUp className="size-3.5" strokeWidth={2.5} />
            </button>
          </div>
        </div>
        <div className="mt-2 flex items-center justify-between px-1 text-[10.5px] text-faint">
          <span>
            brain <span className="font-mono text-mute">{realm.defaultBrainModel}</span> · hands{" "}
            <span className="font-mono text-mute">{realm.defaultHandsModel}</span>
          </span>
          <span className="k-kbd">{MOD}J</span>
        </div>
      </div>
    </aside>
  );
}

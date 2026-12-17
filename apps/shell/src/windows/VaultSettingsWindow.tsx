import { useEffect, useState, type ReactNode } from "react";
import {
  Brain,
  Check,
  Info,
  KeyRound,
  Layers,
  Lock,
  Palette,
  ShieldCheck,
  Sprout,
  Shapes,
  RefreshCw,
  Plug,
  ScrollText,
  UserRound,
  Scale,
  UsersRound,
  LockKeyhole,
  Store,
  Plus,
} from "lucide-react";
import type { ProviderId, VaultProviderStatus } from "@kestrel/protocols";
import type { AppProps } from "../apps/types";
import { KestrelGlyph } from "../components/KestrelGlyph";
import { switchRealm } from "../lib/actions";
import { AUTONOMY } from "../lib/autonomy";
import { ACCENT_PRESETS, inkFor, normalizeHex } from "../lib/color";
import { fetchBootInfo, hasHost, inServer, MOD, openrouterSignIn, usageMonth, type ModelUsage } from "../lib/host";
import { AccountPane } from "./AccountPane";
import { LookPane } from "./LookPane";
import { RulesPane } from "./RulesPane";
import { TeamPane } from "./TeamPane";
import { formatUptime } from "../lib/time";
import { useRealms } from "../stores/realmStore";
import { useSettings } from "../stores/settingsStore";
import { useShell } from "../stores/shellStore";
import { useVault } from "../stores/vaultStore";
import { useAppearance } from "../stores/appearanceStore";
import { MemoryPane } from "./MemoryPane";
import { SeedsPane } from "./SeedsPane";
import { ConnectClaude } from "./AccountPane";
import { SyncPane } from "./SyncPane";
import { ConnectionsPane } from "./ConnectionsPane";
import { ActivityPane } from "./ActivityPane";
import { BudgetRow } from "./BudgetRow";
import { WidgetHistoryPane } from "./WidgetHistoryPane";
import { UpdatePanel } from "./UpdatePanel";
import { WalletPane } from "./WalletPane";
import { GalleryPane } from "./GalleryPane";
import { listFeedback, sendFeedback, serverMe, type Feedback } from "../lib/server";

type Section =
  | "account"
  | "providers"
  | "wallet"
  | "gallery"
  | "rules"
  | "team"
  | "connections"
  | "realms"
  | "memory"
  | "activity"
  | "widgets"
  | "sync"
  | "seeds"
  | "appearance"
  | "about";

const ALL_SECTIONS: { id: Section; label: string; icon: typeof KeyRound; group: string }[] = [
  { id: "account", label: "Account", icon: UserRound, group: "You" },
  { id: "appearance", label: "Appearance", icon: Palette, group: "You" },
  { id: "wallet", label: "Passwords & cards", icon: LockKeyhole, group: "You" },
  { id: "providers", label: "AI models", icon: KeyRound, group: "Kestrel" },
  { id: "realms", label: "Spaces", icon: Layers, group: "Kestrel" },
  { id: "rules", label: "Rules", icon: Scale, group: "Kestrel" },
  { id: "team", label: "Team", icon: UsersRound, group: "Kestrel" },
  { id: "memory", label: "Memory", icon: Brain, group: "Kestrel" },
  { id: "connections", label: "Connections", icon: Plug, group: "More" },
  { id: "gallery", label: "Gallery", icon: Store, group: "More" },
  { id: "activity", label: "Activity", icon: ScrollText, group: "More" },
  { id: "widgets", label: "Widget history", icon: Shapes, group: "More" },
  { id: "sync", label: "Sync", icon: RefreshCw, group: "More" },
  { id: "seeds", label: "Export & import", icon: Sprout, group: "More" },
  { id: "about", label: "About", icon: Info, group: "More" },
];

/** On a server there's no folder to sync (the data already lives there); on a desktop there's no account. */
const SECTIONS = ALL_SECTIONS.filter((x) => (inServer() ? x.id !== "sync" : x.id !== "account" && x.id !== "gallery"));

const ALL_PROVIDERS: { id: ProviderId; name: string; models: string; placeholder: string; local?: boolean }[] = [
  { id: "anthropic", name: "Anthropic", models: "Claude Opus · Sonnet · Haiku 5.5", placeholder: "sk-ant-…" },
  { id: "openai", name: "OpenAI", models: "GPT-6.1 Sol · Terra", placeholder: "sk-…" },
  { id: "google", name: "Google", models: "Gemini", placeholder: "AIza…" },
  { id: "xai", name: "xAI", models: "Grok", placeholder: "xai-…" },
  { id: "kilo", name: "Free models (Kilo)", models: "Free models, no key needed · more with a Kilo key", placeholder: "Your Kilo API key" },
  { id: "openrouter", name: "OpenRouter", models: "Claude, GPT, Gemini, Grok… one account", placeholder: "sk-or-…" },
  { id: "ollama", name: "Ollama", models: "Local open-weights · $0", placeholder: "http://localhost:11434", local: true },
];

/** Kilo first (free, no key needed), then OpenRouter (one sign-in for every big model). A server has no local Ollama. */
const FIRST: ProviderId[] = ["kilo", "openrouter"];
const PROVIDERS = [
  ...FIRST.map((id) => ALL_PROVIDERS.find((p) => p.id === id)!),
  ...ALL_PROVIDERS.filter((p) => !FIRST.includes(p.id)),
].filter((p) => !(inServer() && p.id === "ollama"));

function SectionHeader({ title, sub }: { title: string; sub: ReactNode }) {
  return (
    <header className="mb-5">
      <h2 className="text-[17px] font-semibold tracking-[-0.015em] text-ink">{title}</h2>
      <p className="mt-1 max-w-[520px] text-[12.5px] leading-relaxed text-mute">{sub}</p>
    </header>
  );
}

function Toggle({ on, onChange, label }: { on: boolean; onChange: (v: boolean) => void; label: string }) {
  return (
    <button
      role="switch"
      aria-checked={on}
      aria-label={label}
      onClick={() => onChange(!on)}
      // A real switch: the knob stays inside the track, and a finger has room to hit it.
      className={`relative h-[24px] w-[42px] shrink-0 rounded-full transition-colors duration-200 before:absolute before:-inset-2.5 before:content-[''] ${on ? "bg-accent" : "bg-white/[0.14]"}`}
    >
      <span
        className={`absolute top-[2px] left-0 size-[20px] rounded-full bg-[#fff] shadow-[0_1px_3px_rgb(0_0_0/0.4)] transition-transform duration-200 ease-out-quint ${
          on ? "translate-x-[20px]" : "translate-x-[2px]"
        }`}
      />
    </button>
  );
}

function Row({ title, sub, children }: { title: string; sub?: string; children: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-6 py-3">
      <div>
        <div className="text-[12.5px] font-medium text-ink">{title}</div>
        {sub && <div className="mt-0.5 text-[11.5px] text-faint">{sub}</div>}
      </div>
      {children}
    </div>
  );
}

function ProviderRow({ p, status, first }: { p: (typeof PROVIDERS)[number]; status?: VaultProviderStatus; first: boolean }) {
  const { setKey, remove, models } = useVault();
  const [draft, setDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const desktop = hasHost();
  const ml = models[p.id];
  const freeTier = p.id === "kilo" && !status?.hasKey;
  const connected = p.local || freeTier ? true : !!status?.hasKey;

  const save = async () => {
    const value = draft;
    // Clear the field immediately so the secret doesn't linger in the DOM.
    setDraft("");
    setBusy(true);
    setErr(null);
    try {
      await setKey(p.id, value);
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className={`px-4 py-3.5 ${first ? "" : "border-t border-white/[0.05]"}`}>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <div className="grid size-8 shrink-0 place-items-center rounded-[8px] bg-white/[0.05] text-[12px] font-semibold text-ink shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]">
          {p.name[0]}
        </div>
        <div className="w-[150px] shrink-0 max-sm:min-w-0 max-sm:flex-1">
          <div className="text-[12.5px] font-medium text-ink">{p.name}</div>
          <div className="truncate text-[11px] text-faint">{p.models}</div>
        </div>
        <form
          className="flex min-w-[240px] flex-1 items-center gap-2 max-sm:basis-full"
          onSubmit={(e) => {
            e.preventDefault();
            if (draft.trim()) void save();
          }}
        >
          <input
            disabled={!desktop || busy}
            type={p.local ? "url" : "password"}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            placeholder={
              !desktop
                ? "Desktop app only"
                : p.local
                  ? (status?.endpoint ?? p.placeholder)
                  : status?.masked
                    ? `Stored · ${status.masked}`
                    : p.placeholder
            }
            aria-label={`${p.name} ${p.local ? "endpoint" : "API key"}`}
            autoComplete="off"
            spellCheck={false}
            className="k-input !h-[30px] flex-1 font-mono !text-[11.5px]"
          />
          <button type="submit" disabled={!desktop || busy || !draft.trim()} className="k-btn k-btn-accent !h-[30px] shrink-0">
            {busy ? "Saving…" : p.local ? "Set" : status?.hasKey ? "Replace" : "Save"}
          </button>
          {p.id === "openrouter" && inServer() && !status?.hasKey && (
            // One tap instead of a key: OpenRouter's own sign-in hands Kestrel a key you control.
            <button
              type="button"
              className="k-btn !h-[30px] shrink-0"
              onClick={() =>
                void openrouterSignIn()
                  .then((url) => {
                    window.open(url, "_blank");
                    const back = () => {
                      window.removeEventListener("focus", back);
                      setTimeout(() => void useVault.getState().refresh(), 500);
                    };
                    window.addEventListener("focus", back);
                  })
                  .catch((e) => setErr(e instanceof Error ? e.message : String(e)))
              }
            >
              Sign in
            </button>
          )}
        </form>
        <span className={`flex w-[96px] shrink-0 items-center justify-end gap-1.5 text-[11px] ${connected ? "text-ink/80" : "text-faint"}`}>
          <span className={`size-1.5 rounded-full ${connected ? "bg-ok shadow-[0_0_6px_var(--color-ok)]" : "bg-ghost"}`} />
          {p.local ? "Local" : freeTier ? "Free · no key" : connected ? "Connected" : "Not connected"}
        </span>
      </div>
      {(err || status?.error || (connected && desktop)) && (
        <div className="mt-2 flex items-center gap-3 pl-12 text-[11px]">
          {err || status?.error ? (
            <span className="text-danger">{err ?? status?.error}</span>
          ) : ml?.loading ? (
            <span className="text-faint">Checking models…</span>
          ) : ml?.error ? (
            <span className="text-danger">{ml.error}</span>
          ) : ml?.list ? (
            <span className="text-mute">
              {ml.list.length} model{ml.list.length === 1 ? "" : "s"} available
            </span>
          ) : null}
          {connected && desktop && (
            <button
              className="text-faint underline-offset-2 hover:text-ink hover:underline"
              onClick={() => void useVault.getState().loadModels(p.id, true)}
            >
              Test connection
            </button>
          )}
          {!p.local && status?.hasKey && desktop && (
            <button className="text-faint underline-offset-2 hover:text-danger hover:underline" onClick={() => void remove(p.id)}>
              Remove key
            </button>
          )}
        </div>
      )}
    </div>
  );
}

const usd = (n: number) => "$" + n.toFixed(2);

/** This month's use, per model: what it cost at list prices, or "Free". Never a guess. */
function UsageMeter() {
  const [rows, setRows] = useState<ModelUsage[] | null>(null);
  useEffect(() => {
    void usageMonth()
      .then(setRows)
      .catch(() => setRows([]));
  }, []);
  if (!rows || rows.length === 0) return null;
  // Every free model is one row: "Free model".
  const free = rows.filter((r) => r.free);
  const merged: ModelUsage[] = [
    ...rows.filter((r) => !r.free),
    ...(free.length
      ? [
          free.reduce((a, r) => ({
            ...a,
            calls: a.calls + r.calls,
            inputTokens: a.inputTokens + r.inputTokens,
            cachedTokens: a.cachedTokens + r.cachedTokens,
            outputTokens: a.outputTokens + r.outputTokens,
          })),
        ]
      : []),
  ];
  const total = rows.reduce((n, r) => n + (r.costUsd ?? 0), 0);
  const unknown = rows.some((r) => r.costUsd === null);
  return (
    <div className="mb-4 rounded-[12px] bg-white/[0.03] p-3.5 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]" data-testid="usage-meter">
      <div className="flex items-baseline gap-2">
        <span className="k-label">This month</span>
        <span className="ml-auto font-mono text-[15px] text-ink tabular-nums">{usd(total)}</span>
        {unknown && <span className="text-[11px] text-faint">+ models without a published price</span>}
      </div>
      <ul className="mt-2 space-y-1">
        {merged.slice(0, 6).map((r) => (
          <li key={r.provider + r.model} className="flex items-center gap-2 text-[12px]">
            <span className="min-w-0 flex-1 truncate text-mute">{r.free ? "Free model" : r.model}</span>
            <span className="font-mono text-[11px] text-faint tabular-nums">
              {r.calls} {r.calls === 1 ? "reply" : "replies"}
            </span>
            <span className="w-[64px] text-right font-mono text-[12px] text-ink tabular-nums">
              {r.free ? "Free" : r.costUsd === null ? "—" : usd(r.costUsd)}
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** What Auto can reach for each kind of step, given the keys connected here. */
function AutoCoverage({ has }: { has: (id: string) => boolean }) {
  const or = has("openrouter");
  const rows: [string, string][] = [
    ["Chores", "the free model"],
    ["Writing", has("anthropic") || or ? "Claude Haiku" : has("openai") ? "GPT mini" : "the free model"],
    ["Code and planning", has("anthropic") || or ? "Claude Opus" : has("openai") ? "GPT" : has("xai") ? "Grok" : "the free model"],
    ["Research", or ? "Gemini (via OpenRouter)" : has("anthropic") ? "Claude Sonnet" : has("openai") ? "GPT" : "the free model"],
  ];
  return (
    <div className="mb-4 rounded-[12px] bg-white/[0.03] p-3.5 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]" data-testid="auto-coverage">
      <div className="k-label">Auto picks, with what you've connected</div>
      <ul className="mt-2 grid grid-cols-2 gap-x-4 gap-y-1 text-[12px]">
        {rows.map(([job, model]) => (
          <li key={job} className="flex justify-between gap-2">
            <span className="text-mute">{job}</span>
            <span className="text-right text-ink">{model}</span>
          </li>
        ))}
      </ul>
      {!or && (
        <p className="mt-2 text-[11.5px] leading-snug text-faint">
          One OpenRouter sign-in (below) gives Auto Claude, Gemini and GPT together, paid per use.
        </p>
      )}
    </div>
  );
}

function Providers() {
  const { status, error, refresh } = useVault();
  useEffect(() => {
    void refresh();
  }, [refresh]);
  return (
    <>
      <SectionHeader
        title="AI models"
        sub={
          inServer()
            ? "The free models work without a key. Add your own key for other models or higher limits: it's encrypted on your Kestrel server, only sent to that provider, and this page only ever sees a masked preview."
            : "Bring any model. Keys go straight into your computer's keychain — never into the page, logs or browser storage. This page only ever sees a masked preview. The free models work without a key."
        }
      />
      {inServer() && <UseClaude />}
      {!hasHost() ? (
        <div className="mb-4 flex items-start gap-3 rounded-[10px] bg-accent/[0.07] px-3.5 py-3 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--k-accent)_22%,transparent)]">
          <Lock className="mt-0.5 size-4 shrink-0 text-accent" />
          <div className="text-[12px] leading-relaxed text-ink/85">
            <span className="font-medium text-ink">This is the browser preview.</span> Keys can only be stored by the desktop app, which
            talks to your OS keychain. Run <span className="font-mono text-ink">pnpm tauri dev</span> or install Kestrel to connect a
            provider.
          </div>
        </div>
      ) : error ? (
        <div className="mb-4 rounded-[10px] bg-danger/10 px-3.5 py-3 text-[12px] text-danger">{error}</div>
      ) : null}
      {inServer() && <AutoCoverage has={(id) => !!status?.find((s) => s.provider === id)?.hasKey} />}
      <UsageMeter />
      <div className="overflow-hidden rounded-[12px] bg-black/20 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]">
        {PROVIDERS.map((p, i) => (
          <ProviderRow key={p.id} p={p} first={i === 0} status={status?.find((s) => s.provider === p.id)} />
        ))}
      </div>
      <p className="mt-3 flex items-center gap-1.5 text-[11px] text-faint">
        <ShieldCheck className="size-3.5" />
        {inServer()
          ? "Encrypted at rest on your server, per account. Remove a key here at any time."
          : "Stored in your OS keychain under “sh.kestrel.os”. Remove a key here or in your keychain app at any time."}
      </p>
    </>
  );
}

const REALM_COLORS = ["#FF5500", "#CCFF00", "#7FE7FF", "#E9E4D8", "#FF3B30", "#B48CFF"];

function NewRealm() {
  const createRealm = useRealms((s) => s.createRealm);
  const [name, setName] = useState("");
  const [rules, setRules] = useState("");
  const [color, setColor] = useState(REALM_COLORS[1]!);
  const [busy, setBusy] = useState(false);
  // A button until they want a new space; the form opens fresh each time.
  const [open, setOpen] = useState(false);
  if (!open)
    return (
      <button className="k-btn" onClick={() => setOpen(true)}>
        <Plus className="size-3.5" /> New space
      </button>
    );
  return (
    <form
      className="rounded-[12px] bg-black/20 p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.05)]"
      onSubmit={async (e) => {
        e.preventDefault();
        if (!name.trim()) return;
        setBusy(true);
        const r = await createRealm(name, rules, color);
        setBusy(false);
        if (r) {
          setName("");
          setRules("");
          setOpen(false);
          switchRealm(r.slug);
        }
      }}
    >
      <div className="mb-3 flex items-center gap-3">
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="Name — e.g. Card shop"
          autoFocus
          aria-label="New space name"
          maxLength={40}
          className="k-input flex-1"
        />
        <div className="flex gap-1.5" role="radiogroup" aria-label="Space color">
          {REALM_COLORS.map((c) => (
            <button
              key={c}
              type="button"
              role="radio"
              aria-checked={color === c}
              aria-label={c}
              onClick={() => setColor(c)}
              className="size-[18px] rounded-full transition-transform hover:scale-110"
              style={{ background: c, boxShadow: color === c ? `0 0 0 2px var(--color-surface), 0 0 0 3.5px ${c}` : undefined }}
            />
          ))}
        </div>
      </div>
      <textarea
        value={rules}
        onChange={(e) => setRules(e.target.value)}
        rows={2}
        placeholder="How should Kestrel act in this space? (optional)"
        aria-label="New space rules"
        className="k-input !h-auto resize-none !py-2 leading-relaxed"
      />
      <div className="mt-3 flex justify-end gap-2">
        <button type="button" className="k-btn" onClick={() => setOpen(false)}>
          Cancel
        </button>
        <button type="submit" disabled={busy || !name.trim()} className="k-btn k-btn-accent">
          {busy ? "Creating…" : "Create space"}
        </button>
      </div>
    </form>
  );
}

function Realms() {
  const { realms, activeSlug, updateRealm, deleteRealm, fromCore, error } = useRealms();
  const [confirm, setConfirm] = useState<string | null>(null);
  return (
    <>
      <SectionHeader
        title="Spaces"
        sub="Separate spaces for separate parts of your life — a business, school, a side project. Each keeps its own chats, memory, rules and sign-ins. Nothing crosses unless you bridge it."
      />
      <p className="-mt-3 mb-4 flex items-center gap-1.5 text-[11px] text-faint">
        <ShieldCheck className="size-3.5" />
        {fromCore
          ? "Saved in your account. Kestrel only ever sees the chats of the space you're in."
          : "Browser preview: realms are stored locally. The desktop app keeps them in kestrel-core's database."}
      </p>
      {error && <div className="mb-3 rounded-[10px] bg-danger/10 px-3.5 py-2.5 text-[12px] text-danger">{error}</div>}
      <div className="space-y-3">
        {realms.map((r) => {
          const active = r.slug === activeSlug;
          return (
            <div
              key={r.id}
              className={`rounded-[12px] p-4 transition-shadow ${
                active
                  ? "bg-white/[0.04] shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.1)]"
                  : "bg-black/20 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.05)]"
              }`}
            >
              <div className="mb-3 flex items-center gap-3">
                <span className="size-2.5 rounded-full" style={{ background: r.accentColor, boxShadow: `0 0 12px ${r.accentColor}66` }} />
                <span className="text-[13px] font-medium text-ink">{r.name}</span>
                <span className="ml-auto flex items-center gap-2">
                  {fromCore && realms.length > 1 && (
                    <button
                      className={`k-btn !h-6 !text-[11px] ${confirm === r.slug ? "!bg-danger/20 !text-danger" : ""}`}
                      onBlur={() => setConfirm(null)}
                      onClick={() => {
                        if (confirm === r.slug) {
                          setConfirm(null);
                          void deleteRealm(r.slug);
                        } else setConfirm(r.slug);
                      }}
                    >
                      {confirm === r.slug ? "Delete space + history?" : "Delete"}
                    </button>
                  )}
                  {active ? (
                    <span className="flex h-6 items-center gap-1 rounded-[6px] bg-accent/15 px-2 text-[11px] font-medium text-accent">
                      <Check className="size-3" /> Active
                    </span>
                  ) : (
                    <button className="k-btn !h-6 !text-[11px]" onClick={() => switchRealm(r.slug)}>
                      Switch
                    </button>
                  )}
                </span>
              </div>
              <label className="k-label mb-1.5 block">What Kestrel should know here</label>
              <textarea
                value={r.systemRules}
                onChange={(e) => updateRealm(r.slug, { systemRules: e.target.value })}
                rows={2}
                aria-label="System rules"
                placeholder="e.g. This is my card shop. Prices in USD. Write like me: short and friendly."
                className="k-input !h-auto resize-none !py-2 leading-relaxed"
              />
              <div className="mt-3 flex items-center justify-between gap-3">
                <span className="k-label">Safety</span>
                <div
                  role="radiogroup"
                  aria-label={`${r.name} autonomy`}
                  className="flex rounded-[8px] bg-black/30 p-[3px] shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.05)]"
                >
                  {AUTONOMY.map((o) => (
                    <button
                      key={o.id}
                      role="radio"
                      aria-checked={r.autonomy === o.id}
                      title={o.blurb}
                      onClick={() => updateRealm(r.slug, { autonomy: o.id })}
                      className={`h-6 rounded-[6px] px-2.5 text-[11px] font-medium transition-colors ${
                        r.autonomy === o.id ? "bg-white/[0.1] text-ink" : "text-faint hover:text-mute"
                      }`}
                    >
                      {o.label}
                    </button>
                  ))}
                </div>
              </div>
              {fromCore && <BudgetRow realmId={r.id} name={r.name} />}
              {(r.defaultBrainModel !== "auto" || r.defaultHandsModel !== "auto") && (
                <div className="mt-2 text-[10.5px] text-faint">
                  Thinking: {r.defaultBrainModel} · Doing: {r.defaultHandsModel}
                </div>
              )}
            </div>
          );
        })}
        <NewRealm />
      </div>
    </>
  );
}

function Appearance() {
  const s = useSettings();
  const [hex, setHex] = useState(s.accent);
  useEffect(() => setHex(s.accent), [s.accent]);
  return (
    <>
      <SectionHeader
        title="Appearance"
        sub="Make Kestrel yours: describe a look and Kestrel applies it, or set it by hand. Every change follows your account and can be undone."
      />
      <LookPane />
      <div className="k-label mb-2.5">Accent</div>
      <div className="mb-3 flex flex-wrap gap-2.5">
        {/* A color Kestrel or the hex box set shows as the one in use, not as "none of these". */}
        {!ACCENT_PRESETS.some((p) => p.hex === s.accent.toUpperCase()) && (
          <span className="flex items-center gap-2.5 rounded-[10px] bg-white/[0.07] py-2 pr-3.5 pl-2.5 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.14)]">
            <span
              className="grid size-5 place-items-center rounded-full"
              style={{ background: s.accent, boxShadow: `0 0 0 2px var(--color-surface), 0 0 0 3.5px ${s.accent}` }}
            >
              <Check className="size-3" style={{ color: inkFor(s.accent) }} strokeWidth={3} />
            </span>
            <span className="text-[12px] text-ink/90">Your color</span>
          </span>
        )}
        {ACCENT_PRESETS.map((p) => {
          const on = s.accent.toUpperCase() === p.hex;
          return (
            <button
              key={p.hex}
              onClick={() =>
                hasHost() ? void useAppearance.getState().change({ accent: p.hex }, `Accent: ${p.name}`) : s.setAccent(p.hex)
              }
              className={`group flex items-center gap-2.5 rounded-[10px] py-2 pr-3.5 pl-2.5 transition-colors ${
                on
                  ? "bg-white/[0.07] shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.14)]"
                  : "bg-black/20 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.05)] hover:bg-white/[0.04]"
              }`}
            >
              <span
                className="grid size-5 place-items-center rounded-full"
                style={{ background: p.hex, boxShadow: on ? `0 0 0 2px var(--color-surface), 0 0 0 3.5px ${p.hex}` : undefined }}
              >
                {on && <Check className="size-3" style={{ color: "#0A0A0C" }} strokeWidth={3} />}
              </span>
              <span className="text-[12px] text-ink/90">{p.name}</span>
            </button>
          );
        })}
      </div>
      <div className="mb-6 flex max-w-[280px] items-center gap-2">
        <span
          className="size-[30px] shrink-0 rounded-[8px] shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.15)]"
          style={{ background: normalizeHex(hex) ?? s.accent }}
        />
        <input
          value={hex}
          onChange={(e) => {
            setHex(e.target.value);
            const n = normalizeHex(e.target.value);
            if (n && hasHost()) void useAppearance.getState().change({ accent: n.toUpperCase() }, "Custom accent");
            else if (n) s.setAccent(n);
          }}
          spellCheck={false}
          aria-label="Custom accent hex"
          className="k-input font-mono uppercase"
        />
      </div>

      <div className="k-label mb-1">Desktop</div>
      <div className="divide-y divide-white/[0.05]">
        <Row title="Film grain" sub="Ultra-fine noise over the obsidian wallpaper">
          <Toggle label="Film grain" on={s.grain} onChange={(grain) => s.set({ grain })} />
        </Row>
        <Row title="Altitude contours" sub="Topographic flight lines in the wallpaper">
          <Toggle label="Altitude contours" on={s.contours} onChange={(contours) => s.set({ contours })} />
        </Row>
        <Row title="Space glow" sub="How strongly the current space tints the background">
          <input
            type="range"
            min={0}
            max={1}
            step={0.05}
            value={s.glow}
            onChange={(e) => s.set({ glow: Number(e.target.value) })}
            aria-label="Space glow"
            className="w-[160px] accent-[var(--k-accent)]"
          />
        </Row>
        <Row title="24-hour clock">
          <Toggle label="24-hour clock" on={s.clock24} onChange={(clock24) => s.set({ clock24 })} />
        </Row>
        <Row title="Show seconds">
          <Toggle label="Show seconds" on={s.showSeconds} onChange={(showSeconds) => s.set({ showSeconds })} />
        </Row>
        <Row title="Reduce motion" sub="Disable window, dock and drawer animation">
          <Toggle label="Reduce motion" on={s.reduceMotion} onChange={(reduceMotion) => s.set({ reduceMotion })} />
        </Row>
      </div>
    </>
  );
}

/** Send feedback to the people who run this Kestrel; its owner reads it all here. */
function FeedbackBox() {
  const [text, setText] = useState("");
  const [note, setNote] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [list, setList] = useState<Feedback[] | null>(null);
  const owner = serverMe()?.owner ?? false;
  useEffect(() => {
    if (owner) void listFeedback().then(setList);
  }, [owner]);
  return (
    <div className="mt-6 w-full max-w-[420px] text-left" data-testid="feedback">
      <div className="k-label mb-2">Send feedback</div>
      <textarea
        className="k-input min-h-[72px] w-full resize-none py-2"
        aria-label="Feedback"
        placeholder="What's broken, confusing, or missing? What would make Kestrel better for you?"
        value={text}
        maxLength={4000}
        onChange={(e) => setText(e.target.value)}
      />
      <div className="mt-2 flex items-center gap-2">
        <button
          className="k-btn"
          disabled={busy || !text.trim()}
          onClick={() => {
            setBusy(true);
            void sendFeedback(text)
              .then((e) => {
                setNote(e ?? "Sent. Thank you — it goes straight to the people who run this Kestrel.");
                if (!e) setText("");
              })
              .finally(() => setBusy(false));
          }}
        >
          Send
        </button>
        {note && <span className="text-[12px] text-mute">{note}</span>}
      </div>
      {owner && list && (
        <div className="mt-4">
          <div className="k-label mb-2">From people using this server ({list.length})</div>
          {list.length === 0 && <p className="text-[12px] text-faint">Nothing yet.</p>}
          <ul className="space-y-2">
            {list.slice(0, 30).map((f) => (
              <li key={f.at + f.from} className="rounded-[8px] bg-white/[0.03] px-3 py-2 text-[12px]">
                <div className="text-faint">
                  {f.from} · {new Date(f.at).toLocaleString()}
                </div>
                <div className="mt-0.5 whitespace-pre-wrap text-ink">{f.text}</div>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

function About() {
  const boot = useShell((s) => s.bootInfo);
  const [uptime, setUptime] = useState(0);
  useEffect(() => {
    const tick = () => void fetchBootInfo().then((b) => setUptime(b.uptimeMs));
    tick();
    const t = window.setInterval(tick, 1000);
    return () => window.clearInterval(t);
  }, []);
  const shortcuts: [string, string][] = [
    [`${MOD}K`, "Spotlight"],
    [`${MOD}J`, "AI Drawer"],
    ["F3", "All Windows"],
    [`${MOD}1–3`, "Switch space"],
    [`${MOD}W`, "Close window"],
    [`${MOD}M`, "Minimize window"],
  ];
  return (
    <div className="flex flex-col items-center pt-4 text-center">
      <div className="relative mb-5 grid size-24 place-items-center rounded-[24px] bg-gradient-to-b from-[var(--k-tile-hi)] to-[var(--k-tile-lo)] shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.08),0_20px_50px_rgb(0_0_0/0.5)]">
        <div className="absolute inset-5 rounded-full bg-accent/25 blur-xl" />
        <KestrelGlyph size={54} className="relative text-accent" />
      </div>
      <h2 className="text-[22px] font-semibold tracking-[-0.025em] text-ink">Kestrel OS</h2>
      <p className="mt-1 text-[12px] text-mute">Version {boot?.coreVersion ?? "0.0.1"} · early access</p>
      <div className="mt-6 grid w-full max-w-[420px] grid-cols-2 gap-px overflow-hidden rounded-[12px] bg-white/[0.05] text-left text-[12px] shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]">
        {[
          ["Host", boot?.host === "tauri" ? "Tauri v2" : boot?.host === "server" ? "Kestrel server (in your browser)" : "Browser preview"],
          ["Core", boot?.host && boot.host !== "browser" ? `kestrel-core ${boot.coreVersion}` : "offline"],
          ["Platform", boot ? `${boot.os} · ${boot.arch}` : "—"],
          ["Uptime", formatUptime(uptime)],
        ]
          // On the server, the parts a customer cares about.
          .filter(([k]) => !inServer() || k === "Host" || k === "Uptime")
          .map(([k, v]) => (
            <div key={k} className="bg-[var(--k-panel)] px-3.5 py-2.5">
              <div className="k-label">{k}</div>
              <div className="mt-0.5 font-mono text-[12px] text-ink">{v}</div>
            </div>
          ))}
      </div>
      {inServer() && <FeedbackBox />}
      <div className="mt-6 w-full max-w-[420px]">
        <div className="k-label mb-2 text-left">Software update</div>
        <UpdatePanel />
      </div>
      <div className="mt-6 w-full max-w-[420px] text-left">
        <div className="k-label mb-2">Shortcuts</div>
        <div className="grid grid-cols-2 gap-x-6 gap-y-2">
          {shortcuts.map(([k, v]) => (
            <div key={v} className="flex items-center justify-between text-[12px] text-mute">
              {v}
              <span className="k-kbd">{k}</span>
            </div>
          ))}
        </div>
      </div>
      <p className="mt-8 flex items-center gap-1.5 text-[11px] text-faint">
        <ShieldCheck className="size-3.5" /> Open core · Apache-2.0 · 0% revenue tax
      </p>
    </div>
  );
}

/**
 * "Use your Claude": the ways Anthropic allows. Kestrel can't sign in with a Claude
 * subscription (Anthropic keeps those for its own apps), so: Kestrel inside Claude through a
 * connector (uses the subscription), or Claude models inside Kestrel through OpenRouter or a key.
 */
function UseClaude() {
  const [open, setOpen] = useState<"sub" | "models" | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const hasOr = useVault((s) => !!s.status?.some((x) => (x.provider === "openrouter" || x.provider === "anthropic") && x.hasKey));
  return (
    <div
      className="mb-5 rounded-[14px] bg-accent/[0.06] p-4 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--k-accent)_22%,transparent)]"
      data-testid="use-claude"
    >
      <div className="text-[14px] font-semibold text-ink">Use your Claude</div>
      <p className="mt-1 text-[12px] leading-relaxed text-mute">
        Pick one. Anthropic doesn't let other apps sign in with a Claude subscription, so these are the two ways it allows.
      </p>
      <div className="mt-3 grid gap-2 sm:grid-cols-2">
        <button
          className={`rounded-[10px] p-3 text-left transition-colors ${open === "sub" ? "bg-white/[0.08]" : "bg-black/20 hover:bg-white/[0.05]"}`}
          onClick={() => setOpen(open === "sub" ? null : "sub")}
        >
          <div className="text-[13px] font-medium text-ink">I pay for Claude (Pro or Max) →</div>
          <div className="mt-0.5 text-[11.5px] text-mute">
            Add Kestrel to the Claude app, so Claude can see and work on your list, apps and files. Uses your plan.
          </div>
        </button>
        <button
          className={`rounded-[10px] p-3 text-left transition-colors ${open === "models" ? "bg-white/[0.08]" : "bg-black/20 hover:bg-white/[0.05]"}`}
          onClick={() => setOpen(open === "models" ? null : "models")}
        >
          <div className="text-[13px] font-medium text-ink">Claude for Kestrel's agents{hasOr ? " · connected" : " →"}</div>
          <div className="mt-0.5 text-[11.5px] text-mute">Opus, Sonnet and Haiku for Kestrel's agents and Auto, paid per use.</div>
        </button>
      </div>
      {open === "sub" && (
        <div className="mt-3 rounded-[10px] bg-black/20 p-3">
          <ConnectClaude bare />
        </div>
      )}
      {open === "models" && (
        <div className="mt-3 rounded-[10px] bg-black/20 p-3 text-[12px] text-mute">
          <p>
            One sign-in with OpenRouter gives Kestrel every Claude model (and GPT and Gemini), billed by OpenRouter for what you use. Or
            paste an Anthropic key from console.anthropic.com in the Anthropic row below.
          </p>
          <button
            className="k-btn k-btn-accent mt-2.5"
            onClick={() =>
              void openrouterSignIn()
                .then((url) => {
                  window.open(url, "_blank");
                  const back = () => {
                    window.removeEventListener("focus", back);
                    setTimeout(() => void useVault.getState().refresh(), 500);
                  };
                  window.addEventListener("focus", back);
                })
                .catch((e) => setErr(e instanceof Error ? e.message : String(e)))
            }
          >
            Sign in with OpenRouter
          </button>
          {err && <p className="mt-2 text-danger">{err}</p>}
        </div>
      )}
    </div>
  );
}

export function VaultSettingsWindow({ props }: AppProps) {
  const requested = props.section as Section | undefined;
  const [section, setSection] = useState<Section>(requested ?? (inServer() ? "account" : "providers"));
  useEffect(() => {
    if (requested) setSection(requested);
  }, [requested, props]);

  return (
    <div className="flex h-full bg-[var(--k-side)]">
      {/* Phones: a labeled menu at the top of the page instead of the sidebar. */}
      <nav className="w-[188px] shrink-0 overflow-y-auto border-r border-white/[0.06] bg-black/20 p-2.5 max-sm:hidden">
        {SECTIONS.map(({ id, label, icon: Icon, group }, i) => (
          <div key={id} className="contents">
            {SECTIONS[i - 1]?.group !== group && <div className={`k-label px-2 pb-1.5 max-sm:hidden ${i ? "pt-4" : "pt-1"}`}>{group}</div>}
            <button
              key={id}
              onClick={() => setSection(id)}
              aria-label={label}
              title={label}
              className={`mb-px flex h-8 w-full items-center gap-2.5 rounded-[7px] px-2.5 text-[12.5px] [@media(pointer:coarse)]:h-11 [@media(pointer:coarse)]:text-[14px] transition-colors max-sm:h-10 max-sm:justify-center max-sm:px-0 ${
                section === id ? "bg-white/[0.08] text-ink" : "text-mute hover:bg-white/[0.035] hover:text-ink"
              }`}
            >
              <Icon className={`size-[15px] shrink-0 ${section === id ? "text-accent" : ""}`} strokeWidth={1.75} />
              <span className="max-sm:sr-only">{label}</span>
            </button>
          </div>
        ))}
      </nav>
      <div key={section} className="min-h-0 min-w-0 flex-1 animate-k-fade overflow-y-auto px-8 py-7 max-sm:px-4 max-sm:py-5">
        <div className="mx-auto max-w-[640px]">
          <select
            className="k-input mb-5 sm:hidden"
            aria-label="Settings section"
            value={section}
            onChange={(e) => setSection(e.target.value as Section)}
          >
            {[...new Set(SECTIONS.map((x) => x.group))].map((g) => (
              <optgroup key={g} label={g}>
                {SECTIONS.filter((x) => x.group === g).map((x) => (
                  <option key={x.id} value={x.id}>
                    {x.label}
                  </option>
                ))}
              </optgroup>
            ))}
          </select>
          {section === "account" && <AccountPane />}
          {section === "providers" && <Providers />}
          {section === "wallet" && <WalletPane />}
          {section === "rules" && <RulesPane />}
          {section === "team" && <TeamPane />}
          {section === "connections" && <ConnectionsPane />}
          {section === "realms" && <Realms />}
          {section === "memory" && <MemoryPane />}
          {section === "activity" && <ActivityPane />}
          {section === "widgets" && <WidgetHistoryPane />}
          {section === "sync" && <SyncPane />}
          {section === "seeds" && <SeedsPane />}
          {section === "gallery" && <GalleryPane />}
          {section === "appearance" && <Appearance />}
          {section === "about" && <About />}
        </div>
      </div>
    </div>
  );
}

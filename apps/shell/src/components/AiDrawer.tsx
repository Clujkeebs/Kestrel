import { SETUP_AGENT_ID } from "@kestrel/protocols";
import { asYou, withoutColorCodes, withoutDoneNote } from "../lib/plainText";
import { memo, useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowRightLeft,
  ArrowUp,
  Ban,
  Check,
  ChevronDown,
  CircleAlert,
  Copy,
  Hand,
  Headphones,
  LoaderCircle,
  Pin,
  PinOff,
  ShieldCheck,
  Square,
  Trash2,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import type { ApprovalRequest, Autonomy, ProviderId, ToolEvent } from "@kestrel/protocols";
import { openApp } from "../lib/actions";
import { AUTONOMY } from "../lib/autonomy";
import { files, hasHost, inServer, MOD } from "../lib/host";
import { Markdown, plainKeys } from "../lib/markdown";
import { canListen, canSpeak, listen, speak, spokenGist, stopSpeaking } from "../lib/voice";
import { MicButton } from "./MicButton";
import { activeRequestFor, useChat, type ChatMessage } from "../stores/chatStore";
import { useActiveRealm, useRealms } from "../stores/realmStore";
import { useSettings } from "../stores/settingsStore";
import { useShell } from "../stores/shellStore";
import { PINNED_CHAT_W, useAppearance } from "../stores/appearanceStore";
import { setLayoutInsets, touchLayout } from "../lib/layout";
import { useWindows } from "../stores/windowStore";
import { useTeam } from "../stores/teamStore";
import { useVault } from "../stores/vaultStore";

const PROVIDER_LABEL: Record<ProviderId, string> = {
  anthropic: "Anthropic",
  openai: "OpenAI",
  google: "Google",
  xai: "xAI",
  kilo: "Kilo (free models)",
  openrouter: "OpenRouter",
  ollama: "Ollama (local)",
};
const PROVIDER_ORDER: ProviderId[] = ["kilo", "openrouter", "anthropic", "openai", "google", "xai", "ollama"];

const SUGGESTIONS = ["What should I do next?", "Remind me Friday to call the bank", "Build me an app to log what I spend"];

function Orb({ size = 72, live = false }: { size?: number; live?: boolean }) {
  return (
    <div className="relative grid place-items-center" style={{ width: size, height: size }}>
      {/* Rings a few times when the chat opens, then rests: an endless animation over the
          desktop forces a repaint every frame. */}
      <span
        className="absolute inset-0 animate-k-ping rounded-full shadow-[inset_0_0_0_1px_var(--k-accent)]"
        style={{ animationIterationCount: 2, animationFillMode: "forwards" }}
      />
      <span className="absolute inset-[18%] rounded-full bg-accent/10 blur-md" />
      <span className="absolute inset-[22%] rounded-full shadow-[inset_0_0_0_1.5px_color-mix(in_oklab,var(--k-accent)_70%,transparent)]" />
      {/* Pulses only while a reply is coming in. */}
      <span className={`size-[22%] rounded-full bg-accent shadow-[0_0_24px_var(--k-accent)] ${live ? "animate-k-pulse" : ""}`} />
    </div>
  );
}

const fmt = (n: number) => (n >= 1000 ? `${(n / 1000).toFixed(n >= 10_000 ? 0 : 1)}k` : String(n));

const RISK_LABEL = { read: "looking", create: "adding", modify: "changing", high: "needs care" } as const;

/** A step in plain words: links as their site, "ReadyToShip" as "Ready To Ship", "zapier" as "Zapier". */
export function plainStep(summary: string): string {
  return (
    summary
      .replace(/https?:\/\/(?:www\.)?([^/\s?#]+)[^\s]*/g, "$1")
      .replace(/\b([A-Z][a-z]+)([A-Z][a-z]+)([A-Z][a-z]+)?\b/g, (_m, a: string, b: string, c?: string) =>
        [a, b, c].filter(Boolean).join(" "),
      )
      .replace(/\b(zapier|stripe|notion|todoist|shopify|github|slack)\b/g, (w) => w[0]!.toUpperCase() + w.slice(1))
      // "Build desktop widget To Ship Widget": the kind is already said once.
      .replace(/^(Build (?:desktop )?widget .+?) Widget$/i, "$1")
      .replace(/^(Build app .+?) App$/i, "$1")
      // "Change the look: Card Shipper: dark look" (live check): the space's name, once.
      .replace(/^(Change the look: )[^:]{1,40}: (?=\S)/i, "$1")
      // Names built from code identifiers lose their apostrophes ("TodaysBookings").
      .replace(/\b(Today|Tomorrow|Client|Customer|Owner|Week|Month)s\b(?= [A-Z])/g, "$1's")
      // The agent's notes call the person "the operator"; nobody should read that.
      .replace(/,?\s*(?:per|as per|at) (?:the )?(?:operator|user)(?:'s)? request\b/gi, "")
      .replace(
        /\b(?:the )?(?:operator|user) (wants|needs|prefers|asked|likes)\b/gi,
        (_w, v: string) =>
          `you ${{ wants: "want", needs: "need", prefers: "prefer", asked: "asked", likes: "like" }[v.toLowerCase() as "wants"]}`,
      )
      .replace(/\b(?:the )?operator(?:'s)?\b/gi, (w) => (w.toLowerCase().endsWith("'s") ? "your" : "you"))
      // A label inside the label (live check: "Change the look: Setup: dark look …").
      .replace(/^([^:]+: )(?:(?:initial|first|onboarding) )?(?:setup|plan|step \d+|note):\s*/i, "$1")
      // Who it's for, which they know (live check: "… green accent for Pokemon card seller").
      .replace(/ for (?:a |the |your )?[\w' -]{0,30}?(?:seller|business|shop|store)$/i, "")
      // … or the space it's in ("Set dark look with green accent for TCG Shipper").
      .replace(/^(Change the look: .+?) for (?:[A-Z][\w'&-]*\s?){1,4}$/, "$1")
      // A setting word (live check: "Change the look: Dark forest palette with green accent").
      .replace(/^(Change the look: .*?\b\w+) palette\b/i, "$1 look")
  );
}

/** A step that failed and then worked on the next try (same tool) shows once, as done; so does a repeat. */
export function foldRetried(tools: ToolEvent[]): ToolEvent[] {
  const seen = new Set<string>();
  return tools.filter((t, i) => {
    if (t.status === "skipped") return false;
    // Turned down on purpose ("Not added: their list is for their own work"): nothing happened,
    // so no step for it — a red "Add task: …" read as if it had been added.
    // Every such check starts "Not <done>:" (live check: a red "Make a space: TCG Seller" for a
    // space they never named, which Kestrel turned down on purpose).
    if (
      t.status === "error" &&
      /^Not (?:yet |)(?:added|done|saved|changed|built|made|scheduled|written|removed|sent|undone)\b/.test(t.output ?? "")
    )
      return false;
    if (t.status === "error" && tools.slice(i + 1).some((n) => n.name === t.name && n.status === "done")) return false;
    // A stray empty call after it already worked ("Schedule routine ()" in red under the done
    // "Schedule routine Ship day review (…)", live check) adds nothing: drop it.
    if (t.status === "error") {
      const head = t.summary.replace(/\s*\(\s*\)\s*$/, "").trim();
      if (tools.some((n) => n !== t && n.name === t.name && n.status === "done" && n.summary.startsWith(head))) return false;
    }
    // The same finished step twice ("Remember: ships Mon and Thu" after a retry) shows once.
    if (t.status !== "done") return true;
    // A step done again with new details ("Schedule routine Ship day check (Mon, Fri …)" then
    // "(Mon, Wed, Fri …)", live check) shows only as it ended up.
    const bare = (x: ToolEvent) => x.summary.replace(/\s*\([^()]*\)\s*$/, "");
    if (tools.slice(i + 1).some((n) => n.status === "done" && n.name === t.name && bare(n) === bare(t))) return false;
    const k = `${t.name}\u0000${t.summary}`;
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}

/** "Wrote Kestrel/Drafts/x.md." → the file, to open from the step. */
function writtenFile(t: ToolEvent): string | null {
  if (t.name !== "write_file" || t.status !== "done") return null;
  const m = /^(?:Wrote|Updated) (.+?)\.?$/.exec((t.output ?? "").trim());
  return m?.[1] && !m[1].startsWith("/") ? m[1] : null;
}

/** Open a file the agent wrote. A floating chat steps aside so the file isn't hidden under it. */
function openWritten(f: string) {
  const at = f.lastIndexOf("/");
  openApp("files", at > 0 ? { dir: f.slice(0, at), select: f.slice(at + 1) } : { select: f });
  useShell.getState().setDrawer(false);
}

/** A draft the agent wrote, right in the chat: read it, copy it, or open it. */
function DraftCard({ path }: { path: string }) {
  const [text, setText] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    let live = true;
    files
      .preview(path)
      .then((p) => live && setText(p.text ?? null))
      .catch(() => live && setText(null));
    return () => {
      live = false;
    };
  }, [path]);
  if (!text) return null;
  const name = path.slice(path.lastIndexOf("/") + 1).replace(/\.(md|txt)$/i, "");
  return (
    <div
      className="animate-k-step-in overflow-hidden rounded-[10px] bg-white/[0.03] shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]"
      data-testid="draft-card"
    >
      <div className="flex items-center gap-2 border-b border-white/[0.05] px-3 py-1.5">
        <span className="min-w-0 flex-1 truncate text-[12px] font-medium text-ink">{name}</span>
        <button
          className="k-btn !h-6 [@media(pointer:coarse)]:!h-11 !px-2 !text-[11px]"
          onClick={() => {
            void navigator.clipboard?.writeText(text).then(() => {
              setCopied(true);
              window.setTimeout(() => setCopied(false), 1500);
            });
          }}
        >
          {copied ? <Check className="size-3" /> : <Copy className="size-3" />} {copied ? "Copied" : "Copy"}
        </button>
        <button className="k-btn !h-6 [@media(pointer:coarse)]:!h-11 !px-2 !text-[11px]" onClick={() => openWritten(path)}>
          Open
        </button>
      </div>
      <div className="max-h-[260px] overflow-auto px-3 py-2 text-[12.5px] leading-[1.55] whitespace-pre-wrap text-ink/90 select-text">
        {text.length > 4000 ? text.slice(0, 4000) + "…" : text}
      </div>
    </div>
  );
}

/** Before the first words arrive (the free model can take a while): say it's working, and how long. */
function Waiting({ since }: { since: number }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(t);
  }, []);
  const s = Math.max(0, Math.round((now - since) / 1000));
  return (
    <div className="flex animate-k-fade items-center gap-2.5 py-1" data-testid="waiting">
      <span className="relative grid size-4 place-items-center" aria-hidden="true">
        <span className="absolute inset-0 animate-k-ping rounded-full bg-accent/40" />
        <span className="size-2 rounded-full bg-accent shadow-[0_0_10px_var(--k-accent)]" />
      </span>
      <p className="text-[12.5px]">
        <span className="k-thinking animate-k-shimmer font-medium">{s < 8 ? "Working on it…" : `Working on it… ${s} s`}</span>
        {s >= 25 && <span className="block text-mute">The free model is slower when it's busy; your own model key is faster.</span>}
      </p>
    </div>
  );
}

export function ToolCard({ t }: { t: ToolEvent }) {
  const written = writtenFile(t);
  if (written && /(^|\/)Drafts\//.test(written) && /\.(md|txt)$/i.test(written)) {
    return (
      <div className="flex flex-col gap-1.5">
        <ToolStep t={t} noOpen />
        <DraftCard path={written} />
      </div>
    );
  }
  return <ToolStep t={t} />;
}

interface Draft {
  channel: "text" | "email";
  to: string;
  phone: string;
  email: string;
  subject: string;
  body: string;
}

function parseDraft(out: string | null | undefined): Draft | null {
  const m = /^KESTREL_DRAFT (\{.*\})$/m.exec(out ?? "");
  if (!m) return null;
  try {
    return JSON.parse(m[1]!) as Draft;
  } catch {
    return null;
  }
}

/** iPhone and iPad take `sms:number&body=`; everything else `sms:number?body=`. */
const smsHref = (phone: string, body: string) =>
  `sms:${phone}${/iPad|iPhone|Macintosh/.test(navigator.userAgent) ? "&" : "?"}body=${encodeURIComponent(body)}`;

/** 5550142 → 555-0142, 5551234567 → (555) 123-4567; anything else as typed. */
const showPhone = (p: string) => {
  const us = p.replace(/^\+?1(?=\d{10}$)/, "");
  if (/^\d{10}$/.test(us)) return `(${us.slice(0, 3)}) ${us.slice(3, 6)}-${us.slice(6)}`;
  if (/^\d{7}$/.test(us)) return `${us.slice(0, 3)}-${us.slice(3)}`;
  return p;
};

function MessageDraftCard({ d }: { d: Draft }) {
  const [copied, setCopied] = useState(false);
  const href =
    d.channel === "email"
      ? `mailto:${encodeURIComponent(d.email)}?subject=${encodeURIComponent(d.subject)}&body=${encodeURIComponent(d.body)}`
      : smsHref(d.phone, d.body);
  return (
    <div className="rounded-[10px] bg-white/[0.04] p-3 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.08)]" data-testid="draft-card">
      <div className="text-[11.5px] text-faint">
        {d.channel === "email" ? "Email" : "Text"} to <span className="text-mute">{d.to}</span>
        {(d.phone || d.email) && <span> · {d.channel === "email" ? d.email : showPhone(d.phone)}</span>}
      </div>
      {d.subject && <div className="mt-1 text-[12.5px] font-medium text-ink">{d.subject}</div>}
      <p className="mt-1.5 text-[13px] leading-relaxed whitespace-pre-wrap text-ink select-text">{d.body}</p>
      <div className="mt-2.5 flex flex-wrap gap-2">
        <a href={href} className="k-btn k-btn-accent !h-8 !text-[12px] no-underline">
          {d.channel === "email" ? "Open in Mail" : "Open in Messages"}
        </a>
        <button
          className="k-btn !h-8 !text-[12px]"
          onClick={() =>
            void navigator.clipboard?.writeText(d.body).then(
              () => setCopied(true),
              () => {},
            )
          }
        >
          {copied ? "Copied" : "Copy"}
        </button>
      </div>
      <p className="mt-1.5 text-[11px] text-faint">You send it yourself — Kestrel never sends as you.</p>
    </div>
  );
}

function ToolStep({ t, noOpen = false }: { t: ToolEvent; noOpen?: boolean }) {
  // Auto changed model for this step: a quiet line, not an action.
  if (t.name === "switch_model") {
    return (
      <div className="flex items-center gap-1.5 px-1 py-0.5 text-[11px] text-faint" data-testid="model-switch">
        <ArrowRightLeft className="size-3" /> {t.summary}
      </div>
    );
  }
  const Icon =
    t.status === "running"
      ? LoaderCircle
      : t.status === "awaiting"
        ? Hand
        : t.status === "done"
          ? Check
          : t.status === "denied"
            ? Ban
            : CircleAlert;
  const tone =
    t.status === "done" ? "text-ok" : t.status === "error" ? "text-danger" : t.status === "denied" ? "text-faint" : "text-accent";
  // A message drafted for them: the card with the text and a button into their own Messages or
  // Mail app. They send it themselves.
  const draft = t.name === "draft_message" && t.status === "done" ? parseDraft(t.output) : null;
  if (draft) return <MessageDraftCard d={draft} />;
  // A connector sign-in started here: the button is right on the step, whatever the reply says.
  const signIn = t.name === "connect_service" && t.status === "done" ? /https:\/\/\S+/.exec(t.output ?? "")?.[0] : undefined;
  if (signIn) {
    let host = signIn;
    try {
      host = new URL(signIn).hostname;
    } catch {
      /* keep */
    }
    return (
      // Started, not connected: it only counts once they've signed in themselves.
      <div
        className="flex items-center gap-2 rounded-[9px] bg-accent/[0.08] px-2.5 py-1.5 text-[12px] shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--k-accent)_30%,transparent)]"
        data-testid="signin-step"
      >
        <Hand className="size-3.5 shrink-0 text-accent" />
        <span className="min-w-0 flex-1 truncate text-ink">{t.summary.replace(/^Connect /, "")}: sign in to finish</span>
        <a
          href={signIn}
          target="_blank"
          rel="noreferrer noopener"
          title={`Opens ${host}`}
          className="k-btn k-btn-accent !h-7 !text-[11.5px] no-underline"
        >
          Sign in
        </a>
      </div>
    );
  }
  return (
    <details
      className={`group/tool animate-k-step-in rounded-[9px] bg-black/25 transition-shadow duration-500 ${
        t.status === "running" ? "k-step-running animate-k-shimmer" : "shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]"
      }`}
    >
      <summary className="flex cursor-default list-none items-center gap-2 px-2.5 py-1.5 text-[11.5px]">
        <Icon
          key={t.status}
          className={`size-3.5 shrink-0 ${tone} ${t.status === "running" ? "animate-spin" : t.status === "done" ? "animate-k-check" : ""}`}
        />
        <span className="min-w-0 flex-1 truncate text-ink/90">{plainStep(t.summary)}</span>
        {writtenFile(t) && !noOpen ? (
          <button
            className="k-btn !h-6 [@media(pointer:coarse)]:!h-11 shrink-0 !px-2 !text-[11px]"
            onClick={(e) => {
              e.preventDefault();
              openWritten(writtenFile(t)!);
            }}
          >
            Open
          </button>
        ) : (
          <span className="shrink-0 text-[10px] text-faint">
            {t.status === "awaiting" ? "waiting for you" : t.status === "running" ? RISK_LABEL[t.risk] : ""}
          </span>
        )}
      </summary>
      {t.output && (
        <pre className="max-h-[180px] overflow-auto border-t border-white/[0.05] px-2.5 py-2 font-mono text-[10.5px] leading-[1.5] whitespace-pre-wrap text-mute select-text">
          {t.output}
        </pre>
      )}
    </details>
  );
}

export function ApprovalCard({ a }: { a: ApprovalRequest }) {
  const respond = useChat((s) => s.respond);
  return (
    <div
      role="alertdialog"
      aria-label="Approval needed"
      className="animate-k-pop rounded-[12px] bg-accent/[0.08] p-3 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--k-accent)_35%,transparent)]"
    >
      <div className="flex items-center gap-2 text-[11px] font-medium text-accent">
        <Hand className="size-3.5" /> Kestrel wants to
        <span className="ml-auto rounded-full bg-black/30 px-1.5 py-px text-[10px] text-mute">{RISK_LABEL[a.risk]}</span>
      </div>
      <div className={`mt-1.5 text-[13px] break-words text-ink ${a.name === "run_command" ? "font-mono !text-[12px]" : ""}`}>
        {a.summary}
      </div>
      {a.cost && (
        <div data-testid="approval-cost" className="mt-2 flex items-baseline gap-2 rounded-[8px] bg-black/25 px-2.5 py-1.5">
          <span className="k-label">Cost</span>
          <span className="font-mono text-[13px] text-ink tabular-nums">{a.cost}</span>
        </div>
      )}
      {a.name !== "run_command" && a.detail && (
        <details className="mt-1.5 text-[11px] text-faint">
          <summary className="cursor-pointer hover:text-mute">Details</summary>
          <pre className="mt-1 max-h-[100px] overflow-auto font-mono text-[10.5px] whitespace-pre-wrap">{a.detail}</pre>
        </details>
      )}
      <div className="mt-2.5 flex gap-2">
        <button className="k-btn k-btn-accent !h-7 flex-1" onClick={() => respond(a.approvalId, true)}>
          Allow
        </button>
        <button className="k-btn !h-7 flex-1" onClick={() => respond(a.approvalId, false)}>
          Deny
        </button>
      </div>
    </div>
  );
}

function AutonomyPill({ realmSlug, value }: { realmSlug: string; value: Autonomy }) {
  const [open, setOpen] = useState(false);
  const cur = AUTONOMY.find((x) => x.id === value) ?? AUTONOMY[1]!;
  return (
    <div className="relative">
      <button
        onClick={() => setOpen((o) => !o)}
        aria-label={`Safety: ${cur.label}`}
        title="Safety — how much Kestrel may do without asking"
        className={`flex h-[22px] [@media(pointer:coarse)]:h-11 shrink-0 items-center gap-1 rounded-full px-2 text-[11px] whitespace-nowrap shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)] transition-colors hover:bg-white/[0.08] ${
          value === "autopilot" ? "bg-accent/15 text-accent" : "bg-white/[0.05] text-mute"
        }`}
      >
        <ShieldCheck className="size-3" />
        {cur.label}
      </button>
      {open && (
        <div className="k-glass-strong k-shadow-pop absolute top-[26px] right-0 z-10 w-[270px] animate-k-drop rounded-[11px] p-1">
          {AUTONOMY.map((o) => (
            <button
              key={o.id}
              onClick={() => {
                useRealms.getState().updateRealm(realmSlug, { autonomy: o.id });
                setOpen(false);
              }}
              className={`w-full rounded-[8px] px-2.5 py-2 text-left transition-colors hover:bg-white/[0.07] ${o.id === value ? "bg-white/[0.05]" : ""}`}
            >
              <div className={`flex items-center gap-1.5 text-[12px] font-medium ${o.id === value ? "text-accent" : "text-ink"}`}>
                {o.id === value && <Check className="size-3" />}
                {o.label}
              </div>
              <div className="mt-0.5 text-[11px] leading-snug text-faint">{o.blurb}</div>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function AssistantBubbleImpl({ m, quietMemory = false }: { m: ChatMessage; quietMemory?: boolean }) {
  const [copied, setCopied] = useState(false);
  const streaming = m.status === "streaming";
  return (
    <div className="group animate-k-fade">
      <div className="mb-1 flex items-center gap-2 text-[10.5px] text-faint">
        {/* Model and token counts live in the tooltip, not on every reply. */}
        <span
          title={`${m.model ?? "kestrel"}${m.usage ? ` · ${fmt(m.usage.inputTokens)} in · ${fmt(m.usage.cachedTokens)} cached · ${fmt(m.usage.outputTokens)} out` : ""}`}
          data-testid="reply-info"
          className={`size-[6px] rounded-full ${streaming ? "animate-k-pulse bg-accent" : m.status === "error" ? "bg-danger" : "bg-ghost"}`}
        />
        <span>{m.agent ?? "Kestrel"}</span>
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
            className="ml-auto opacity-0 transition-opacity group-hover:opacity-100 hover:text-ink [@media(pointer:coarse)]:grid [@media(pointer:coarse)]:size-11 [@media(pointer:coarse)]:place-items-center [@media(pointer:coarse)]:opacity-100"
          >
            {copied ? <Check className="size-3" /> : <Copy className="size-3" />}
          </button>
        )}
      </div>
      {streaming && (m.tools ?? []).some((t) => t.status === "awaiting") ? (
        <p className="flex animate-k-fade items-center gap-2 py-1 text-[12.5px] text-ink" data-testid="waiting-you">
          <span className="size-2 animate-k-pulse rounded-full bg-accent" aria-hidden="true" />
          Waiting for your OK below.
        </p>
      ) : (
        streaming && !m.content && !(m.tools ?? []).some((t) => t.status === "running") && <Waiting since={m.at} />
      )}
      {m.tools && m.tools.length > 0 && (
        <div className="mb-2 space-y-1">
          {foldRetried(m.tools)
            .filter((t) => !(quietMemory && (t.name === "remember" || t.name === "recall")))
            .map((t) => (
              <ToolCard key={t.callId} t={t} />
            ))}
        </div>
      )}
      {m.content ? (
        <div className="text-[13px] select-text [&_p]:my-2">
          <Markdown source={plainKeys(asYou(withoutColorCodes(withoutDoneNote(m.content))))} />
          {streaming && <span className="ml-0.5 inline-block h-[13px] w-[6px] translate-y-[2px] animate-k-blink bg-accent" />}
        </div>
      ) : null}
      {m.error && (
        <div className="mt-2 rounded-[9px] bg-danger/10 px-3 py-2 text-[12px] leading-relaxed text-ink/90 shadow-[inset_0_0_0_1px_rgb(255_69_58/0.25)]">
          <p>{m.error}</p>
          {/Vault|AI models|key/.test(m.error) && (
            <button
              className="mt-1.5 block font-medium text-accent hover:underline"
              onClick={() => openApp("vault", { section: "providers" })}
            >
              Open AI models
            </button>
          )}
        </div>
      )}
    </div>
  );
}

/** Who you're talking to: Kestrel (the base agent) or a specialist on your team. */
/** Memoized: while one reply streams, earlier replies (and their markdown) don't re-render. */
export const AssistantBubble = memo(AssistantBubbleImpl);

function AgentPicker() {
  const agents = useTeam((s) => s.agents);
  const activeId = useTeam((s) => s.activeId);
  if (agents.length === 0) return <div className="min-w-0 flex-1 text-[13px] font-semibold tracking-[-0.01em] text-ink">Kestrel</div>;
  return (
    <div className="min-w-[64px] flex-1">
      <select
        aria-label="Talk to"
        value={activeId ?? ""}
        onChange={(e) => useTeam.getState().setActive(e.target.value || null)}
        className="max-w-full cursor-pointer truncate rounded-[6px] bg-transparent py-0.5 pr-1 text-[13px] font-semibold tracking-[-0.01em] text-ink outline-none hover:bg-white/[0.06]"
      >
        <option value="" className="bg-surface">
          Kestrel
        </option>
        {agents.map((a) => (
          <option key={a.id} value={a.id} className="bg-surface">
            {a.name}
          </option>
        ))}
      </select>
    </div>
  );
}

export function AiDrawer() {
  // Pinned (Appearance → chat: pinned): always open at the side, windows make room for it.
  // Pinning is saved to the account; it only applies where there's room beside the desktop
  // (on a phone a pinned chat would cover everything and couldn't be closed).
  const [roomy, setRoomy] = useState(() => window.innerWidth >= 1100);
  useEffect(() => {
    const on = () => setRoomy(window.innerWidth >= 1100);
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);
  const pinned = useAppearance((s) => s.appearance.chat === "pinned") && roomy;
  const open = useShell((s) => s.drawerOpen) || pinned;
  // On a wide screen the open chat sits beside the desktop: the dock moves over instead
  // of hiding under it. (Pinned already reserves the space.)
  useEffect(() => {
    if (pinned) return;
    const root = document.documentElement.style;
    const wide = window.innerWidth >= 1100;
    const right = open && wide ? PINNED_CHAT_W : 0;
    root.setProperty("--k-right-inset", `${right}px`);
    // iPad: full-screen apps make room beside the chat instead of hiding under it.
    if (touchLayout()) {
      const dock = useAppearance.getState().appearance.dock !== "hidden";
      if (setLayoutInsets({ right, dock })) useWindows.getState().fitToScreen();
    }
  }, [open, pinned]);
  const realm = useActiveRealm();
  const messages = useChat((s) => s.byRealm[realm.slug]) ?? [];
  // Read each finished reply aloud once, when that's switched on.
  const speakReplies = useSettings((st) => st.speakReplies);
  const spoken = useRef<string | null>(null);
  const lastMsg = messages[messages.length - 1];
  useEffect(() => {
    if (!speakReplies || !lastMsg || lastMsg.role !== "assistant" || lastMsg.status !== "done") return;
    if (spoken.current === lastMsg.id) return;
    spoken.current = lastMsg.id;
    speak(lastMsg.content);
  }, [speakReplies, lastMsg?.id, lastMsg?.status]); // eslint-disable-line react-hooks/exhaustive-deps
  const approvals = useChat((s) => s.approvals);
  const streaming = useChat((s) => Object.values(s.streams).some((r) => r.realm === realm.slug));
  const pausedLast =
    messages.at(-1)?.role === "assistant" && /Paused after \d+ tool steps|reply was cut off/.test(messages.at(-1)?.content ?? "")
      ? messages.at(-1)
      : null;
  const { aiProvider, aiModels, setAiModel, autoModel } = useSettings();
  // Auto needs the server (it reads which providers you've connected there).
  const autoOn = autoModel && inServer();
  const vault = useVault();
  const [picker, setPicker] = useState(false);
  const [manual, setManual] = useState(false);
  const [custom, setCustom] = useState("");
  const [draft, setDraft] = useState("");
  const [queued, setQueued] = useState<string | null>(null);
  // A message waiting for the reply survives a reload and still goes out once the reply is done.
  const queueKey = `kestrel:queued:${realm.slug}`;
  useEffect(() => {
    try {
      const left = localStorage.getItem(queueKey);
      if (left) setQueued((q) => q ?? left);
    } catch {
      /* nothing to bring back */
    }
  }, [queueKey]);
  useEffect(() => {
    try {
      if (queued) localStorage.setItem(queueKey, queued);
      else localStorage.removeItem(queueKey);
    } catch {
      /* storage blocked: the queue still works until a reload */
    }
  }, [queued, queueKey]);
  // After a reload, wait for the saved chat and any reply still running before sending what
  // was queued: sending early went out ahead of that reply and hid the earlier messages.
  const historyReady = useChat((s) => !hasHost() || !!s.ready[realm.slug]);
  useEffect(() => {
    if (!streaming && queued && historyReady) {
      const q = queued;
      setQueued(null);
      send(q);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [streaming, queued, historyReady]);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const desktop = hasHost();
  const model = aiModels[aiProvider] ?? "";

  const pendingDraft = useShell((s) => s.drawerDraft);
  useEffect(() => {
    if (pendingDraft === null) return;
    const auto = useShell.getState().drawerAutoSend;
    const d = useShell.getState().takeDrawerDraft();
    if (d && auto) {
      useShell.setState({ drawerAutoSend: false });
      sendRef.current(d);
    } else if (d) setDraft(d);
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
  // Opening the chat (or switching spaces) shows the newest messages, not the oldest.
  useEffect(() => {
    if (!open) return;
    const jump = () => {
      const el = scrollRef.current;
      if (el) el.scrollTop = el.scrollHeight;
    };
    jump();
    const r = requestAnimationFrame(() => requestAnimationFrame(jump));
    return () => cancelAnimationFrame(r);
  }, [open, realm.slug, messages.length > 0]);
  // Stuck to the bottom: new steps, an approval card or a taller composer never cover the
  // latest line. Scrolling up to read unsticks it.
  const stuck = useRef(true);
  const seenCount = useRef(messages.length);
  useEffect(() => {
    const el = scrollRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    stuck.current = true;
    const onScroll = () => (stuck.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80);
    const follow = () => {
      if (stuck.current) el.scrollTop = el.scrollHeight;
    };
    el.addEventListener("scroll", onScroll, { passive: true });
    const ro = new ResizeObserver(follow);
    ro.observe(el);
    if (el.firstElementChild) ro.observe(el.firstElementChild);
    return () => {
      el.removeEventListener("scroll", onScroll);
      ro.disconnect();
    };
  }, [open, realm.slug, messages.length > 0]);
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    // Your own message always scrolls into view; replies stick to the bottom while
    // streaming unless you scrolled up to read.
    // Sending adds your message and the reply's empty bubble together: look past that bubble.
    const grew = messages.length > seenCount.current;
    const sent = grew && messages.slice(seenCount.current).some((m) => m.role === "user");
    seenCount.current = messages.length;
    if (sent) stuck.current = true;
    if (sent || el.scrollHeight - el.scrollTop - el.clientHeight < 240) el.scrollTop = el.scrollHeight;
  }, [messages]);
  useEffect(() => {
    const el = inputRef.current;
    if (!el) return;
    el.style.height = "0px";
    el.style.height = Math.min(160, el.scrollHeight) + "px";
  }, [draft]);

  const connected = useMemo(
    // Kilo's free models answer without a key; Ollama is local.
    () => PROVIDER_ORDER.filter((p) => p === "ollama" || p === "kilo" || vault.status?.find((s) => s.provider === p)?.hasKey),
    [vault.status],
  );

  const send = (text = draft) => {
    const t = text.trim();
    if (!t) return;
    if (streaming) {
      // It waits for the reply that's still coming, then goes out (nothing typed is lost).
      setQueued((q) => (q ? `${q}\n${t}` : t));
      setDraft("");
      return;
    }
    setDraft("");
    const prompt = t.startsWith("/mutate") ? `Build a desktop widget: ${t.slice(7).trim() || "something useful for this space"}` : t;
    if (!model) {
      setPicker(true);
      return;
    }
    void useChat.getState().send(realm.slug, prompt, {
      provider: aiProvider,
      model,
      realmId: realm.id,
      agentId: useTeam.getState().activeId,
      agentName: useTeam.getState().agents.find((a) => a.id === useTeam.getState().activeId)?.name,
      auto: autoOn,
    });
  };

  const sendRef = useRef(send);
  sendRef.current = send;

  // Talk mode: say it, it sends when you pause, Kestrel does it (the Browser comes up when it
  // works on a site), reads the short answer back, then listens again. Tap to end.
  const [talk, setTalk] = useState(false);
  const [hearing, setHearing] = useState(false);
  const talkStop = useRef<(() => void) | null>(null);
  const talkSpoken = useRef<string | null>(null);
  const talkOn = useRef(false);
  talkOn.current = talk;
  const hear = () => {
    if (!talkOn.current) return;
    let heard = "";
    setHearing(true);
    talkStop.current = listen(
      (t) => {
        heard = t;
        setDraft(t);
      },
      (err) => {
        setHearing(false);
        talkStop.current = null;
        if (!talkOn.current) return;
        if (heard.trim()) sendRef.current(heard);
        else if (err && !/Didn't hear/.test(err)) {
          setTalk(false);
          useShell.getState().toast({ tone: "danger", title: "Talk", body: err });
        } else window.setTimeout(hear, 250);
      },
    );
  };
  const toggleTalk = () => {
    if (talk) {
      setTalk(false);
      talkStop.current?.();
      stopSpeaking();
      return;
    }
    talkSpoken.current = lastMsg?.id ?? null;
    talkOn.current = true;
    setTalk(true);
    hear();
  };
  useEffect(() => {
    if (!talk || !lastMsg || lastMsg.role !== "assistant" || lastMsg.status !== "done") return;
    if (talkSpoken.current === lastMsg.id) return;
    talkSpoken.current = lastMsg.id;
    speak(spokenGist(withoutDoneNote(lastMsg.content)), () => window.setTimeout(hear, 200));
  }, [talk, lastMsg?.id, lastMsg?.status]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => () => talkStop.current?.(), []);

  const stop = () => {
    const id = activeRequestFor(realm.slug);
    if (id) useChat.getState().stop(id);
  };

  const ml = vault.models[aiProvider];

  return (
    <aside
      aria-label="AI Drawer"
      aria-hidden={!open}
      data-pinned={pinned || undefined}
      className={`k-glass-strong !bg-[var(--k-panel)] absolute right-2 z-[9500] flex w-[420px] max-w-[calc(100vw-16px)] flex-col overflow-hidden rounded-[16px] shadow-[0_0_0_1px_rgb(0_0_0/0.5),0_24px_80px_rgb(0_0_0/0.6)] ${
        pinned ? "top-[38px] bottom-2 z-[8000]" : "top-[38px] bottom-2"
      }`}
      style={{
        transform: open ? "none" : "translateX(calc(100% + 16px))",
        visibility: open ? "visible" : "hidden",
        transition: open
          ? "transform 420ms var(--ease-out-quint), visibility 0s"
          : "transform 320ms cubic-bezier(0.4,0,1,1), visibility 0s linear 320ms",
      }}
    >
      {/* Header */}
      <div className="relative flex h-[46px] shrink-0 items-center gap-2.5 border-b border-white/[0.06] px-3.5">
        {/* While an agent works, a light runs along the top edge of the chat. */}
        {streaming && (
          <div className="pointer-events-none absolute inset-x-0 -bottom-px h-px overflow-hidden" aria-hidden="true">
            <div className="h-full w-1/3 animate-k-sweep bg-gradient-to-r from-transparent via-accent to-transparent" />
          </div>
        )}
        <Orb size={18} live={streaming} />
        <AgentPicker />
        <AutonomyPill realmSlug={realm.slug} value={realm.autonomy} />
        <span
          title={realm.name}
          className="flex h-[22px] [@media(pointer:coarse)]:h-11 max-w-[110px] shrink-0 items-center gap-1.5 rounded-full bg-white/[0.05] px-2 text-[11px] whitespace-nowrap text-mute shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]"
        >
          <span className="size-[5px] shrink-0 rounded-full bg-realm" />
          <span className="truncate">{realm.name}</span>
        </span>
        {messages.length > 0 && (
          <button
            aria-label="Clear conversation"
            title="Clear conversation"
            disabled={streaming}
            onClick={() => useChat.getState().clear(realm.slug, realm.id)}
            className="grid size-7 place-items-center rounded-[7px] text-faint transition-colors [@media(pointer:coarse)]:size-11 hover:bg-white/[0.07] hover:text-ink disabled:opacity-30"
          >
            <Trash2 className="size-3.5" />
          </button>
        )}
        {/* Pinning needs room beside the desktop; a phone or narrow window has none. */}
        {roomy && (
          <button
            aria-label={pinned ? "Unpin chat from the side" : "Pin chat to the side"}
            title={pinned ? "Unpin: slide the chat away again" : "Pin: keep the chat open at the side"}
            onClick={() =>
              void useAppearance
                .getState()
                .change({ chat: pinned ? "drawer" : "pinned" }, pinned ? "Unpinned the chat" : "Pinned the chat to the side")
            }
            className={`grid size-7 place-items-center rounded-[7px] transition-colors [@media(pointer:coarse)]:size-11 hover:bg-white/[0.07] hover:text-ink ${pinned ? "text-accent" : "text-faint"}`}
          >
            {pinned ? <PinOff className="size-4" /> : <Pin className="size-4" />}
          </button>
        )}
        {!pinned && (
          <button
            aria-label="Close drawer"
            onClick={() => useShell.getState().setDrawer(false)}
            className="grid size-7 place-items-center rounded-[7px] text-faint transition-colors [@media(pointer:coarse)]:size-11 hover:bg-white/[0.07] hover:text-ink"
          >
            <X className="size-4" />
          </button>
        )}
      </div>

      {/* Transcript */}
      <div ref={scrollRef} className="min-h-0 flex-1 overflow-y-auto px-4 py-4">
        {messages.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center text-center">
            <Orb size={84} />
            <div className="mt-6 text-[16px] font-semibold tracking-[-0.015em] text-ink">What do you need?</div>
            <p className="mt-1.5 max-w-[300px] text-[12.5px] leading-relaxed text-mute">
              Ask, or tell it to do something: add tasks, write and read your files, build apps, look things up, set reminders.
              {desktop ? (
                <>
                  {" "}
                  This chat belongs to <span className="text-ink">{realm.name}</span>.
                </>
              ) : (
                " This preview has no Kestrel behind it, so nothing will run."
              )}
            </p>
            {desktop && !vault.status?.some((s) => s.hasKey && s.provider !== "ollama") && (
              <button className="k-btn mt-4" onClick={() => openApp("vault", { section: "providers" })}>
                Use your own AI key (optional)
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
                  className="rounded-[9px] bg-white/[0.03] px-3 py-2 text-left text-[12px] text-ink/75 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.05)] transition-colors hover:bg-white/[0.06] hover:text-ink"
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
                  <div className="max-w-[85%] animate-k-pop rounded-[14px] rounded-br-[5px] bg-white/[0.08] px-3.5 py-2 text-[13px] leading-relaxed whitespace-pre-wrap text-ink shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)] select-text">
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

      {/* A reply that hit the step limit, even after a reload (review 122: the setup's
          "Keep going" was gone and "continue" made a one-off to-do instead). */}
      {pausedLast && !streaming && approvals.length === 0 && (
        <div className="shrink-0 px-3 pb-2">
          <div
            className="flex items-center gap-3 rounded-[12px] bg-white/[0.04] px-3 py-2.5 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.08)]"
            data-testid="chat-paused"
          >
            <span className="min-w-0 flex-1 text-[12.5px] text-mute">Kestrel stopped partway. Keep going to finish the rest.</span>
            <button
              className="k-btn k-btn-accent !h-9"
              data-testid="chat-continue"
              onClick={() => {
                if (!model) return setPicker(true);
                // After a reload the reply no longer names its agent: a setup build is the one
                // that set the look or made specialists.
                const setup =
                  pausedLast.agent === "Setup guide" ||
                  !!pausedLast.tools?.some((t) => t.name === "set_appearance" || t.name === "create_agent");
                void useChat
                  .getState()
                  .send(
                    realm.slug,
                    "Continue the plan from your last reply: build the items not built yet, skipping anything already built.",
                    {
                      provider: aiProvider,
                      model,
                      realmId: realm.id,
                      agentId: setup ? SETUP_AGENT_ID : useTeam.getState().activeId,
                      agentName: setup ? "Setup guide" : useTeam.getState().agents.find((a) => a.id === useTeam.getState().activeId)?.name,
                      auto: autoOn,
                    },
                  );
              }}
            >
              Keep going
            </button>
          </div>
        </div>
      )}
      {/* Pending approvals — the only time Kestrel interrupts you. */}
      {approvals.length > 0 && (
        <div className="max-h-[50%] shrink-0 space-y-2 overflow-y-auto px-3 pb-2">
          {approvals.length > 1 && (
            // Several waiting ("send these 8 replies?"): one tap for all, after reading them.
            <div
              className="flex items-center gap-2 rounded-[10px] bg-white/[0.04] px-3 py-2 text-[12px] text-mute"
              data-testid="approve-all"
            >
              <span className="flex-1">{approvals.length} actions are waiting for you.</span>
              <button
                className="k-btn k-btn-accent !h-7"
                onClick={() => approvals.forEach((a) => useChat.getState().respond(a.approvalId, true))}
              >
                Allow all {approvals.length}
              </button>
              <button className="k-btn !h-7" onClick={() => approvals.forEach((a) => useChat.getState().respond(a.approvalId, false))}>
                Deny all
              </button>
            </div>
          )}
          {approvals.map((a) => (
            <ApprovalCard key={a.approvalId} a={a} />
          ))}
        </div>
      )}

      {/* Composer */}
      <div className="shrink-0 p-3 pt-0">
        {queued && (
          <div className="mb-1.5 flex items-center gap-2 px-1 text-[11.5px] text-faint" data-testid="queued">
            <span className="min-w-0 flex-1 truncate">Sends when this reply finishes: “{queued}”</span>
            <button className="shrink-0 text-accent hover:underline" onClick={stop} data-testid="send-now">
              Stop reply and send now
            </button>
          </div>
        )}
        <div className="rounded-[13px] bg-black/30 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.08)] transition-shadow focus-within:shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--k-accent)_55%,transparent),0_0_0_3px_color-mix(in_oklab,var(--k-accent)_12%,transparent)]">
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
              <span className="truncate">
                {autoOn
                  ? "Auto"
                  : model
                    ? aiProvider === "kilo" && model.endsWith("/free")
                      ? "Free model"
                      : `${aiProvider} · ${model}`
                    : "Choose a model"}
              </span>
              <ChevronDown className="size-3 shrink-0" />
            </button>
            {picker && (
              <div className="k-glass-strong k-shadow-pop absolute bottom-[34px] left-1 flex max-h-[380px] w-[330px] animate-k-drop flex-col overflow-hidden rounded-[11px]">
                {inServer() && (
                  <button
                    data-testid="model-auto"
                    onClick={() => {
                      useSettings.getState().set({ autoModel: true });
                      setPicker(false);
                    }}
                    className={`border-b border-white/[0.06] px-3 py-2 text-left transition-colors hover:bg-white/[0.04] ${autoOn ? "bg-white/[0.06]" : ""}`}
                  >
                    <div className="flex items-center gap-2 text-[12px] text-ink">
                      Auto {autoOn && <span className="text-[10.5px] text-accent">on</span>}
                    </div>
                    <div className="mt-0.5 text-[11px] leading-snug text-mute">
                      Picks the model for each step from the ones you've connected
                      {connected.some((p) => p !== "kilo" && p !== "ollama")
                        ? ": the free model for chores, a fast one for writing, the strongest for code and planning, Gemini for research when you have it."
                        : ". Right now that's the free model for everything; connect Claude, GPT or Gemini in Settings → AI models and Auto uses each where it's best."}
                    </div>
                  </button>
                )}
                {autoOn && !manual ? (
                  <button className="px-3 py-2 text-left text-[11.5px] text-faint hover:text-ink" onClick={() => setManual(true)}>
                    Pick a model yourself…
                  </button>
                ) : (
                  <>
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
                            Add one in Settings → AI models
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
                  </>
                )}
              </div>
            )}
            <div className="ml-auto flex items-center gap-1.5">
              {canListen() && canSpeak() && (
                <button
                  aria-label={talk ? "End Talk mode" : "Talk mode"}
                  aria-pressed={talk}
                  title={
                    talk
                      ? hearing
                        ? "Listening — tap to end"
                        : "Talk mode is on — tap to end"
                      : "Talk mode: speak, Kestrel does it and answers out loud"
                  }
                  onClick={toggleTalk}
                  className={`grid size-[26px] place-items-center rounded-[8px] [@media(pointer:coarse)]:size-11 transition-colors ${talk ? (hearing ? "animate-k-pulse bg-accent text-accent-ink" : "bg-accent/20 text-accent") : "bg-white/[0.08] text-mute hover:text-ink"}`}
                >
                  <Headphones className="size-3.5" />
                </button>
              )}
              {canSpeak() && (
                <button
                  aria-label={speakReplies ? "Stop reading replies aloud" : "Read replies aloud"}
                  aria-pressed={speakReplies}
                  title={speakReplies ? "Replies are read aloud" : "Read replies aloud"}
                  onClick={() => {
                    if (speakReplies) stopSpeaking();
                    useSettings.getState().set({ speakReplies: !speakReplies });
                  }}
                  className={`grid size-[26px] place-items-center rounded-[8px] text-[13px] [@media(pointer:coarse)]:size-11 transition-colors ${speakReplies ? "bg-accent/20 text-accent" : "bg-white/[0.08] text-mute hover:text-ink"}`}
                >
                  {speakReplies ? <Volume2 className="size-3.5" /> : <VolumeX className="size-3.5" />}
                </button>
              )}
              {!streaming && !talk && (
                <MicButton
                  onText={(t) => setDraft(t)}
                  onDone={(t) => send(t)}
                  onError={(m) => useShell.getState().toast({ tone: "danger", title: "Voice", body: m })}
                />
              )}
              {streaming ? (
                <button
                  aria-label="Stop"
                  title="Stop"
                  onClick={stop}
                  className="grid size-[26px] place-items-center rounded-[8px] [@media(pointer:coarse)]:size-11 bg-white/[0.12] text-ink transition-transform active:scale-95"
                >
                  <Square className="size-3" fill="currentColor" />
                </button>
              ) : (
                <button
                  aria-label="Send"
                  onClick={() => send()}
                  disabled={!draft.trim()}
                  className="grid size-[26px] place-items-center rounded-[8px] [@media(pointer:coarse)]:size-11 bg-accent text-accent-ink transition-[opacity,transform] active:scale-95 disabled:opacity-25"
                >
                  <ArrowUp className="size-3.5" strokeWidth={2.5} />
                </button>
              )}
            </div>
          </div>
        </div>
        <div className="mt-2 flex items-center justify-between px-1 text-[10.5px] text-faint [@media(pointer:coarse)]:hidden">
          <span>Enter to send · Shift+Enter for a new line</span>
          <span className="k-kbd">{MOD}J</span>
        </div>
      </div>
    </aside>
  );
}

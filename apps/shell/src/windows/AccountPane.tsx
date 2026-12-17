import { useEffect, useState } from "react";
import qrcode from "qrcode-generator";
import {
  deleteAccount,
  downloadMyData,
  endSessions,
  listSessions,
  newRecoveryCode,
  serverMe,
  signOut,
  twoStepConfirm,
  twoStepOff,
  twoStepOn,
  twoStepStart,
  addPasskey,
  deviceName,
  listPasskeys,
  passkeysSupported,
  removePasskey,
  securityChanged,
  securityStatus,
  type Passkey,
  type SignedIn,
} from "../lib/server";
import { relativeTime } from "../lib/time";
import { disablePush, enablePush, pushState, testPush, type PushState } from "../lib/notifications";
import { billing, type BillingInfo } from "../lib/billing";
import { restartOnboarding } from "../components/Onboarding";
import { claudeHistory, connector, wallet, type ClaudeImportSummary } from "../lib/host";
import { lockDown, openApp } from "../lib/actions";
import { setBreached } from "../lib/breaches";
import { CircleAlert, CircleCheck } from "lucide-react";

/** Kestrel inside Claude: a private connector address for claude.ai and Claude Code. */
export function ConnectClaude({ bare = false }: { bare?: boolean } = {}) {
  const [url, setUrl] = useState<string | null>(null);
  const [shown, setShown] = useState(false);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const get = (rotate: boolean) =>
    void connector
      .url(rotate)
      .then((u) => {
        setUrl(u);
        setShown(true);
        setCopied(false);
      })
      .catch((e) => setError(e instanceof Error ? e.message : String(e)));
  const copy = () =>
    void navigator.clipboard?.writeText(url ?? "").then(
      () => setCopied(true),
      () => setCopied(false),
    );
  return (
    <div
      className={bare ? "" : "mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]"}
      data-testid={bare ? undefined : "connect-claude"}
    >
      {!bare && <div className="text-[13px] font-medium text-ink">Use Kestrel from Claude</div>}
      <p className="mt-1 text-[12px] leading-relaxed text-mute">
        Add Kestrel as a connector in Claude and the Claude you already use can see your tasks, memory, chats and files here — and add
        tasks, build apps and set up routines for you, from any Claude chat. Risky steps still wait for you in Kestrel.
      </p>
      <ol className="mt-2 list-decimal space-y-0.5 pl-5 text-[12px] text-mute">
        <li>Copy your private address below.</li>
        <li>
          In claude.ai (or the Claude app): Settings → Connectors → <span className="text-ink">Add custom connector</span>, name it Kestrel,
          paste the address.{" "}
          <a href="https://claude.ai/settings/connectors" target="_blank" rel="noopener" className="text-accent hover:underline">
            Open Claude's connectors
          </a>
        </li>
        <li>In a chat, turn Kestrel on in the tools menu and ask: “what's on my list today?”</li>
      </ol>
      {shown && url ? (
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <code
            className="min-w-0 flex-1 truncate rounded-[8px] bg-black/30 px-2.5 py-2 font-mono text-[11.5px] text-ink select-all"
            data-testid="connector-url"
          >
            {url}
          </code>
          <button className="k-btn k-btn-accent" onClick={copy}>
            {copied ? "Copied" : "Copy"}
          </button>
          <button className="k-btn" onClick={() => get(true)} title="Make a new address; the old one stops working">
            New address
          </button>
        </div>
      ) : (
        <button className="k-btn k-btn-accent mt-3" onClick={() => get(false)}>
          Show my connector address
        </button>
      )}
      <p className="mt-2 text-[11px] text-faint">
        Anyone with this address can use your Kestrel — keep it private. “New address” cuts off the old one.
      </p>
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </div>
  );
}

/** Bring Claude history in: the data export becomes searchable past chats + memories. */
export function ClaudeHistory() {
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState(0);
  const [done, setDone] = useState<ClaudeImportSummary | null>(null);
  const [error, setError] = useState<string | null>(null);
  const pick = async (file: File | undefined) => {
    if (!file) return;
    setError(null);
    setDone(null);
    if (file.size > 200 * 1024 * 1024) {
      setError("That file is over 200 MB. Open the zip and pick just conversations.json.");
      return;
    }
    setBusy(true);
    setProgress(0);
    try {
      setDone(await claudeHistory.importFile(file, setProgress));
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="mt-3 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]" data-testid="claude-history">
      <div className="text-[13px] font-medium text-ink">Bring your Claude chats here</div>
      <p className="mt-1 text-[12px] leading-relaxed text-mute">
        Kestrel reads your Claude export: every chat and project becomes searchable here, and what Claude remembered about you becomes
        Kestrel memory, so its agents start out knowing you.
      </p>
      <ol className="mt-2 list-decimal space-y-0.5 pl-5 text-[12px] text-mute">
        <li>
          In claude.ai: Settings → Privacy → <span className="text-ink">Export data</span>. Claude emails you a link to a .zip.
        </li>
        <li>Download it, then pick it below (on iPad it's in Files → Downloads).</li>
      </ol>
      <label className={`k-btn k-btn-accent mt-3 inline-flex cursor-pointer ${busy ? "pointer-events-none opacity-60" : ""}`}>
        {busy
          ? progress > 0 && progress < 1
            ? `Uploading… ${Math.round(progress * 100)}%`
            : "Reading your chats…"
          : "Choose the export file"}
        <input
          type="file"
          accept=".zip,.json,application/zip,application/json"
          className="hidden"
          data-testid="claude-history-file"
          onChange={(e) => void pick(e.target.files?.[0])}
        />
      </label>
      {done && (
        <p className="mt-2 text-[12px] text-ink" data-testid="claude-history-done">
          Brought in {done.conversations} chats ({done.messages} messages)
          {done.projects ? `, ${done.projects} projects` : ""}
          {done.memories ? ` and ${done.memories} memories` : ""}. Ask Kestrel about anything you discussed.
        </p>
      )}
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </div>
  );
}

const gb = (n: number) =>
  n >= 1024 ** 3 ? `${(n / 1024 ** 3).toFixed(n >= 10 * 1024 ** 3 ? 0 : 1)} GB` : `${Math.max(0, Math.round(n / 1024 ** 2))} MB`;

interface TelegramState {
  connected: boolean;
  bot?: string;
  linked?: boolean;
  code?: string | null;
}

async function tg<T>(path: string, body?: unknown): Promise<T> {
  const res = await fetch(path, {
    method: body === undefined ? "GET" : "POST",
    credentials: "same-origin",
    headers: { "X-Kestrel": "1", ...(body === undefined ? {} : { "Content-Type": "application/json" }) },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const json = (await res.json().catch(() => ({}))) as T & { error?: string };
  if (!res.ok) throw new Error(json.error ?? `Error ${res.status}`);
  return json;
}

/** Text your Kestrel from Telegram: your own bot, one linked chat. */
export function Telegram() {
  const [st, setSt] = useState<TelegramState | null>(null);
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const load = () =>
    void tg<TelegramState>("/v1/telegram")
      .then(setSt)
      .catch(() => setSt({ connected: false }));
  useEffect(load, []);
  // Waiting for the pairing message: check every few seconds.
  useEffect(() => {
    if (!st?.connected || st.linked) return;
    const t = window.setInterval(load, 3000);
    return () => window.clearInterval(t);
  }, [st?.connected, st?.linked]);
  const run = async (fn: () => Promise<TelegramState>) => {
    setBusy(true);
    setError(null);
    try {
      setSt(await fn());
      setToken("");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]" data-testid="telegram">
      <div className="text-[13px] font-medium text-ink">Text Kestrel from Telegram</div>
      {!st ? null : !st.connected ? (
        <>
          <ol className="mt-2 list-decimal space-y-1 pl-4 text-[12px] text-mute">
            <li>
              In Telegram, message <span className="font-mono text-ink/90">@BotFather</span>, send{" "}
              <span className="font-mono text-ink/90">/newbot</span> and pick a name.
            </li>
            <li>Copy the token it sends you and paste it here. It's stored encrypted; nobody sees it again.</li>
          </ol>
          <div className="mt-3 flex flex-wrap gap-2">
            <input
              type="password"
              className="k-input min-w-[240px] flex-1 font-mono"
              placeholder="123456789:ABC…"
              aria-label="Bot token"
              value={token}
              onChange={(e) => setToken(e.target.value)}
              autoComplete="off"
            />
            <button
              className="k-btn k-btn-accent"
              disabled={busy || !token.trim()}
              onClick={() => void run(() => tg<TelegramState>("/v1/telegram/connect", { token: token.trim() }))}
            >
              {busy ? "Checking…" : "Connect"}
            </button>
          </div>
        </>
      ) : !st.linked ? (
        <div className="mt-2 text-[12px] text-mute">
          Last step: open your bot and send this code. Only that chat will be able to talk to your Kestrel.
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <span className="rounded-[8px] bg-black/30 px-3 py-1.5 font-mono text-[16px] tracking-[0.2em] text-ink">{st.code}</span>
            <a className="k-btn k-btn-accent" href={`https://t.me/${st.bot}?start=${st.code}`} target="_blank" rel="noreferrer">
              Open @{st.bot}
            </a>
            <span className="text-faint">Waiting…</span>
          </div>
        </div>
      ) : (
        <p className="mt-1 text-[12px] text-mute">
          Linked to <span className="text-ink">@{st.bot}</span>. Text it anything — on the road, your phone's dictation works. Things that
          need your OK wait for you here.
        </p>
      )}
      {st?.connected && (
        <button className="k-btn mt-3" disabled={busy} onClick={() => void run(() => tg<TelegramState>("/v1/telegram/disconnect", {}))}>
          Disconnect
        </button>
      )}
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </div>
  );
}

/** Kestrel Cloud plan: shown only with limits this server actually enforces. */
function Plans() {
  const [info, setInfo] = useState<BillingInfo | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const back = new URLSearchParams(window.location.search).get("billing");
  useEffect(() => {
    void billing
      .info()
      .then(setInfo)
      .catch((e) => setError(e instanceof Error ? e.message : String(e)));
  }, []);
  const go = async (fn: () => Promise<{ url: string }>) => {
    setBusy(true);
    setError(null);
    try {
      window.location.href = (await fn()).url;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setBusy(false);
    }
  };
  if (!info) return error ? <p className="mt-6 text-[12px] text-danger">{error}</p> : null;
  const current = info.state?.plan ?? "free";
  const paid = current !== "free" && ["active", "trialing", "past_due"].includes(info.state?.status ?? "");
  const headline = info.owner
    ? "You own this server — no limits apply to you."
    : !info.available
      ? "Everything is free while paid plans aren't open on this server."
      : paid
        ? `${info.plans.find((p) => p.id === current)?.name ?? ""}${
            info.state?.renewsAt
              ? ` · ${info.state.cancelAtPeriodEnd ? "ends" : "renews"} ${new Date(info.state.renewsAt).toLocaleDateString()}`
              : ""
          }`
        : "Free";
  // The card for the plan they're on now (owners have no plan: no limits apply to them).
  const mine = info.owner ? null : paid ? current : "free";
  return (
    <div className="mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]" data-testid="plans">
      <div className="flex items-baseline gap-2">
        <div className="text-[13px] font-medium text-ink">Plan</div>
        <div className="text-[12px] text-mute">{headline}</div>
      </div>
      {back === "done" && <p className="mt-2 text-[12px] text-ink">Thanks — your plan updates as soon as Stripe confirms the payment.</p>}
      {info.available && !info.owner && (
        <p className="mt-1 font-mono text-[11px] text-faint">
          {info.routineRunsLeft != null ? `${info.routineRunsLeft} routine runs left today · ` : "Routines: no daily cap · "}
          {info.storageLimit != null ? `${gb(info.storageUsed ?? 0)} of ${gb(info.storageLimit)} for files` : "files: no cap"}
        </p>
      )}
      <div className="mt-3 grid gap-2 sm:grid-cols-3">
        {info.plans.map((p) => (
          <div
            key={p.id}
            className={`rounded-[10px] p-3 ${
              p.id === mine
                ? "bg-accent/[0.08] shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--k-accent)_40%,transparent)]"
                : "bg-black/20 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]"
            }`}
            data-current={p.id === mine ? "" : undefined}
          >
            <div className="flex items-baseline justify-between">
              <span className="text-[13px] font-medium text-ink">
                {p.name}
                {p.id === mine && (
                  <span className="ml-1.5 rounded-full bg-accent/15 px-1.5 py-px text-[10.5px] font-medium text-accent">Your plan</span>
                )}
              </span>
              <span className="font-mono text-[12px] text-mute">{p.price ? `$${p.price}/mo` : "$0"}</span>
            </div>
            <ul className="mt-2 space-y-1 text-[11.5px] text-mute">
              {p.lines.map((l) => (
                <li key={l}>{l}</li>
              ))}
            </ul>
            {info.available && !info.owner && p.id !== "free" && !paid && (
              <button
                className="k-btn k-btn-accent mt-3 w-full justify-center"
                disabled={busy}
                onClick={() => void go(() => billing.checkout(p.id as "pro" | "max"))}
              >
                Choose {p.name}
              </button>
            )}
          </div>
        ))}
      </div>
      {paid && (
        <button className="k-btn mt-3" disabled={busy} onClick={() => void go(() => billing.portal())}>
          Change plan, card or cancel
        </button>
      )}
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </div>
  );
}

const PUSH_TEXT: Record<PushState, string> = {
  unsupported: "This browser can't receive notifications.",
  "needs-install": "On iPhone and iPad, add Kestrel to your Home Screen first (Share → Add to Home Screen), then open it from there.",
  off: "Get a notification when a routine finishes, an agent needs your OK, or a reply is ready while Kestrel is closed.",
  blocked: "Notifications are blocked for Kestrel in this device's settings. Allow them there, then come back.",
  on: "On for this device. Kestrel notifies you when work finishes or needs you while it's closed.",
};

function Notifications() {
  const [state, setState] = useState<PushState | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const refresh = () => void pushState().then(setState);
  useEffect(refresh, []);
  const run = async (fn: () => Promise<unknown>, done?: string) => {
    setBusy(true);
    setNote(null);
    try {
      await fn();
      if (done) setNote(done);
    } catch (e) {
      setNote(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
      refresh();
    }
  };
  return (
    <div className="mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]" data-testid="push-pane">
      <div className="text-[13px] font-medium text-ink">Notifications on this device</div>
      <p className="mt-1 text-[12px] text-mute">{state ? PUSH_TEXT[state] : "Checking…"}</p>
      <div className="mt-3 flex flex-wrap gap-2">
        {state === "off" && (
          <button
            className="k-btn k-btn-accent"
            disabled={busy}
            onClick={() => void run(enablePush, "Notifications are on for this device.")}
          >
            Turn on notifications
          </button>
        )}
        {state === "on" && (
          <>
            <button
              className="k-btn"
              disabled={busy}
              onClick={() =>
                void run(async () => {
                  if (!(await testPush())) throw new Error("The test didn't reach this device. Try turning notifications off and on.");
                }, "Sent. It should appear in a few seconds.")
              }
            >
              Send a test
            </button>
            <button className="k-btn" disabled={busy} onClick={() => void run(disablePush)}>
              Turn off
            </button>
          </>
        )}
      </div>
      {note && <p className="mt-2 text-[12px] text-mute">{note}</p>}
    </div>
  );
}

/** Share Kestrel: the sign-up link (Share sheet on iPad and phones, or Copy). */
function Invite() {
  const link = `${window.location.origin}/?start`;
  const [note, setNote] = useState<string | null>(null);
  const canShare = typeof navigator !== "undefined" && typeof navigator.share === "function";
  return (
    <div className="mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]" data-testid="invite">
      <div className="text-[13px] font-medium text-ink">Invite someone</div>
      <p className="mt-1 text-[12px] text-mute">They get their own Kestrel, free to start. Nothing of yours is shared.</p>
      <div className="mt-3 flex flex-wrap items-center gap-2">
        <span className="min-w-0 flex-1 truncate rounded-[8px] bg-black/30 px-2.5 py-1.5 font-mono text-[12px] text-ink select-all">
          {link}
        </span>
        {canShare && (
          <button
            className="k-btn k-btn-accent"
            onClick={() => void navigator.share({ title: "Kestrel", text: "I've been using Kestrel. Try it:", url: link }).catch(() => {})}
          >
            Share
          </button>
        )}
        <button
          className="k-btn"
          onClick={() =>
            void navigator.clipboard
              ?.writeText(link)
              .then(() => setNote("Copied"))
              .catch(() => setNote("Copy isn't available here"))
          }
        >
          {note ?? "Copy"}
        </button>
      </div>
    </div>
  );
}

/** A fresh recovery code (the way back in if the password is forgotten). Shown once. */
const CARD = "mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]";

/** The authenticator app's QR code, drawn as an SVG path (no image leaves this page). */
function Qr({ text }: { text: string }) {
  const q = qrcode(0, "M");
  q.addData(text);
  q.make();
  const n = q.getModuleCount();
  let d = "";
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) if (q.isDark(y, x)) d += `M${x + 2} ${y + 2}h1v1h-1z`;
  return (
    <svg
      viewBox={`0 0 ${n + 4} ${n + 4}`}
      className="size-[168px] rounded-[8px] bg-[#fff]"
      role="img"
      aria-label="QR code for your authenticator app"
    >
      <path d={d} fill="#000" shapeRendering="crispEdges" />
    </svg>
  );
}

/** Two-step sign-in: a code from an authenticator app after the password. */
/** One look at how safe the account is, each gap with the button that closes it. */
function SecurityCheckup() {
  const [state, setState] = useState<{
    twoStep: boolean;
    recovery: boolean;
    passkeys: number;
    weak: number;
    reused: number;
    logins: number;
  } | null>(null);
  useEffect(() => {
    let live = true;
    const load = () =>
      void Promise.all([securityStatus(), wallet.list().catch(() => [])])
        .then(([s, items]) => {
          const logins = items.filter((i) => i.kind === "login");
          if (live)
            setState({
              ...s,
              weak: logins.filter((l) => l.strength === "weak").length,
              reused: logins.filter((l) => (l.reused ?? 0) > 0).length,
              logins: logins.length,
            });
        })
        .catch(() => {});
    load();
    window.addEventListener("kestrel:security-changed", load);
    return () => {
      live = false;
      window.removeEventListener("kestrel:security-changed", load);
    };
  }, []);
  if (!state) return null;
  const goTo = (id: string) => document.querySelector(`[data-testid="${id}"]`)?.scrollIntoView({ behavior: "smooth", block: "center" });
  const passwords = () => openApp("vault", { section: "wallet" });
  const rows: { ok: boolean; title: string; detail: string; fix: string; act: () => void }[] = [
    {
      ok: state.passkeys > 0 || state.twoStep,
      title: "More than a password to sign in",
      detail:
        state.passkeys > 0
          ? `${state.passkeys} passkey${state.passkeys === 1 ? "" : "s"} saved${state.twoStep ? ", two-step sign-in on" : ""}.`
          : state.twoStep
            ? "Two-step sign-in is on."
            : "Someone with only your password could get in. Add a passkey or turn on two-step sign-in.",
      fix: "Add a passkey",
      act: () => goTo("passkeys"),
    },
    {
      ok: state.recovery,
      title: "A recovery code is saved",
      detail: state.recovery ? "You can get back in without email." : "Without one, a forgotten password can lock you out for good.",
      fix: "Make one",
      act: () => goTo("recovery"),
    },
    // With no saved logins there's nothing to call strong or unique (live check: both were
    // ticked on an account that had only a card). Those two rows wait for a login.
    ...(state.logins === 0
      ? []
      : [
          {
            ok: state.weak === 0,
            title: "Saved passwords are strong",
            detail: state.weak
              ? `${state.weak} saved password${state.weak === 1 ? " is" : "s are"} weak.`
              : "None of your saved passwords are weak.",
            fix: "Review",
            act: passwords,
          },
          {
            ok: state.reused === 0,
            title: "No password used twice",
            detail: state.reused
              ? `${state.reused} saved logins share a password with another site.`
              : "Every saved login has its own password.",
            fix: "Review",
            act: passwords,
          },
        ]),
  ];
  const done = rows.filter((r) => r.ok).length;
  return (
    <div className="mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]" data-testid="security-checkup">
      <div className="flex items-center gap-2">
        <div className="text-[13px] font-medium text-ink">Security checkup</div>
        <span
          className={`rounded-[5px] px-1.5 py-px text-[10.5px] ${done === rows.length ? "bg-ok/15 text-ok" : "bg-accent/15 text-accent"}`}
        >
          {done} of {rows.length} done
        </span>
      </div>
      <div className="mt-3 h-1.5 overflow-hidden rounded-full bg-white/[0.06]">
        <div
          className={`h-full rounded-full ${done === rows.length ? "bg-ok" : "bg-accent"}`}
          style={{ width: `${(done / rows.length) * 100}%` }}
        />
      </div>
      <ul className="mt-3 space-y-1">
        {rows.map((r) => (
          <li key={r.title} className="flex items-start gap-3 rounded-[8px] px-2 py-1.5">
            {r.ok ? (
              <CircleCheck className="mt-0.5 size-4 shrink-0 text-ok" />
            ) : (
              <CircleAlert className="mt-0.5 size-4 shrink-0 text-mute" data-testid="checkup-todo" />
            )}
            <div className="min-w-0 flex-1">
              <div className="text-[13px] text-ink">{r.title}</div>
              <div className="text-[11.5px] text-faint">{r.detail}</div>
            </div>
            {!r.ok && (
              <button className="k-btn !h-7 shrink-0 !text-[11.5px]" onClick={r.act}>
                {r.fix}
              </button>
            )}
          </li>
        ))}
      </ul>
      {state.logins > 0 && <BreachCheck onReview={passwords} />}
    </div>
  );
}

/**
 * Are any saved passwords in a known data breach? Asks Have I Been Pwned on request only;
 * Rust sends the first 5 characters of each password's hash, never the password.
 */
function BreachCheck({ onReview }: { onReview: () => void }) {
  const [found, setFound] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const run = () => {
    setBusy(true);
    setError(null);
    void wallet
      .breached()
      .then((ids) => {
        setBreached(ids);
        setFound(ids.length);
      })
      .catch((e) => setError(e instanceof Error ? e.message : String(e)))
      .finally(() => setBusy(false));
  };
  return (
    <div className="mt-1 flex items-start gap-3 rounded-[8px] px-2 py-1.5" data-testid="breach-check">
      {found === 0 ? (
        <CircleCheck className="mt-0.5 size-4 shrink-0 text-ok" />
      ) : (
        <CircleAlert className={`mt-0.5 size-4 shrink-0 ${found ? "text-danger" : "text-faint"}`} />
      )}
      <div className="min-w-0 flex-1">
        <div className="text-[13px] text-ink">Saved passwords aren't in a data breach</div>
        <div className="text-[11.5px] text-faint">
          {error ??
            (found === null
              ? "Checks known breaches. Only the first 5 characters of a scrambled copy of each password leave Kestrel."
              : found === 0
                ? "None of your saved passwords showed up in a known breach."
                : `${found} saved password${found === 1 ? " is" : "s are"} in a known breach. Change ${found === 1 ? "it" : "them"} on that site.`)}
        </div>
      </div>
      {found ? (
        <button className="k-btn !h-7 shrink-0 !text-[11.5px]" onClick={onReview}>
          Review
        </button>
      ) : (
        found === null && (
          <button className="k-btn !h-7 shrink-0 !text-[11.5px]" disabled={busy} onClick={run}>
            {busy ? "Checking…" : "Check now"}
          </button>
        )
      )}
    </div>
  );
}

/** Sign in with Face ID, Touch ID, Windows Hello or a security key instead of typing a password. */
function Passkeys() {
  const [list, setList] = useState<Passkey[] | null>(null);
  const [adding, setAdding] = useState(false);
  const [pass, setPass] = useState("");
  const [name, setName] = useState(deviceName);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const supported = passkeysSupported();
  const load = () =>
    void listPasskeys()
      .then(setList)
      .catch(() => setList([]));
  useEffect(load, []);
  return (
    <div className={CARD} data-testid="passkeys">
      <div className="flex items-center gap-2 text-[13px] font-medium text-ink">
        Passkeys
        {!!list?.length && <span className="rounded-[5px] bg-ok/15 px-1.5 py-px text-[10.5px] text-ok">{list.length} saved</span>}
      </div>
      <p className="mt-1 text-[12px] text-mute">
        Sign in with Face ID, Touch ID, Windows Hello or a security key instead of typing your password. The key stays on your device;
        Kestrel keeps only a public half that can't be used to sign in anywhere.
      </p>
      {!!list?.length && (
        <ul className="mt-3 space-y-1" aria-label="Your passkeys">
          {list.map((k) => (
            <li key={k.id} className="flex items-center gap-3 rounded-[8px] px-2 py-1.5 hover:bg-white/[0.03]">
              <div className="min-w-0 flex-1">
                <div className="truncate text-[13px] text-ink">{k.name}</div>
                <div className="text-[11px] text-faint">
                  Added {relativeTime(k.created)} · {k.used ? `last used ${relativeTime(k.used)}` : "not used yet"}
                </div>
              </div>
              <button
                className="k-btn !h-7 !text-[11.5px]"
                aria-label={`Remove passkey ${k.name}`}
                onClick={() =>
                  void removePasskey(k.id).then((err) => {
                    setError(err);
                    load();
                    securityChanged();
                  })
                }
              >
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
      {!supported ? (
        <p className="mt-3 text-[12px] text-faint">
          This browser can't make passkeys here. Open Kestrel in Safari, Chrome, Edge or Firefox.
        </p>
      ) : adding ? (
        <form
          className="mt-3 flex flex-wrap items-center gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            setBusy(true);
            setError(null);
            void addPasskey(pass, name)
              .then((err) => {
                if (err === null) {
                  setAdding(false);
                  setPass("");
                  setNote("Passkey added. Next time, choose Sign in with a passkey.");
                  load();
                  securityChanged();
                } else if (err) setError(err);
              })
              .finally(() => setBusy(false));
          }}
        >
          <input
            type="password"
            autoFocus
            className="k-input max-w-[220px]"
            placeholder="Your Kestrel password"
            aria-label="Your Kestrel password"
            autoComplete="current-password"
            value={pass}
            onChange={(e) => setPass(e.target.value)}
          />
          <input
            className="k-input max-w-[160px]"
            aria-label="Passkey name"
            value={name}
            onChange={(e) => setName(e.target.value)}
            maxLength={60}
          />
          <button className="k-btn k-btn-accent" disabled={busy || !pass}>
            {busy ? "Waiting for your device…" : "Add"}
          </button>
          <button type="button" className="k-btn" onClick={() => setAdding(false)}>
            Cancel
          </button>
        </form>
      ) : (
        <button
          className="k-btn k-btn-accent mt-3"
          onClick={() => {
            setNote(null);
            setError(null);
            setAdding(true);
          }}
        >
          Add a passkey…
        </button>
      )}
      {note && <p className="mt-2 text-[12px] text-ok">{note}</p>}
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </div>
  );
}

function TwoStep() {
  const [on, setOn] = useState<boolean | null>(null);
  const [stage, setStage] = useState<"idle" | "password" | "scan" | "off">("idle");
  const [pass, setPass] = useState("");
  const [code, setCode] = useState("");
  const [setup, setSetup] = useState<{ secret: string; uri: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(
    () =>
      void twoStepOn()
        .then(setOn)
        .catch(() => setOn(false)),
    [],
  );
  const reset = () => {
    setStage("idle");
    setPass("");
    setCode("");
    setSetup(null);
    setError(null);
  };
  const run = async (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await f();
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className={CARD} data-testid="two-step">
      <div className="flex items-center gap-2 text-[13px] font-medium text-ink">
        Two-step sign-in
        {on && <span className="rounded-[5px] bg-ok/15 px-1.5 py-px text-[10.5px] text-ok">On</span>}
      </div>
      <p className="mt-1 text-[12px] text-mute">
        After your password, Kestrel asks for a 6-digit code from an authenticator app on your phone (Apple Passwords, Google Authenticator,
        1Password…). Someone with only your password can't get in.
      </p>
      {stage === "idle" &&
        on !== null &&
        (on ? (
          <button className="k-btn mt-3" onClick={() => setStage("off")}>
            Turn off…
          </button>
        ) : (
          <button className="k-btn k-btn-accent mt-3" onClick={() => setStage("password")}>
            Turn on…
          </button>
        ))}
      {(stage === "password" || stage === "off") && (
        <form
          className="mt-3 flex flex-wrap items-center gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            void run(async () => {
              if (stage === "off") {
                const err = await twoStepOff(pass);
                if (err) return setError(err);
                setOn(false);
                securityChanged();
                return reset();
              }
              const r = await twoStepStart(pass);
              if (typeof r === "string") return setError(r);
              setSetup(r);
              setPass("");
              setStage("scan");
            });
          }}
        >
          <input
            type="password"
            autoFocus
            className="k-input max-w-[240px]"
            placeholder="Your Kestrel password"
            aria-label="Your Kestrel password"
            autoComplete="current-password"
            value={pass}
            onChange={(e) => setPass(e.target.value)}
          />
          <button className={`k-btn ${stage === "off" ? "!text-danger" : "k-btn-accent"}`} disabled={busy || !pass}>
            {stage === "off" ? "Turn off" : "Next"}
          </button>
          <button type="button" className="k-btn" onClick={reset}>
            Cancel
          </button>
        </form>
      )}
      {stage === "scan" && setup && (
        <div className="mt-3 flex flex-wrap items-start gap-4">
          <Qr text={setup.uri} />
          <form
            className="min-w-[220px] flex-1 space-y-2"
            onSubmit={(e) => {
              e.preventDefault();
              void run(async () => {
                const err = await twoStepConfirm(code);
                if (err) return setError(err);
                setOn(true);
                securityChanged();
                reset();
              });
            }}
          >
            <p className="text-[12px] text-mute">
              Scan this with the authenticator app. On this phone?{" "}
              <a className="text-accent underline" href={setup.uri}>
                Add it to the app
              </a>
              . Or type this key:
            </p>
            <div className="rounded-[8px] bg-black/30 px-2.5 py-1.5 font-mono text-[12px] break-all text-ink select-all">
              {setup.secret.replace(/(.{4})/g, "$1 ").trim()}
            </div>
            <label className="k-label block" htmlFor="k-2fa-code">
              Then type the code it shows
            </label>
            <div className="flex gap-2">
              <input
                id="k-2fa-code"
                className="k-input max-w-[140px] font-mono tracking-[0.2em]"
                inputMode="numeric"
                autoComplete="one-time-code"
                placeholder="123 456"
                value={code}
                onChange={(e) => setCode(e.target.value.replace(/[^\d ]/g, "").slice(0, 7))}
              />
              <button className="k-btn k-btn-accent" disabled={busy || code.replace(/\D/g, "").length !== 6}>
                Turn on
              </button>
              <button type="button" className="k-btn" onClick={reset}>
                Cancel
              </button>
            </div>
            <p className="text-[11.5px] text-faint">
              Turning it on signs out your other devices. Keep your recovery code: it's the way in without the phone.
            </p>
          </form>
        </div>
      )}
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </div>
  );
}

/** Where this account is signed in, and signing out any of them. */
function Devices() {
  const [list, setList] = useState<SignedIn[] | null>(null);
  const load = () =>
    void listSessions()
      .then(setList)
      .catch(() => setList([]));
  useEffect(load, []);
  const others = (list ?? []).filter((s) => !s.current);
  return (
    <div className={CARD} data-testid="devices">
      <div className="text-[13px] font-medium text-ink">Signed-in devices</div>
      <p className="mt-1 text-[12px] text-mute">Each place you're signed in. Don't recognize one? Sign it out and change your password.</p>
      <ul className="mt-3 space-y-1" aria-label="Signed-in devices">
        {(list ?? []).map((s) => (
          <li key={s.id} className="flex items-center gap-3 rounded-[8px] px-2 py-1.5 hover:bg-white/[0.03]">
            <div className="min-w-0 flex-1">
              <div className="text-[13px] text-ink">
                {s.device || "Unknown device"}
                {s.current && <span className="ml-2 text-[11px] text-accent">This device</span>}
              </div>
              <div className="text-[11px] text-faint">
                Signed in {s.created ? relativeTime(s.created) : "earlier"} · last used {s.seen ? relativeTime(s.seen) : "—"}
              </div>
            </div>
            {!s.current && (
              <button className="k-btn !h-7 !text-[11.5px]" onClick={() => void endSessions(s.id).then(load)}>
                Sign out
              </button>
            )}
          </li>
        ))}
      </ul>
      {others.length > 1 && (
        <button className="k-btn mt-2 !text-danger" onClick={() => void endSessions().then(load)}>
          Sign out all other devices
        </button>
      )}
      <LockDown onDone={load} />
    </div>
  );
}

/** One press for "I think someone got in": stop every agent, sign out every other device. */
function LockDown({ onDone }: { onDone: () => void }) {
  const [sure, setSure] = useState(false);
  const [busy, setBusy] = useState(false);
  return (
    <div className="mt-4 border-t border-line pt-3" data-testid="lock-down">
      <div className="text-[13px] font-medium text-ink">Think someone got in?</div>
      <p className="mt-1 text-[12px] text-mute">
        Lock down stops every agent and background tab, pauses work on its own, and signs out every device except this one.
      </p>
      {sure ? (
        <div className="mt-2 flex gap-2">
          <button
            className="k-btn !text-danger"
            disabled={busy}
            onClick={() => {
              setBusy(true);
              void lockDown().finally(() => {
                setBusy(false);
                setSure(false);
                onDone();
              });
            }}
          >
            {busy ? "Locking down…" : "Yes, lock down"}
          </button>
          <button className="k-btn" disabled={busy} onClick={() => setSure(false)}>
            Cancel
          </button>
        </div>
      ) : (
        <button className="k-btn mt-2 !text-danger" onClick={() => setSure(true)}>
          Lock down
        </button>
      )}
    </div>
  );
}

function Recovery() {
  const [code, setCode] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  return (
    <div className="mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]" data-testid="recovery">
      <div className="text-[13px] font-medium text-ink">Recovery code</div>
      <p className="mt-1 text-[12px] text-mute">
        If you forget your password, a recovery code sets a new one from the sign-in screen. Making a new code stops the old one working.
      </p>
      {code ? (
        <div className="mt-3">
          <div className="rounded-[10px] bg-black/30 px-3 py-2.5 text-center font-mono text-[15px] tracking-[0.08em] text-ink select-all">
            {code}
          </div>
          <div className="mt-2 flex items-center gap-2">
            <button className="k-btn !h-7" onClick={() => void navigator.clipboard?.writeText(code).catch(() => {})}>
              Copy
            </button>
            <p className="text-[11.5px] text-faint">Save it now (password manager or Notes): it won't be shown again.</p>
          </div>
        </div>
      ) : (
        <button
          className="k-btn mt-3"
          disabled={busy}
          onClick={() => {
            setBusy(true);
            void newRecoveryCode()
              .then((c) => {
                setCode(c);
                securityChanged();
              })
              .finally(() => setBusy(false));
          }}
        >
          Make a new recovery code
        </button>
      )}
    </div>
  );
}

/** The data promise, and the button that keeps it: everything you have here, in one zip. */
function YourData() {
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  return (
    <div className="mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]" data-testid="your-data">
      <div className="text-[13px] font-medium text-ink">Your data is yours</div>
      <ul className="mt-2 space-y-1 text-[12px] leading-relaxed text-mute">
        <li>
          Download all of it any time: chats, memory, tasks, routines, apps and their data, widgets, rules and your files, as JSON and your
          own files.
        </li>
        <li>
          Kestrel never deletes your data unless you ask. If this service ever has to close, you get at least 90 days' notice to download
          it.
        </li>
        <li>Nothing you make is public. Keys, passwords and cards stay in your vault and aren't in the download.</li>
      </ul>
      <button
        className="k-btn mt-3"
        disabled={busy}
        onClick={() => {
          setBusy(true);
          setNote(null);
          void downloadMyData()
            .then((e) => setNote(e ?? "Downloaded. Look in your Downloads (on iPad: the Files app)."))
            .finally(() => setBusy(false));
        }}
      >
        {busy ? "Packing it up…" : "Download all my data"}
      </button>
      {note && <p className="mt-2 text-[12px] text-mute">{note}</p>}
    </div>
  );
}

/** Kestrel on a server: who's signed in, sign out, or delete the account and everything in it. */
function deviceZone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone ?? "";
  } catch {
    return "";
  }
}

export function AccountPane() {
  const me = serverMe();
  const [confirming, setConfirming] = useState(false);
  const [pass, setPass] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const remove = async () => {
    setBusy(true);
    setError(null);
    const err = await deleteAccount(pass);
    setBusy(false);
    setPass("");
    if (err) return setError(err);
    window.location.reload();
  };

  return (
    <div data-testid="account-pane">
      <h2 className="text-[18px] font-semibold tracking-[-0.015em] text-ink">Account</h2>
      <p className="mt-1 mb-6 text-[12.5px] text-mute">
        This Kestrel runs on a server. Your spaces, widgets, apps, files, memory and keys belong to this account only.
      </p>
      <div className="rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]">
        <div className="k-label mb-1">Signed in as</div>
        <div className="text-[14px] text-ink">{me?.username ?? "—"}</div>
        <p className="mt-2 text-[12px] text-mute">
          {me?.owner
            ? "You own this server, so you also get the Terminal, the Browser and local connectors."
            : "Other people on this server can't see anything in it."}
        </p>
        <div className="mt-4 flex flex-wrap gap-2">
          <button className="k-btn" onClick={() => void signOut()}>
            Sign out
          </button>
          <button className="k-btn" onClick={restartOnboarding}>
            Run setup again
          </button>
        </div>
      </div>

      {/* Security first: what's done and what's left, before plans and settings. */}
      <SecurityCheckup />

      <Plans />

      <Notifications />

      <p className="mt-6 text-[12.5px] text-mute">Claude, Telegram and your other services are in Connections.</p>

      <div className="mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]">
        <div className="text-[13px] font-medium text-ink">Use this account anywhere</div>
        <p className="mt-1 text-[12px] text-mute">
          Open this address in Safari or Chrome on any iPad, phone or computer and sign in with the same username and password. Everything
          is here, and agents keep working on the server while you're away. On iPad, Share → Add to Home Screen makes it an app.
        </p>
        <div className="mt-2 font-mono text-[11.5px] text-faint">Address: {window.location.host}</div>
      </div>

      <div className="mt-6 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]">
        <div className="text-[13px] font-medium text-ink">Time zone</div>
        <div className="mt-1 text-[14px] text-ink">{deviceZone() || "Not known"}</div>
        <p className="mt-1 text-[12px] text-mute">
          Taken from the device you sign in on. Routines, reminders and what counts as today follow it.
        </p>
      </div>

      <Invite />

      <Passkeys />

      <TwoStep />

      <Devices />

      <Recovery />

      <YourData />

      <div className="mt-6 rounded-[12px] bg-danger/[0.06] p-4 shadow-[inset_0_0_0_1px_rgb(255_69_58/0.18)]">
        <div className="text-[13px] font-medium text-ink">Delete account</div>
        <p className="mt-1 text-[12px] text-mute">
          Removes this account and everything in it from the server. This can't be undone, so download your data first.
        </p>
        {!confirming ? (
          <button className="k-btn mt-3 !text-danger" onClick={() => setConfirming(true)}>
            Delete account…
          </button>
        ) : (
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <input
              type="password"
              className="k-input max-w-[240px]"
              placeholder="Your password"
              aria-label="Password to confirm"
              value={pass}
              onChange={(e) => setPass(e.target.value)}
              autoComplete="current-password"
            />
            <button className="k-btn !text-danger" disabled={busy || !pass} onClick={() => void remove()}>
              {busy ? "Deleting…" : "Delete forever"}
            </button>
            <button className="k-btn" onClick={() => setConfirming(false)}>
              Cancel
            </button>
          </div>
        )}
        {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
      </div>
    </div>
  );
}

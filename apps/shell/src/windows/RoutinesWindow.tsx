import { useCallback, useEffect, useState } from "react";
import type { AppProps } from "../apps/types";
import { AlarmClock, Copy, Link2, Mail, Pause, Play, Plus, Server, Trash2, Zap } from "lucide-react";
import type { GhostRecipe, MailStatus, Routine, RoutineKind, RoutineRunner } from "@kestrel/protocols";
import { ghost, hasHost, inServer, mail, mcp, onRoutine, routines, usageMonth, type ModelUsage } from "../lib/host";
import { describeRunCost, runCost } from "../lib/runCost";
import { relativeTime } from "../lib/time";
import { Markdown } from "../lib/markdown";
import { withoutDoneNote } from "../lib/plainText";
import { useActiveRealm, useRealms } from "../stores/realmStore";
import { useShallow } from "zustand/react/shallow";
import { switchRealm } from "../lib/actions";
import { useSettings } from "../stores/settingsStore";

const err = (e: unknown) => (e instanceof Error ? e.message : String(e));

const WEEKDAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/** "07:30" → "7:30 AM", "21:00" → "9:00 PM". */
function clock(h: string, m: string): string {
  const n = Number(h);
  return `${n % 12 === 0 ? 12 : n % 12}:${m} ${n < 12 ? "AM" : "PM"}`;
}

export function describeSchedule(raw: string): string {
  // The server accepts "days:Sun:18:00" and "days:sunday:18:00" (review 146 saw it raw).
  const s = raw
    .trim()
    .toLowerCase()
    .replace(
      /^(days|biweekly):([a-z,]+)/,
      (_m, kind: string, list: string) => `${kind}:${list.replace(/\b(mon|tue|wed|thu|fri|sat|sun)[a-z]*/g, "$1")}`,
    );
  const every = /^every:(\d+)$/.exec(s);
  if (every) {
    const m = Number(every[1]);
    return m % 60 === 0 ? `every ${m / 60} h` : `every ${m} min`;
  }
  const daily = /^daily:(\d\d):(\d\d)$/.exec(s);
  if (daily) return `daily at ${clock(daily[1]!, daily[2]!)}`;
  const days = /^days:([a-z,]+):(\d\d):(\d\d)$/.exec(s);
  if (days) {
    const list = (days[1] ?? "").split(",");
    const label =
      list.length === 5 && WEEKDAYS.slice(0, 5).every((d) => list.includes(d))
        ? "weekdays"
        : WEEKDAYS.filter((d) => list.includes(d))
            .map((d) => d.charAt(0).toUpperCase() + d.slice(1))
            .join(", ");
    return `${label} at ${clock(days[2]!, days[3]!)}`;
  }
  const biweekly = /^biweekly:([a-z,]+):(\d\d):(\d\d)$/.exec(s);
  if (biweekly) {
    const list = (biweekly[1] ?? "").split(",");
    const label = WEEKDAYS.filter((d) => list.includes(d))
      .map((d) => d.charAt(0).toUpperCase() + d.slice(1))
      .join(", ");
    return `every other ${label} at ${clock(biweekly[2]!, biweekly[3]!)}`;
  }
  const monthly = /^monthly:(\d{1,2}):(\d\d):(\d\d)$/.exec(s);
  if (monthly) {
    const d = Number(monthly[1]);
    const nth = [1, 21, 31].includes(d) ? "st" : [2, 22].includes(d) ? "nd" : [3, 23].includes(d) ? "rd" : "th";
    return `monthly on the ${d}${nth} at ${clock(monthly[2]!, monthly[3]!)}`;
  }
  if (s === "on:email") return "when a matching email arrives";
  if (s === "on:webhook") return "when its web address is called";
  return raw;
}

/** A webhook routine's address (served by the Kestrel server this page came from). */
/** The first sentence of a routine's instructions, without the agent wording: what it does, not how. */
export function routineGist(prompt: string): string {
  const t = prompt
    .replace(/^Act as my [^.]+\.\s*/, "")
    .replace(/\[[^\]]*\]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  let first = (t.match(/^.+?[.!?](?=\s|$)/)?.[0] ?? t)
    // The schedule shows beside it: "Every Friday at 5pm, look in…" → "Look in…".
    .replace(/^(?:every|each|on)\s[^,]{1,40},\s*/i, "")
    .replace(/\s*\([^)]*\)?/g, "")
    .replace(/[.!?]$/, "")
    // Written to the agent ("Remind the operator…", "Read the Lessons app and find…"): read as theirs.
    .replace(/^remind (?:the operator|the user|me)\s+(?:every [^,]+?\s+)?(?:at [0-9: ]+(?:AM|PM)?\s+)?to\s+/i, "Reminder to ")
    .replace(/\bthe (?:operator|user)'s\b/gi, "your")
    .replace(/\bthe (?:operator|user)\b/gi, "you")
    .replace(
      /^read the (.+? app) and (find|list|check)/i,
      (_m, app: string, verb: string) => `${verb.charAt(0).toUpperCase()}${verb.slice(1)} in the ${app}:`,
    )
    .replace(/: all /, ": ")
    .trim();
  if (first.length > 90) first = `${first.slice(0, 90).replace(/\s+\S*$/, "")}…`;
  return first.charAt(0).toUpperCase() + first.slice(1);
}

/** "today 9:00 AM", "tomorrow 8:00 AM", "Fri 9:00 AM" this week, "Fri, Jan 1" further out. */
export function nextRunLabel(at: number, now = Date.now()): string {
  const d = new Date(at);
  const time = d.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  const day = (t: number) => {
    const x = new Date(t);
    return new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  };
  const days = Math.round((day(at) - day(now)) / 86_400_000);
  if (days <= 0) return `today ${time}`;
  if (days === 1) return `tomorrow ${time}`;
  // The date too: "every other Wed" needs to say which Wednesday.
  return `${d.toLocaleDateString([], { weekday: "short", month: "short", day: "numeric" })}, ${time}`;
}

export function hookUrl(r: Routine): string | null {
  const t = r.inputs?.token;
  return r.schedule === "on:webhook" && t && inServer() ? `${location.origin}/v1/hooks/${t}` : null;
}

/** The mailbox email triggers read: connect once with an app password. */
export function MailPanel({ compact = false }: { compact?: boolean }) {
  const [st, setSt] = useState<MailStatus | null>(null);
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [host, setHost] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(() => {
    void mail
      .status()
      .then(setSt)
      .catch(() => setSt(null));
  }, []);
  useEffect(load, [load]);
  if (!hasHost()) return null;
  if (st?.connected) {
    return (
      <div className="flex flex-wrap items-center gap-2 rounded-[10px] bg-white/[0.03] px-3 py-2 text-[12px]" data-testid="mail-connected">
        <Mail className="size-3.5 text-mute" />
        <span className="text-ink">{st.user}</span>
        <span className="text-faint">
          {st.lastCheck ? `checked ${relativeTime(st.lastCheck)}` : "connected"} · agents can search it · checked every 2 min while a
          routine waits on email
        </span>
        {st.lastError && <span className="w-full text-danger">{st.lastError}</span>}
        {!compact && (
          <button
            className="k-btn ml-auto !h-7"
            onClick={() =>
              void mail
                .disconnect()
                .then(load)
                .catch((e) => setError(err(e)))
            }
          >
            Disconnect
          </button>
        )}
      </div>
    );
  }
  const domain = email.split("@")[1]?.toLowerCase() ?? "";
  const known = /^(gmail|googlemail|aol|yahoo|ymail|outlook|hotmail|live|msn|icloud|me|mac|fastmail)\./.test(domain);
  const connect = async () => {
    setBusy(true);
    setError(null);
    try {
      setSt(await mail.connect(email, password, known ? undefined : host));
      setPassword("");
    } catch (e) {
      setError(err(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="space-y-2 rounded-[10px] bg-white/[0.03] p-3 text-[12px]" data-testid="mail-connect">
      <div className="text-ink">Connect your email</div>
      <p className="text-[11.5px] leading-relaxed text-faint">
        New mail can start routines, and your agents can search your inbox when you ask ("what did Jane say about the order?"). Kestrel only
        reads: who it's from, the subject and the start of each message. It never marks, moves or sends anything. Use an{" "}
        <span className="text-ink">app password</span>, not your normal one — AOL: Account Security → Generate app password · Gmail:
        myaccount.google.com/apppasswords (needs 2-Step Verification) · Yahoo: Account Security → App passwords.
      </p>
      <div className="flex flex-wrap gap-2">
        <input
          className="k-input min-w-[200px] flex-1"
          aria-label="Email address"
          placeholder="you@example.com"
          autoCapitalize="none"
          value={email}
          onChange={(e) => setEmail(e.target.value)}
        />
        <input
          className="k-input min-w-[160px] flex-1"
          type="password"
          aria-label="App password"
          placeholder="App password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
        />
        {domain && !known && (
          <input
            className="k-input min-w-[160px] flex-1"
            aria-label="Mail server"
            placeholder="imap.yourprovider.com"
            autoCapitalize="none"
            value={host}
            onChange={(e) => setHost(e.target.value)}
          />
        )}
        <button className="k-btn k-btn-accent" disabled={busy || !email.includes("@") || !password} onClick={() => void connect()}>
          {busy ? "Checking…" : "Connect"}
        </button>
      </div>
      {error && <p className="text-danger">{error}</p>}
    </div>
  );
}

const STATUS: Record<string, { label: string; tone: string }> = {
  ok: { label: "Ran", tone: "text-mute" },
  error: { label: "Didn't finish", tone: "text-danger" },
  needs_you: { label: "needs you", tone: "text-accent" },
  "": { label: "not run yet", tone: "text-faint" },
};

type Mode = "every" | "daily" | "days" | "biweekly" | "monthly" | "email" | "webhook";
interface Preset {
  name: string;
  prompt: string;
  mode: Mode;
  at?: string;
  days?: string[];
  every?: number;
  hint: string;
}

/** One-tap starting points (they only fill the form — nothing runs until you save). */
const PRESETS: Preset[] = [
  {
    name: "Plan my day",
    mode: "daily",
    at: "08:00",
    hint: "Every morning at 8",
    prompt:
      "Look at my tasks and today's date. Write my plan for today: overdue first, then what's due, then the 3 things to do next. Add a task for anything I clearly need to do that isn't on the list yet.",
  },
  {
    name: "Order emails → tasks",
    mode: "email",
    hint: "When an order or sale email arrives",
    prompt: "An order or sale email came in. Add a task to ship it, with the buyer, the item and the ship-by date from the email.",
  },
  {
    name: "Weekly review",
    mode: "days",
    days: ["fri"],
    at: "16:00",
    hint: "Fridays at 4 pm",
    prompt: "Review my week: what got done, what's overdue, and what to drop. Keep it to five lines and add tasks for the next steps.",
  },
  {
    name: "When something happens",
    mode: "webhook",
    hint: "A private web address for Zapier, IFTTT or a Shortcut",
    prompt: "Something happened (details below). If it needs me, add a task for it; otherwise remember the important part.",
  },
];

function NewRoutine({
  realmId,
  recipes,
  onDone,
  preset,
}: {
  realmId: string;
  recipes: GhostRecipe[];
  onDone: () => void;
  preset?: Preset | null;
}) {
  const { aiProvider, aiModels, autoModel } = useSettings();
  const autoOn = autoModel && inServer();
  const [usage, setUsage] = useState<ModelUsage[] | null>(null);
  useEffect(() => {
    void usageMonth()
      .then(setUsage)
      .catch(() => setUsage(null));
  }, []);
  const model = aiModels[aiProvider] ?? "";
  const cost = usage && model && !autoOn ? runCost(usage, aiProvider, model) : null;
  const [name, setName] = useState(preset?.name ?? "");
  const [kind, setKind] = useState<RoutineKind>(preset ? "prompt" : recipes.length ? "recipe" : "prompt");
  const [target, setTarget] = useState(preset?.prompt ?? recipes[0]?.name ?? "");
  const [inputs, setInputs] = useState<Record<string, string>>({});
  const [mode, setMode] = useState<Mode>(preset?.mode ?? "daily");
  const [fromFilter, setFromFilter] = useState("");
  const [subjectFilter, setSubjectFilter] = useState("");
  const [every, setEvery] = useState(preset?.every ?? 60);
  const [at, setAt] = useState(preset?.at ?? "08:00");
  const [days, setDays] = useState<string[]>(preset?.days ?? ["mon"]);
  const [dayOfMonth, setDayOfMonth] = useState(1);
  const [runner, setRunner] = useState<RoutineRunner>("desktop");
  const [error, setError] = useState<string | null>(null);
  const recipe = recipes.find((r) => r.name === target);
  const fields = Object.keys(recipe?.inputSchema?.properties ?? {});

  const save = async () => {
    setError(null);
    try {
      await routines.save({
        realmId,
        name: name.trim() || (kind === "recipe" ? target : "Routine"),
        kind,
        target,
        inputs: {
          ...(kind === "recipe" ? inputs : {}),
          ...(mode === "email" ? { from: fromFilter.trim(), subject: subjectFilter.trim() } : {}),
        },
        schedule:
          mode === "every"
            ? `every:${every}`
            : mode === "daily"
              ? `daily:${at}`
              : mode === "days" || mode === "biweekly"
                ? `${mode}:${WEEKDAYS.filter((d) => days.includes(d)).join(",") || "mon"}:${at}`
                : mode === "monthly"
                  ? `monthly:${dayOfMonth}:${at}`
                  : mode === "email"
                    ? "on:email"
                    : "on:webhook",
        runner,
        provider: autoOn ? "kilo" : aiProvider,
        model: autoOn ? "auto" : (aiModels[aiProvider] ?? ""),
      });
      onDone();
    } catch (e) {
      setError(err(e));
    }
  };

  return (
    <div className="mb-4 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]" data-testid="new-routine">
      <div className="mb-3 grid grid-cols-[110px_1fr] items-center gap-x-3 gap-y-2.5 text-[12px]">
        <span className="text-mute">Name</span>
        <input
          className="k-input"
          aria-label="Routine name"
          placeholder="Monday restock check"
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
        <span className="text-mute">Do</span>
        <div className="flex gap-2">
          <select
            aria-label="Routine kind"
            className="k-input !w-[150px]"
            value={kind}
            onChange={(e) => setKind(e.target.value as RoutineKind)}
          >
            <option value="recipe" className="bg-surface" disabled={!recipes.length}>
              web routine
            </option>
            <option value="prompt" className="bg-surface">
              Ask the agent
            </option>
          </select>
          {kind === "recipe" ? (
            <select aria-label="Recipe" className="k-input flex-1" value={target} onChange={(e) => setTarget(e.target.value)}>
              {recipes.map((r) => (
                <option key={r.name} value={r.name} className="bg-surface">
                  {r.name}
                </option>
              ))}
            </select>
          ) : (
            <input
              className="k-input flex-1"
              aria-label="Routine prompt"
              placeholder="Check sold comps for my drafts and remember price changes"
              value={target}
              onChange={(e) => setTarget(e.target.value)}
            />
          )}
        </div>
        {kind === "recipe" &&
          fields.map((f) => (
            <div key={f} className="contents">
              <span className="font-mono text-[11px] text-faint">{f}</span>
              <input
                className="k-input"
                aria-label={`Routine input ${f}`}
                value={inputs[f] ?? ""}
                onChange={(e) => setInputs({ ...inputs, [f]: e.target.value })}
              />
            </div>
          ))}
        <span className="text-mute">When</span>
        <div className="flex items-center gap-2">
          <select aria-label="Schedule" className="k-input !w-[110px]" value={mode} onChange={(e) => setMode(e.target.value as Mode)}>
            <option value="daily" className="bg-surface">
              Daily at
            </option>
            <option value="days" className="bg-surface">
              On these days
            </option>
            <option value="biweekly" className="bg-surface">
              Every other week
            </option>
            <option value="monthly" className="bg-surface">
              Monthly on
            </option>
            <option value="every" className="bg-surface">
              Every
            </option>
            <option value="email" className="bg-surface">
              An email arrives
            </option>
            <option value="webhook" className="bg-surface">
              Its web address is called
            </option>
          </select>
          {mode === "email" ? (
            <span className="text-[11.5px] text-faint">from or about…</span>
          ) : mode === "webhook" ? (
            <span className="text-[11.5px] text-faint">
              {inServer() ? "you get a private address after saving" : "needs your Kestrel server (a public address)"}
            </span>
          ) : mode === "days" || mode === "biweekly" ? (
            <div className="flex flex-wrap items-center gap-1">
              {WEEKDAYS.map((d) => (
                <button
                  key={d}
                  type="button"
                  aria-pressed={days.includes(d)}
                  className={`h-7 w-9 rounded-[7px] text-[11px] ${days.includes(d) ? "bg-accent text-accent-ink" : "bg-white/[0.05] text-mute hover:text-ink"}`}
                  onClick={() => setDays(days.includes(d) ? days.filter((x) => x !== d) : [...days, d])}
                >
                  {d.charAt(0).toUpperCase() + d.slice(1, 2)}
                </button>
              ))}
              <input type="time" aria-label="Time" className="k-input !w-[110px]" value={at} onChange={(e) => setAt(e.target.value)} />
            </div>
          ) : mode === "monthly" ? (
            <div className="flex items-center gap-1">
              <select
                aria-label="Day of the month"
                className="k-input !w-[80px]"
                value={dayOfMonth}
                onChange={(e) => setDayOfMonth(Number(e.target.value))}
              >
                {Array.from({ length: 31 }, (_, i) => i + 1).map((d) => (
                  <option key={d} value={d} className="bg-surface">
                    {d === 31 ? "last" : `the ${d}`}
                  </option>
                ))}
              </select>
              <input type="time" aria-label="Time" className="k-input !w-[110px]" value={at} onChange={(e) => setAt(e.target.value)} />
            </div>
          ) : mode === "daily" ? (
            <input type="time" aria-label="Time" className="k-input !w-[120px]" value={at} onChange={(e) => setAt(e.target.value)} />
          ) : (
            <select aria-label="Interval" className="k-input !w-[120px]" value={every} onChange={(e) => setEvery(Number(e.target.value))}>
              {[15, 30, 60, 120, 240, 720, 1440, 10080].map((m) => (
                <option key={m} value={m} className="bg-surface">
                  {m < 60 ? `${m} min` : m === 1440 ? "day" : m === 10080 ? "week" : `${m / 60} h`}
                </option>
              ))}
            </select>
          )}
        </div>
        {mode === "email" && (
          <>
            <span className="text-mute">From</span>
            <input
              className="k-input"
              aria-label="Email from"
              placeholder="whatnot.com, ebay (any of these)"
              value={fromFilter}
              onChange={(e) => setFromFilter(e.target.value)}
            />
            <span className="text-mute">Subject has</span>
            <input
              className="k-input"
              aria-label="Email subject"
              placeholder="sold, order (optional)"
              value={subjectFilter}
              onChange={(e) => setSubjectFilter(e.target.value)}
            />
            <span />
            <MailPanel compact />
          </>
        )}
        <span className="text-mute">Where</span>
        <div className="flex gap-1.5">
          {(inServer()
            ? ([["desktop", "Your Kestrel server", "always on"]] as const)
            : ([
                ["desktop", "This computer", "while Kestrel is open"],
                ["metal", "Your server", "kestrel-runner, always on"],
              ] as const)
          ).map(([id, label, sub]) => (
            <button
              key={id}
              onClick={() => setRunner(id)}
              className={`rounded-[8px] px-3 py-1.5 text-left transition-colors ${runner === id ? "bg-white/[0.08] text-ink shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.14)]" : "text-mute hover:bg-white/[0.04]"}`}
            >
              <div className="text-[12px]">{label}</div>
              <div className="text-[10.5px] text-faint">{sub}</div>
            </button>
          ))}
        </div>
      </div>
      {kind === "prompt" && (
        <p className="mb-3 text-[11.5px] text-faint">
          Uses{" "}
          {autoOn
            ? "Auto (the best model you've connected for each step; with only the free model, it costs nothing)"
            : aiProvider === "kilo" && (aiModels[aiProvider] ?? "").endsWith("/free")
              ? "the free model"
              : `${aiProvider} · ${aiModels[aiProvider] || "pick a model in the chat"}`}
          . Runs on its own and follows this space's safety setting — anything that would ask you is skipped and reported as “needs you”.
          {cost && (
            <span className="mt-1 block text-mute" data-testid="routine-cost">
              {describeRunCost(cost)}
            </span>
          )}
        </p>
      )}
      {runner === "metal" && (
        <p className="mb-3 text-[11.5px] text-faint">
          Metal routines run on <span className="font-mono">kestrel-runner</span> through your encrypted sync folder (Settings → Sync). Set
          it up with <span className="font-mono text-ink/80">kestrel-runner --sync &lt;folder&gt;</span> on any always-on Linux box.
        </p>
      )}
      <div className="flex gap-2">
        <button
          className="k-btn k-btn-accent"
          onClick={() => void save()}
          disabled={!target.trim() || (mode === "email" && !fromFilter.trim() && !subjectFilter.trim())}
        >
          Save routine
        </button>
        <button className="k-btn" onClick={onDone}>
          Cancel
        </button>
      </div>
      {error && <p className="mt-2 text-[12px] text-danger">{error}</p>}
    </div>
  );
}

/** Routines — scheduled work that keeps going without you. */
export function RoutinesWindow({ props = {} }: Partial<AppProps> = {}) {
  const realm = useActiveRealm();
  const [items, setItems] = useState<Routine[]>([]);
  // Routines live in their own space; say how many wait in the others, with a way there.
  const [elsewhere, setElsewhere] = useState<{ slug: string; name: string; n: number }[]>([]);
  const allRealms = useRealms(useShallow((s) => s.realms));
  // What a routine's instructions rely on that isn't connected yet, so it doesn't run blind.
  const [linked, setLinked] = useState<{ mail: boolean; names: string[] } | null>(null);
  useEffect(() => {
    if (!hasHost()) return;
    void Promise.all([mail.status().catch(() => null), mcp.list().catch(() => [])]).then(([m, list]) =>
      setLinked({
        mail: !!m?.connected,
        names: list.filter((x) => x.state === "ready").map((x) => `${x.config.name} ${x.serverName ?? ""}`.toLowerCase()),
      }),
    );
  }, []);
  const needs = (r: Routine): string[] => {
    if (!linked || r.kind !== "prompt") return [];
    const t = r.target.toLowerCase();
    const out: string[] = [];
    // Only a routine that reads mail needs the inbox; one that writes a reminder "to the
    // client's email" as a draft doesn't.
    const readsMail =
      /\binbox\b/.test(t) || /\b(search|read|check|scan|go through|look through|look in)\b[^.]{0,40}\b(e-?mails?|mail)\b/.test(t);
    if ((r.schedule === "on:email" || readsMail) && !linked.mail) out.push("email");
    for (const svc of ["stripe", "shopify", "notion", "todoist"])
      if (t.includes(svc) && !linked.names.some((n) => n.includes(svc))) out.push(svc[0]!.toUpperCase() + svc.slice(1));
    return out;
  };
  const [recipes, setRecipes] = useState<GhostRecipe[]>([]);
  const [adding, setAdding] = useState(false);
  const [preset, setPreset] = useState<Preset | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  // Opened from a routine's result on Today: show that routine's whole report.
  const show = typeof props.show === "string" ? props.show : "";
  useEffect(() => {
    const r = show && items.find((x) => x.name === show);
    if (r) setOpen(r.id);
  }, [show, props.showAt, items]);
  // Started with Run now: id → the last run time it had, until a newer run is recorded.
  const [running, setRunning] = useState<Record<string, number>>({});
  const desktop = hasHost();

  const load = useCallback(async () => {
    if (!desktop) return;
    try {
      const [r, g, all] = await Promise.all([routines.list(realm.id), ghost.recipes(realm.id), routines.list()]);
      setItems(r);
      setRecipes(g);
      const counts = new Map<string, number>();
      for (const x of all) if (x.realmId !== realm.id) counts.set(x.realmId, (counts.get(x.realmId) ?? 0) + 1);
      setElsewhere(
        [...counts].flatMap(([id, n]) => {
          const rr = allRealms.find((x) => x.id === id);
          return rr ? [{ slug: rr.slug, name: rr.name, n }] : [];
        }),
      );
    } catch (e) {
      setError(err(e));
    }
  }, [desktop, realm.id, allRealms]);

  useEffect(() => {
    void load();
    let off: (() => void) | undefined;
    void onRoutine(() => void load()).then((u) => (off = u));
    const t = window.setInterval(() => void load(), 15000);
    return () => {
      off?.();
      window.clearInterval(t);
    };
  }, [load]);

  const act = async (fn: () => Promise<unknown>) => {
    setError(null);
    try {
      await fn();
      await load();
    } catch (e) {
      setError(err(e));
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center gap-2 border-b border-white/[0.06] px-6 py-4">
        <AlarmClock className="size-4 text-accent" strokeWidth={1.75} />
        <div className="flex-1">
          <div className="text-[15px] font-semibold tracking-[-0.01em] text-ink">
            Routines{realm.name && realm.name !== "Home" ? ` · ${realm.name}` : ""}
          </div>
          <div className="text-[11.5px] text-mute">
            Things Kestrel does on its own: on a schedule, when an email arrives, or when something happens.
          </div>
        </div>
        <button className="k-btn" disabled={!desktop || adding} onClick={() => setAdding(true)}>
          <Plus className="size-3.5" /> New routine
        </button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-4">
        {!desktop && (
          <p className="text-[12.5px] text-mute">Routines need Kestrel behind this page — open it on your server or in the desktop app.</p>
        )}
        {adding && (
          <NewRoutine
            key={preset?.name ?? "blank"}
            realmId={realm.id}
            recipes={recipes}
            preset={preset}
            onDone={() => {
              setAdding(false);
              setPreset(null);
              void load();
            }}
          />
        )}
        {desktop && items.length === 0 && !adding && (
          <div data-testid="routine-presets">
            <p className="mb-3 text-[13px] text-mute">Nothing here yet. Start from one of these — you can change anything before saving.</p>
            <div className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-2.5">
              {PRESETS.map((p) => (
                <button
                  key={p.name}
                  onClick={() => {
                    setPreset(p);
                    setAdding(true);
                  }}
                  className="rounded-[12px] bg-white/[0.03] p-3.5 text-left shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)] transition-colors hover:bg-white/[0.06]"
                >
                  <div className="text-[13.5px] font-medium text-ink">{p.name}</div>
                  <div className="mt-0.5 text-[11.5px] text-accent">{p.hint}</div>
                  <div className="mt-1.5 line-clamp-2 text-[12px] leading-snug text-mute">{p.prompt}</div>
                </button>
              ))}
            </div>
          </div>
        )}
        {items.some((r) => r.schedule === "on:email") && (
          <div className="mb-3">
            <MailPanel />
          </div>
        )}
        <ul className="space-y-1.5" aria-label="Routines">
          {/* Soonest first, so what runs tomorrow isn't under what runs on the 25th. */}
          {[...items]
            .sort((a, b) => Number(!a.enabled) - Number(!b.enabled) || (a.nextRunAt ?? Infinity) - (b.nextRunAt ?? Infinity))
            .map((r) => {
              const st = STATUS[r.lastStatus] ?? STATUS[""]!;
              return (
                <li key={r.id} className="rounded-[10px] bg-black/20 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.05)]">
                  <div className="flex flex-wrap items-center gap-x-3 gap-y-1.5 px-3.5 py-2.5">
                    <button className="min-w-0 flex-1 basis-[220px] text-left" onClick={() => setOpen(open === r.id ? null : r.id)}>
                      <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[13px] text-ink">
                        {r.name}
                        <span className="flex items-center gap-1 rounded-full bg-white/[0.05] px-1.5 py-px text-[10px] text-mute">
                          {r.runner === "metal" || inServer() ? <Server className="size-2.5" /> : <Zap className="size-2.5" />}
                          {/* On the server every routine runs there, whichever runner it names. */}
                          {inServer() ? "Runs with the app closed" : r.runner === "metal" ? "Your server" : "This computer"}
                        </span>
                        {!r.enabled && <span className="text-[10.5px] text-faint">paused</span>}
                        {needs(r).map((n) => (
                          <span
                            key={n}
                            className="rounded-full bg-accent/[0.12] px-1.5 py-px text-[10px] text-accent"
                            data-testid="routine-needs"
                          >
                            Needs {n} connected
                          </span>
                        ))}
                      </div>
                      <div className="truncate text-[11px] text-faint">
                        <span className="text-mute">{describeSchedule(r.schedule)}</span>
                        {/* When it runs next comes before the long description, so it's never cut off. */}
                        {r.nextRunAt && r.enabled ? <span className="text-mute"> · next {nextRunLabel(r.nextRunAt)}</span> : ""} ·{" "}
                        {r.kind === "recipe" ? `Web routine ${r.target}` : routineGist(r.target)}
                      </div>
                    </button>
                    <button
                      className={`text-left text-[11px] ${st.tone}`}
                      data-testid={`routine-status-${r.name}`}
                      title={r.lastRunAt ? "Show the last report" : undefined}
                      onClick={() => setOpen(open === r.id ? null : r.id)}
                    >
                      {r.id in running && (r.lastRunAt ?? 0) === running[r.id] ? (
                        <span className="k-thinking animate-k-shimmer text-ink">Running…</span>
                      ) : (
                        <>
                          {st.label}
                          {r.lastRunAt ? ` · ${relativeTime(r.lastRunAt)}` : ""}
                        </>
                      )}
                    </button>
                    <button
                      className="k-btn !h-7 !px-2"
                      aria-label={`Run ${r.name} now`}
                      title="Run now"
                      onClick={() => {
                        setRunning((m) => ({ ...m, [r.id]: r.lastRunAt ?? 0 }));
                        void act(() => routines.runNow(r.id));
                      }}
                    >
                      <Play className="size-3" /> <span className="text-[11px]">Run now</span>
                    </button>
                    <button
                      className="k-btn !h-7 !px-2"
                      aria-label={r.enabled ? `Pause ${r.name}` : `Resume ${r.name}`}
                      title={r.enabled ? "Pause" : "Resume"}
                      onClick={() => void act(() => routines.save({ ...r, enabled: !r.enabled }))}
                    >
                      {r.enabled ? <Pause className="size-3" /> : <Zap className="size-3 text-accent" />}
                      <span className="text-[11px]">{r.enabled ? "Pause" : "Turn on"}</span>
                    </button>
                    <button
                      className="k-btn k-btn-ghost !h-7 !px-2"
                      aria-label={`Delete ${r.name}`}
                      title="Delete"
                      onClick={() => void act(() => routines.remove(r.id))}
                    >
                      <Trash2 className="size-3" />
                    </button>
                  </div>
                  {r.schedule === "on:email" && (
                    <div className="flex items-center gap-1.5 px-3.5 pb-2 text-[11px] text-mute">
                      <Mail className="size-3" />
                      {[r.inputs.from && `from ${r.inputs.from}`, r.inputs.subject && `subject has “${r.inputs.subject}”`]
                        .filter(Boolean)
                        .join(" · ")}
                    </div>
                  )}
                  {r.schedule === "on:webhook" && (
                    <div className="flex items-center gap-1.5 px-3.5 pb-2 text-[11px] text-mute" data-testid="routine-hook">
                      <Link2 className="size-3 shrink-0" />
                      {hookUrl(r) ? (
                        <>
                          <span className="min-w-0 truncate font-mono text-ink/80 select-text">{hookUrl(r)}</span>
                          <button
                            className="k-btn !h-6 shrink-0 !px-1.5"
                            aria-label={`Copy ${r.name}'s address`}
                            onClick={() => void navigator.clipboard?.writeText(hookUrl(r) ?? "")}
                          >
                            <Copy className="size-3" />
                          </button>
                          <span className="shrink-0 text-faint">POST or GET; anything sent is handed to the run</span>
                        </>
                      ) : (
                        <span>Web addresses come from your Kestrel server — open Kestrel there to get this one.</span>
                      )}
                    </div>
                  )}
                  {open === r.id && (
                    <div
                      className="mx-3.5 mb-3 max-h-[420px] overflow-y-auto rounded-[8px] break-words [overflow-wrap:anywhere] [&_pre]:whitespace-pre-wrap [&_table]:block [&_table]:max-w-full [&_table]:overflow-x-auto bg-black/30 px-3 py-2 text-[12.5px] text-ink/90 select-text [&_p]:my-1.5"
                      data-testid="routine-output"
                    >
                      {r.lastOutput ? <Markdown source={withoutDoneNote(r.lastOutput)} /> : "No output yet."}
                    </div>
                  )}
                </li>
              );
            })}
        </ul>
        {elsewhere.length > 0 && (
          <p className="mt-4 flex flex-wrap items-center gap-x-2 gap-y-1 text-[12px] text-mute" data-testid="routines-elsewhere">
            More in other spaces:
            {elsewhere.map((e) => (
              <button key={e.slug} className="k-btn !h-7 !px-2.5 !text-[11.5px]" onClick={() => switchRealm(e.slug)}>
                {e.name} · {e.n}
              </button>
            ))}
          </p>
        )}
        {error && <p className="mt-3 text-[12px] text-danger">{error}</p>}
      </div>
    </div>
  );
}

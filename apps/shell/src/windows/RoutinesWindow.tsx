import { useCallback, useEffect, useState } from "react";
import { AlarmClock, Copy, Link2, Mail, Pause, Play, Plus, Server, Trash2, Zap } from "lucide-react";
import type { GhostRecipe, MailStatus, Routine, RoutineKind, RoutineRunner } from "@kestrel/protocols";
import { ghost, hasHost, inServer, mail, onRoutine, routines } from "../lib/host";
import { relativeTime } from "../lib/time";
import { useActiveRealm } from "../stores/realmStore";
import { useSettings } from "../stores/settingsStore";

const err = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function describeSchedule(s: string): string {
  const every = /^every:(\d+)$/.exec(s);
  if (every) {
    const m = Number(every[1]);
    return m % 60 === 0 ? `every ${m / 60} h` : `every ${m} min`;
  }
  const daily = /^daily:(\d\d):(\d\d)$/.exec(s);
  if (daily) return `daily at ${daily[1]}:${daily[2]}`;
  if (s === "on:email") return "when a matching email arrives";
  if (s === "on:webhook") return "when its web address is called";
  return s;
}

/** A webhook routine's address (served by the Kestrel server this page came from). */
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
          {st.lastCheck ? `checked ${relativeTime(st.lastCheck)}` : "connected"} · every 2 min while a routine waits on email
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
        Kestrel only reads: who it's from, the subject and the start of new mail. It never marks, moves or sends anything. Use an{" "}
        <span className="text-ink">app password</span>, not your normal one — AOL: Account Security → Generate app password · Gmail:
        myaccount.google.com/apppasswords (needs 2-Step Verification) · Yahoo: Account Security → App passwords.
      </p>
      <div className="flex flex-wrap gap-2">
        <input
          className="k-input min-w-[200px] flex-1"
          aria-label="Email address"
          placeholder="you@aol.com"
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
  ok: { label: "ok", tone: "text-ok" },
  error: { label: "error", tone: "text-danger" },
  needs_you: { label: "needs you", tone: "text-accent" },
  "": { label: "not run yet", tone: "text-faint" },
};

function NewRoutine({ realmId, recipes, onDone }: { realmId: string; recipes: GhostRecipe[]; onDone: () => void }) {
  const { aiProvider, aiModels } = useSettings();
  const [name, setName] = useState("");
  const [kind, setKind] = useState<RoutineKind>(recipes.length ? "recipe" : "prompt");
  const [target, setTarget] = useState(recipes[0]?.name ?? "");
  const [inputs, setInputs] = useState<Record<string, string>>({});
  const [mode, setMode] = useState<"every" | "daily" | "email" | "webhook">("daily");
  const [fromFilter, setFromFilter] = useState("");
  const [subjectFilter, setSubjectFilter] = useState("");
  const [every, setEvery] = useState(60);
  const [at, setAt] = useState("08:00");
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
        schedule: mode === "every" ? `every:${every}` : mode === "daily" ? `daily:${at}` : mode === "email" ? "on:email" : "on:webhook",
        runner,
        provider: aiProvider,
        model: aiModels[aiProvider] ?? "",
      });
      onDone();
    } catch (e) {
      setError(err(e));
    }
  };

  return (
    <div className="mb-4 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.07)]" data-testid="new-routine">
      <div className="mb-3 grid grid-cols-[110px_1fr] items-center gap-x-3 gap-y-2.5 text-[12px]">
        <span className="text-mute">Name</span>
        <input
          className="k-input"
          aria-label="Routine name"
          placeholder="Morning comps"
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
              Ghost-Tab recipe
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
          <select
            aria-label="Schedule"
            className="k-input !w-[110px]"
            value={mode}
            onChange={(e) => setMode(e.target.value as "every" | "daily" | "email" | "webhook")}
          >
            <option value="daily" className="bg-surface">
              Daily at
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
          ) : mode === "daily" ? (
            <input type="time" aria-label="Time" className="k-input !w-[120px]" value={at} onChange={(e) => setAt(e.target.value)} />
          ) : (
            <select aria-label="Interval" className="k-input !w-[120px]" value={every} onChange={(e) => setEvery(Number(e.target.value))}>
              {[15, 30, 60, 120, 240, 720].map((m) => (
                <option key={m} value={m} className="bg-surface">
                  {m < 60 ? `${m} min` : `${m / 60} h`}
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
          {(
            [
              ["desktop", "This computer", "while Kestrel is open"],
              ["metal", "Metal", "kestrel-runner, 24/7"],
            ] as const
          ).map(([id, label, sub]) => (
            <button
              key={id}
              onClick={() => setRunner(id)}
              className={`rounded-[8px] px-3 py-1.5 text-left transition-colors ${runner === id ? "bg-white/[0.08] text-ink shadow-[inset_0_0_0_1px_rgb(255_255_255/0.14)]" : "text-mute hover:bg-white/[0.04]"}`}
            >
              <div className="text-[12px]">{label}</div>
              <div className="text-[10.5px] text-faint">{sub}</div>
            </button>
          ))}
        </div>
      </div>
      {kind === "prompt" && (
        <p className="mb-3 text-[11.5px] text-faint">
          Uses {aiProvider} · {aiModels[aiProvider] || "pick a model in the AI drawer"}. Unattended runs follow this realm's autonomy dial —
          anything that would ask you is skipped and reported as “needs you”.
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
export function RoutinesWindow() {
  const realm = useActiveRealm();
  const [items, setItems] = useState<Routine[]>([]);
  const [recipes, setRecipes] = useState<GhostRecipe[]>([]);
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const desktop = hasHost();

  const load = useCallback(async () => {
    if (!desktop) return;
    try {
      const [r, g] = await Promise.all([routines.list(realm.id), ghost.recipes(realm.id)]);
      setItems(r);
      setRecipes(g);
    } catch (e) {
      setError(err(e));
    }
  }, [desktop, realm.id]);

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
          <div className="text-[15px] font-semibold tracking-[-0.01em] text-ink">Routines · {realm.name}</div>
          <div className="text-[11.5px] text-mute">
            Recipes and agent tasks on a schedule — on this computer, or on Metal while it sleeps.
          </div>
        </div>
        <button className="k-btn" disabled={!desktop || adding} onClick={() => setAdding(true)}>
          <Plus className="size-3.5" /> New routine
        </button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-4">
        {!desktop && (
          <p className="text-[12.5px] text-mute">
            Routines run in the desktop app (and on kestrel-runner) — they're stored in kestrel-core's realm database.
          </p>
        )}
        {adding && (
          <NewRoutine
            realmId={realm.id}
            recipes={recipes}
            onDone={() => {
              setAdding(false);
              void load();
            }}
          />
        )}
        {desktop && items.length === 0 && !adding && (
          <p className="text-[12.5px] text-faint">
            No routines in this realm yet. Turn a Ghost-Tab recipe or a recurring question into one.
          </p>
        )}
        {items.some((r) => r.schedule === "on:email") && (
          <div className="mb-3">
            <MailPanel />
          </div>
        )}
        <ul className="space-y-1.5" aria-label="Routines">
          {items.map((r) => {
            const st = STATUS[r.lastStatus] ?? STATUS[""]!;
            return (
              <li key={r.id} className="rounded-[10px] bg-black/20 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.05)]">
                <div className="flex items-center gap-3 px-3.5 py-2.5">
                  <button className="min-w-0 flex-1 text-left" onClick={() => setOpen(open === r.id ? null : r.id)}>
                    <div className="flex items-center gap-2 text-[13px] text-ink">
                      {r.name}
                      <span className="flex items-center gap-1 rounded-full bg-white/[0.05] px-1.5 py-px text-[10px] text-mute">
                        {r.runner === "metal" ? <Server className="size-2.5" /> : <Zap className="size-2.5" />}
                        {r.runner === "metal" ? "Metal" : "This computer"}
                      </span>
                      {!r.enabled && <span className="text-[10.5px] text-faint">paused</span>}
                    </div>
                    <div className="truncate text-[11px] text-faint">
                      {r.kind === "recipe" ? `Ghost-Tab ${r.target}` : r.target} · {describeSchedule(r.schedule)}
                      {r.nextRunAt && r.enabled
                        ? ` · next ${new Date(r.nextRunAt).toLocaleString([], { weekday: "short", hour: "2-digit", minute: "2-digit" })}`
                        : ""}
                    </div>
                  </button>
                  <span className={`text-[11px] ${st.tone}`} data-testid={`routine-status-${r.name}`}>
                    {st.label}
                    {r.lastRunAt ? ` · ${relativeTime(r.lastRunAt)}` : ""}
                  </span>
                  <button
                    className="k-btn !h-7 !px-2"
                    aria-label={`Run ${r.name} now`}
                    title="Run now"
                    onClick={() => void act(() => routines.runNow(r.id))}
                  >
                    <Play className="size-3" />
                  </button>
                  <button
                    className="k-btn !h-7 !px-2"
                    aria-label={r.enabled ? `Pause ${r.name}` : `Resume ${r.name}`}
                    title={r.enabled ? "Pause" : "Resume"}
                    onClick={() => void act(() => routines.save({ ...r, enabled: !r.enabled }))}
                  >
                    {r.enabled ? <Pause className="size-3" /> : <Play className="size-3 text-accent" />}
                  </button>
                  <button
                    className="k-btn !h-7 !px-2"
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
                  <pre
                    className="mx-3.5 mb-3 max-h-[220px] overflow-auto rounded-[8px] bg-black/30 p-2.5 font-mono text-[11px] whitespace-pre-wrap text-ink/85"
                    data-testid="routine-output"
                  >
                    {r.lastOutput || "No output yet."}
                  </pre>
                )}
              </li>
            );
          })}
        </ul>
        {error && <p className="mt-3 text-[12px] text-danger">{error}</p>}
      </div>
    </div>
  );
}

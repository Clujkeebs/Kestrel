import { useCallback, useEffect, useState } from "react";
import { AlarmClock, Pause, Play, Plus, Server, Trash2, Zap } from "lucide-react";
import type { GhostRecipe, Routine, RoutineKind, RoutineRunner } from "@kestrel/protocols";
import { ghost, inTauri, onRoutine, routines } from "../lib/host";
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
  return daily ? `daily at ${daily[1]}:${daily[2]}` : s;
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
  const [mode, setMode] = useState<"every" | "daily">("daily");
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
        inputs: kind === "recipe" ? inputs : {},
        schedule: mode === "every" ? `every:${every}` : `daily:${at}`,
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
            onChange={(e) => setMode(e.target.value as "every" | "daily")}
          >
            <option value="daily" className="bg-surface">
              Daily at
            </option>
            <option value="every" className="bg-surface">
              Every
            </option>
          </select>
          {mode === "daily" ? (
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
        <button className="k-btn k-btn-accent" onClick={() => void save()} disabled={!target.trim()}>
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
  const desktop = inTauri();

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

import { useState } from "react";
import { Hammer, Play, RotateCcw, Trash2 } from "lucide-react";
import { forge, hasHost } from "../lib/host";
import { relativeTime } from "../lib/time";
import { openForged, useForge } from "../stores/forgeStore";
import { useShell } from "../stores/shellStore";
import { useVault } from "../stores/vaultStore";

const IDEAS = [
  "A habit tracker with a 7-day streak grid",
  "A packing list for trips, grouped by bag",
  "A pomodoro timer that logs finished sessions",
];

/** Sprint 7 — describe an app, Kestrel forges it into a sandboxed window. */
export function AppForgeWindow() {
  const apps = useForge((s) => s.apps);
  const hasModel = useVault((s) => (s.status ?? []).some((p) => p.hasKey));
  const [draft, setDraft] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const desktop = hasHost();

  const forgeIt = (text: string) => {
    const t = text.trim();
    if (!t) return;
    useShell
      .getState()
      .askDrawer(
        `Build an app with create_app: ${t}. Make it genuinely useful, persist the operator's data with useAppStorage, and start empty.`,
        true,
      );
    setDraft("");
  };

  const act = async (fn: () => Promise<unknown>) => {
    setError(null);
    try {
      await fn();
      await useForge.getState().load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b border-white/[0.06] px-6 pt-5 pb-4">
        <div className="mb-1 flex items-center gap-2 text-[15px] font-semibold tracking-[-0.01em] text-ink">
          <Hammer className="size-4 text-accent" strokeWidth={1.75} /> My Apps
        </div>
        <p className="mb-3 max-w-[560px] text-[12px] leading-relaxed text-mute">
          Describe a tool and Kestrel builds it as a real app with its own window and saved data. Apps run in the same locked sandbox as
          widgets — no network, no files, no keys — and you can undo any change or remove them here.
        </p>
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            forgeIt(draft);
          }}
        >
          <input
            autoFocus
            className="k-input flex-1"
            aria-label="Describe an app"
            placeholder="e.g. a reading list with progress bars"
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            maxLength={1500}
          />
          <button type="submit" className="k-btn k-btn-accent shrink-0" disabled={!draft.trim()}>
            Build it
          </button>
        </form>
        {!desktop ? (
          <p className="mt-2 text-[11.5px] text-faint">
            Building apps needs Kestrel behind this page — open it on your server or the desktop app.
          </p>
        ) : (
          !hasModel && (
            <p className="mt-2 text-[11.5px] text-faint">
              Add a model in Vault &amp; Settings → Providers first (Ollama works for free). The agent does the building.
            </p>
          )
        )}
        <div className="mt-2.5 flex flex-wrap gap-1.5">
          {IDEAS.map((i) => (
            <button
              key={i}
              className="rounded-full bg-white/[0.04] px-2.5 py-1 text-[11px] text-mute hover:bg-white/[0.08] hover:text-ink"
              onClick={() => setDraft(i)}
            >
              {i}
            </button>
          ))}
        </div>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-6 py-4">
        <div className="k-label mb-2">Your apps</div>
        {apps.length === 0 ? (
          <p className="text-[12.5px] text-faint">No apps yet. Describe one above.</p>
        ) : (
          <ul className="space-y-1" aria-label="Your apps">
            {apps.map((a) => (
              <li key={a.name} className="group flex items-center gap-3 rounded-[10px] px-3 py-2 hover:bg-white/[0.035]">
                <div className="grid size-8 shrink-0 place-items-center rounded-[8px] bg-accent/10 text-accent">
                  <Hammer className="size-4" strokeWidth={1.75} />
                </div>
                <div className="min-w-0 flex-1">
                  <div className="text-[13px] text-ink">{a.title}</div>
                  <div className="truncate text-[11px] text-faint">
                    {a.blurb || a.name} · v{a.version} · {relativeTime(a.updatedAt)}
                  </div>
                </div>
                <button className="k-btn !h-7 !text-[11.5px]" onClick={() => openForged(a.name)} aria-label={`Open ${a.title}`}>
                  <Play className="size-3" /> Open
                </button>
                {a.canUndo && (
                  <button
                    className="k-btn !h-7 !text-[11.5px]"
                    onClick={() => void act(() => forge.undo(a.name))}
                    aria-label={`Undo last change to ${a.title}`}
                  >
                    <RotateCcw className="size-3" /> Undo
                  </button>
                )}
                <button
                  className="k-btn !h-7 !text-[11.5px]"
                  onClick={() =>
                    confirm === a.name ? void act(() => forge.remove(a.name)).then(() => setConfirm(null)) : setConfirm(a.name)
                  }
                  aria-label={`Remove ${a.title}`}
                >
                  <Trash2 className="size-3" /> {confirm === a.name ? "Remove app + its data?" : "Remove"}
                </button>
              </li>
            ))}
          </ul>
        )}
        {error && <p className="mt-3 text-[12px] text-danger">{error}</p>}
      </div>
    </div>
  );
}

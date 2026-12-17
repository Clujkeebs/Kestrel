import { useEffect, useState } from "react";
import { RotateCcw, Trash2 } from "lucide-react";
import type { MutationDetail } from "@kestrel/protocols";
import { diffLines } from "../lib/diff";
import { hasHost, mutations } from "../lib/host";
import { relativeTime } from "../lib/time";
import { useMutations } from "../stores/mutationStore";
import { spaced } from "../lib/plainName";

const err = (e: unknown) => (e instanceof Error ? e.message : String(e));

const ACTION_TONE: Record<string, string> = {
  created: "text-accent",
  updated: "text-ink/85",
  removed: "text-mute",
};

/** Every widget the agent built, plus the full change history with diffs and per-change undo. */
export function WidgetHistoryPane() {
  const widgets = useMutations((s) => s.widgets);
  const history = useMutations((s) => s.history);
  const [selected, setSelected] = useState<number | null>(null);
  const [detail, setDetail] = useState<MutationDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showCode, setShowCode] = useState(false);

  useEffect(() => {
    void useMutations.getState().load();
  }, []);

  useEffect(() => {
    if (selected == null) return;
    let live = true;
    mutations
      .detail(selected)
      .then((d) => live && setDetail(d))
      .catch((e) => live && setError(err(e)));
    return () => {
      live = false;
    };
  }, [selected]);

  const undo = async (id: number) => {
    setError(null);
    try {
      await mutations.undo(id);
      await useMutations.getState().load();
      setSelected(null);
      setDetail(null);
    } catch (e) {
      setError(err(e));
    }
  };

  return (
    <>
      <header className="mb-5">
        <h2 className="text-[17px] font-semibold tracking-[-0.015em] text-ink">Widget history</h2>
        <p className="mt-1 max-w-[520px] text-[12.5px] leading-relaxed text-mute">
          Everything Kestrel has built onto your desktop, and every change it made. Each change keeps a snapshot — undo any of them, not
          just the last.
        </p>
      </header>
      {!hasHost() && (
        <p className="mb-5 text-[12.5px] text-mute">Widgets live in kestrel-core's realm database — open the desktop app to see them.</p>
      )}

      <div className="k-label mb-2">On your desktop</div>
      {widgets.length === 0 ? (
        <p className="mb-6 text-[12.5px] text-faint">No widgets yet. Ask Kestrel: “make a widget that shows today's profit”.</p>
      ) : (
        <div className="mb-6 flex flex-wrap gap-2">
          {widgets.map((w) => (
            <span key={w.name} className="flex items-center gap-2 rounded-[8px] bg-white/[0.04] py-1 pr-1 pl-2.5 text-[12px] text-ink/90">
              {spaced(w.name)}
              <span className="text-[10.5px] text-faint">v{w.version}</span>
              <button
                aria-label={`Remove ${spaced(w.name)}`}
                className="grid size-6 place-items-center rounded-[6px] text-mute hover:bg-white/[0.06] hover:text-ink"
                onClick={() => void useMutations.getState().remove(w.name)}
              >
                <Trash2 className="size-3.5" strokeWidth={1.75} />
              </button>
            </span>
          ))}
        </div>
      )}

      <div className="k-label mb-2">History</div>
      {history.length === 0 ? (
        <p className="text-[12.5px] text-faint">No changes yet.</p>
      ) : (
        <div className="flex min-h-0 flex-col gap-4 sm:flex-row">
          <ol className="w-full shrink-0 sm:w-[280px] space-y-0.5" aria-label="Widget history">
            {history.map((m) => (
              <li key={m.id}>
                <button
                  onClick={() => setSelected(m.id)}
                  className={`flex w-full flex-col rounded-[8px] px-2.5 py-1.5 text-left transition-colors ${
                    selected === m.id ? "bg-white/[0.08]" : "hover:bg-white/[0.04]"
                  }`}
                >
                  <span className="flex items-center gap-2 text-[12.5px]">
                    <span className={ACTION_TONE[m.action] ?? "text-ink"}>{m.action}</span>
                    <span className="text-ink">{spaced(m.widget)}</span>
                    <span className="ml-auto text-[10.5px] text-faint">#{m.id}</span>
                  </span>
                  <span className="truncate text-[11px] text-mute">
                    {m.status === "reverted" ? "reverted · " : ""}
                    {/^(agent: )?(undo|revert)\b/i.test(m.prompt)
                      ? "undo of an earlier change"
                      : m.prompt.startsWith("agent: ")
                        ? "by Kestrel"
                        : m.prompt || "—"}{" "}
                    · {relativeTime(m.createdAt)}
                  </span>
                </button>
              </li>
            ))}
          </ol>
          <div className="min-w-0 flex-1">
            {detail && detail.mutation.id === selected ? (
              <div data-testid="mutation-detail">
                <div className="mb-2 flex items-center gap-2">
                  <span className="text-[13px] text-ink">
                    {spaced(detail.mutation.widget)} · change #{detail.mutation.id}
                  </span>
                  <button className="k-btn ml-auto !h-7 !text-[11.5px]" onClick={() => void undo(detail.mutation.id)}>
                    <RotateCcw className="size-3.5" strokeWidth={1.75} /> Undo this change
                  </button>
                </div>
                {(() => {
                  const said = detail.mutation.prompt.replace(/^agent: /, "").trim();
                  // Only what they actually asked, never a code name like "TodayLessons".
                  const asked = /\s/.test(said) && said !== "removed" && !/^(undo|revert)\b/i.test(said) ? said : "";
                  const undone = /^(undo|revert)\b/i.test(said);
                  return (
                    <p className="mb-3 text-[12.5px] leading-relaxed text-mute">
                      {undone
                        ? "This put the widget back the way it was before an earlier change"
                        : detail.mutation.action === "created"
                          ? "Kestrel built this widget"
                          : detail.mutation.action === "removed"
                            ? "Kestrel removed this widget"
                            : "Kestrel changed this widget"}
                      {asked ? <> after you asked: “{asked}”</> : null}.
                    </p>
                  );
                })()}
                <button className="k-btn mb-2 !h-7 !text-[11.5px]" aria-expanded={showCode} onClick={() => setShowCode((v) => !v)}>
                  {showCode ? "Hide code" : "Show code"}
                </button>
                {showCode && (
                  <pre className="max-h-[300px] overflow-auto rounded-[8px] bg-black/30 p-2.5 font-mono text-[11px] leading-[1.55]">
                    {diffLines(detail.before ?? "", detail.after ?? "").map((l, i) => (
                      <div
                        key={i}
                        className={
                          l.kind === "add"
                            ? "bg-accent/10 text-ink"
                            : l.kind === "del"
                              ? "text-mute line-through decoration-white/20"
                              : "text-faint"
                        }
                      >
                        {l.kind === "add" ? "+ " : l.kind === "del" ? "− " : "  "}
                        {l.text}
                      </div>
                    ))}
                  </pre>
                )}
              </div>
            ) : (
              <p className="pt-1 text-[12px] text-faint">Pick a change to see what it did.</p>
            )}
          </div>
        </div>
      )}
      {error && <p className="mt-4 text-[12px] text-[#ff8a7a]">{error}</p>}
    </>
  );
}

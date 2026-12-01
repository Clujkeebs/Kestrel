import { useCallback, useEffect, useState } from "react";
import { Copy, ShieldCheck, ShieldAlert } from "lucide-react";
import type { AuditCheck, AuditEntry } from "@kestrel/protocols";
import { audit, hasHost } from "../lib/host";
import { relativeTime } from "../lib/time";
import { useActiveRealm } from "../stores/realmStore";

const OUTCOME: Record<string, { label: string; tone: string }> = {
  done: { label: "done", tone: "text-ok" },
  denied: { label: "blocked", tone: "text-danger" },
  declined: { label: "you declined", tone: "text-mute" },
  needs_you: { label: "needs you", tone: "text-accent" },
  error: { label: "failed", tone: "text-danger" },
};

/**
 * Failed attempts the agent retried successfully within two minutes (same tool): folded into the
 * success row for display. The log itself keeps every entry (Copy and Verify see them all).
 */
export function foldRetries(items: AuditEntry[]): { shown: AuditEntry[]; retried: Set<number> } {
  const hidden = new Set<number>();
  const retried = new Set<number>();
  for (const e of items) {
    if (e.outcome !== "error") continue;
    const ok = items.find((f) => f.tool === e.tool && f.outcome === "done" && f.at >= e.at && f.at - e.at < 120_000 && f.id > e.id);
    if (ok) {
      hidden.add(e.id);
      retried.add(ok.id);
    }
  }
  return { shown: items.filter((e) => !hidden.has(e.id)), retried };
}

/** Settings → Activity: every agent action in this realm, from a tamper-evident log. */
export function ActivityPane() {
  const realm = useActiveRealm();
  const [items, setItems] = useState<AuditEntry[]>([]);
  const [check, setCheck] = useState<AuditCheck | null>(null);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setItems(await audit.list(realm.id));
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, [realm.id]);

  useEffect(() => {
    void load();
  }, [load]);
  const folded = foldRetries(items);

  return (
    <>
      <header className="mb-5">
        <h2 className="text-[17px] font-semibold tracking-[-0.015em] text-ink">Activity · {realm.name}</h2>
        <p className="mt-1 max-w-[540px] text-[12.5px] leading-relaxed text-mute">
          Everything Kestrel's agents did or tried in this space — whether the Safety setting let it happen, and how it ended. Each entry is
          sealed to the one before, so the log can't be quietly edited.
        </p>
      </header>
      {!hasHost() && (
        <p className="mb-5 text-[12.5px] text-mute">
          The activity log lives in kestrel-core's realm database — open the desktop app to see it.
        </p>
      )}
      {hasHost() && (
        <div className="mb-4 flex items-center gap-2">
          <button
            className="k-btn"
            onClick={() =>
              void audit
                .verify()
                .then(setCheck)
                .catch((e: unknown) => setError(String(e)))
            }
          >
            <ShieldCheck className="size-3.5" strokeWidth={1.75} /> Verify log
          </button>
          <button
            className="k-btn"
            disabled={!items.length}
            onClick={() =>
              void navigator.clipboard
                ?.writeText(JSON.stringify(items, null, 2))
                .then(() => setCopied(true))
                .catch(() => setError("Copy isn't available here."))
            }
          >
            <Copy className="size-3.5" strokeWidth={1.75} /> {copied ? "Copied" : "Copy the log"}
          </button>
          {check && (
            <span className={`flex items-center gap-1.5 text-[12px] ${check.ok ? "text-ok" : "text-danger"}`} data-testid="audit-check">
              {check.ok ? <ShieldCheck className="size-3.5" /> : <ShieldAlert className="size-3.5" />}
              {check.ok ? `Intact — ${check.entries} entries verified` : `Tampered — the chain breaks at entry #${check.brokenAt}`}
            </span>
          )}
        </div>
      )}
      {hasHost() && items.length === 0 && <p className="text-[12.5px] text-faint">Nothing done in this space yet.</p>}
      <ul className="overflow-hidden rounded-[12px] bg-black/20 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.06)]" aria-label="Activity">
        {folded.shown.map((e, i) => {
          const o = OUTCOME[e.outcome] ?? { label: e.outcome, tone: "text-mute" };
          return (
            <li key={e.id} className={`flex items-baseline gap-3 px-4 py-2 text-[12px] ${i ? "border-t border-white/[0.05]" : ""}`}>
              <span className="w-[62px] shrink-0 text-[10.5px] text-faint">{relativeTime(e.at)}</span>
              <span className="min-w-0 flex-1 truncate text-ink/90" title={e.summary}>
                {e.summary}
              </span>
              <span className="shrink-0 font-mono text-[10.5px] text-faint">{e.risk}</span>
              <span className={`w-[92px] shrink-0 text-right text-[11px] ${o.tone}`} title={e.detail}>
                {o.label}
                {e.outcome === "done" && e.detail === "approved" ? " · ok'd" : ""}
                {folded.retried.has(e.id) ? " · on retry" : ""}
              </span>
            </li>
          );
        })}
      </ul>
      {error && <p className="mt-3 text-[12px] text-danger">{error}</p>}
    </>
  );
}

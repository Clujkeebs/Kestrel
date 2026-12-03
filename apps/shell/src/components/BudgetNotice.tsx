import { useCallback, useEffect, useState } from "react";
import { Gauge } from "lucide-react";
import type { BudgetStatus } from "@kestrel/protocols";
import { budget, hasHost, onTasks } from "../lib/host";
import { openApp } from "../lib/actions";
import { useActiveRealm } from "../stores/realmStore";

const fmt = (n: number) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${Math.round(n / 1e3)}k` : String(n));

/** On Today once a space has used 80% of its monthly token budget: before the brake, not after. */
export function BudgetNotice() {
  const realm = useActiveRealm();
  const [st, setSt] = useState<BudgetStatus | null>(null);
  const load = useCallback(() => {
    void budget
      .get(realm.id)
      .then(setSt)
      .catch(() => setSt(null));
  }, [realm.id]);
  useEffect(() => {
    if (!hasHost()) return;
    load();
    let off: (() => void) | undefined;
    void onTasks(load).then((u) => (off = u));
    return () => off?.();
  }, [load]);
  if (!st || !st.monthlyTokens || st.usedTokens * 5 < st.monthlyTokens * 4) return null;
  const pct = Math.min(100, Math.floor((st.usedTokens / st.monthlyTokens) * 100));
  const resets = new Date(st.resetsAt).toLocaleDateString(undefined, { month: "short", day: "numeric" });
  return (
    <div
      className="mb-2 flex items-start gap-2 rounded-[12px] bg-white/[0.035] px-3 py-2 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]"
      data-testid="budget-notice"
    >
      <Gauge className={`mt-[3px] size-3.5 shrink-0 ${pct >= 100 ? "text-danger" : "text-accent"}`} />
      <p className="min-w-0 flex-1 text-[12.5px] leading-snug text-ink">
        {realm.name} has used {pct}% of its monthly budget{" "}
        <span className="text-mute">
          ({fmt(st.usedTokens)} of {fmt(st.monthlyTokens)} tokens). {pct >= 100 ? "Paid models are paused" : "Paid models stop at 100%"}{" "}
          until {resets}.
        </span>
      </p>
      <button
        className="h-6 shrink-0 rounded-[6px] bg-white/[0.07] px-2 text-[11.5px] text-ink hover:bg-white/[0.12]"
        onClick={() => openApp("vault", { section: "realms" })}
      >
        Change
      </button>
    </div>
  );
}

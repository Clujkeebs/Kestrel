import { useEffect, useState } from "react";
import type { BudgetStatus } from "@kestrel/protocols";
import { budget } from "../lib/host";

const fmt = (n: number) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${Math.round(n / 1e3)}k` : String(n));
const STEPS = [0, 250_000, 1_000_000, 5_000_000, 20_000_000, 100_000_000];

/** Monthly token budget for one realm. Enforced in kestrel-core; local models never count. */
export function BudgetRow({ realmId, name }: { realmId: string; name: string }) {
  const [st, setSt] = useState<BudgetStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void budget
      .get(realmId)
      .then(setSt)
      .catch(() => setSt(null));
  }, [realmId]);

  if (!st) return null;
  const pct = st.monthlyTokens ? Math.min(100, (st.usedTokens / st.monthlyTokens) * 100) : 0;
  const set = async (n: number) => {
    setError(null);
    try {
      await budget.set(realmId, n);
      setSt(await budget.get(realmId));
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <div className="mt-3" data-testid={`budget-${realmId}`}>
      <div className="flex items-center justify-between gap-3">
        <span className="k-label">Monthly budget</span>
        <select
          aria-label={`${name} monthly token budget`}
          className="k-input !h-7 !w-[150px] !text-[11.5px]"
          value={STEPS.includes(st.monthlyTokens) ? st.monthlyTokens : st.monthlyTokens}
          onChange={(e) => void set(Number(e.target.value))}
        >
          {[...new Set([...STEPS, st.monthlyTokens])]
            .sort((a, b) => a - b)
            .map((n) => (
              <option key={n} value={n} className="bg-surface">
                {n === 0 ? "No limit" : `${fmt(n)} tokens`}
              </option>
            ))}
        </select>
      </div>
      <div className="mt-1.5 flex items-center gap-2">
        <div className="h-1 flex-1 overflow-hidden rounded-full bg-white/[0.06]">
          <div
            className={`h-full rounded-full ${pct >= 100 ? "bg-danger" : "bg-accent"}`}
            style={{ width: `${st.monthlyTokens ? pct : 0}%` }}
          />
        </div>
        <span className="font-mono text-[10.5px] text-faint tabular-nums">
          {fmt(st.usedTokens)}
          {st.monthlyTokens ? ` / ${fmt(st.monthlyTokens)}` : ""} this month
        </span>
      </div>
      <p className="mt-1 text-[10.5px] text-faint">
        Enforced before every paid request and between agent steps. Local models are free and never count.
      </p>
      {error && <p className="mt-1 text-[11px] text-danger">{error}</p>}
    </div>
  );
}

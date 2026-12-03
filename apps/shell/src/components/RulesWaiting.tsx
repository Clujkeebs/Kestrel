import { useCallback, useEffect, useState } from "react";
import { Scale } from "lucide-react";
import { hasHost, onRules, rulesApi } from "../lib/host";
import { openApp } from "../lib/actions";

/** Rules Kestrel drafted (e.g. "never send as me") only work once approved: say so on Today. */
export function RulesWaiting() {
  const [n, setN] = useState(0);
  const load = useCallback(() => {
    void rulesApi
      .list()
      .then((r) => setN(r.filter((c) => c.status === "draft").length))
      .catch(() => setN(0));
  }, []);
  useEffect(() => {
    if (!hasHost()) return;
    load();
    let off: (() => void) | undefined;
    void onRules(load).then((u) => (off = u));
    return () => off?.();
  }, [load]);
  if (n === 0) return null;
  return (
    <div
      className="mb-2 flex items-center gap-2 rounded-[12px] bg-white/[0.035] px-3 py-2 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.06)]"
      data-testid="rules-waiting"
    >
      <Scale className="size-3.5 shrink-0 text-accent" />
      <p className="min-w-0 flex-1 text-[12.5px] text-ink">
        {n === 1 ? "1 rule is waiting for your OK" : `${n} rules are waiting for your OK`}
        <span className="text-mute"> — they only work once you turn them on.</span>
      </p>
      <button
        className="h-6 shrink-0 rounded-[6px] bg-white/[0.07] px-2 text-[11.5px] [@media(pointer:coarse)]:h-8 [@media(pointer:coarse)]:px-3 text-ink hover:bg-white/[0.12]"
        onClick={() => openApp("vault", { section: "rules" })}
      >
        Review
      </button>
    </div>
  );
}

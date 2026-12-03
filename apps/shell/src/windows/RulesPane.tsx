import { useCallback, useEffect, useState } from "react";
import { Check, ShieldCheck, Sparkles, Trash2 } from "lucide-react";
import type { RuleCard } from "@kestrel/protocols";
import { hasHost, onRules, rulesApi } from "../lib/host";
import { relativeTime } from "../lib/time";
import { useShell } from "../stores/shellStore";

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));
const SPEND_STOPS = [0, 5, 25, 100, 500];

/**
 * Rule cards: your own limits, in your words. Kestrel turns a rule into a strict card,
 * tests it, and saves it as a draft; it only takes effect when you approve it here.
 * Cards are enforced in kestrel-core for every agent, routine, background tab and connector.
 */
export function RulesPane() {
  const [busy, setBusy] = useState<string | null>(null);
  const [cards, setCards] = useState<RuleCard[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [text, setText] = useState("");
  const host = hasHost();

  const load = useCallback(async () => {
    if (!hasHost()) return;
    try {
      setCards(await rulesApi.list());
      setError(null);
    } catch (e) {
      setError(msg(e));
    }
  }, []);

  useEffect(() => {
    void load();
    let off: (() => void) | undefined;
    void onRules(() => void load()).then((u) => (off = u));
    return () => off?.();
  }, [load]);

  const act = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
      await load();
    } catch (e) {
      setError(msg(e));
    }
  };

  const spend = cards.find((c) => c.id === "sys_spend");
  const spendNow = spend ? Number(spend.rule.require[0]?.value ?? 0) : null;
  const drafts = cards.filter((c) => c.status === "draft");
  const mine = cards.filter((c) => c.status !== "draft" && !c.id.startsWith("sys_"));

  return (
    <div data-testid="rules-pane">
      <h2 className="text-[18px] font-semibold tracking-[-0.015em] text-ink">Rules</h2>
      <p className="mt-1 mb-5 max-w-[560px] text-[12.5px] text-mute">
        Your limits, in your words. Kestrel turns each one into a strict rule card, tests it, and saves it as a draft. It only takes effect
        when you approve it. Cards are enforced in code for every agent, routine, background tab and connector. The AI can't change or
        switch one off.
      </p>

      <form
        className="mb-6 flex items-center gap-2 rounded-[12px] bg-accent/[0.07] p-2 pl-3.5 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--k-accent)_22%,transparent)]"
        onSubmit={(e) => {
          e.preventDefault();
          if (!text.trim()) return;
          useShell.getState().askDrawer(`Make me a rule card: ${text.trim()}`, true);
          setText("");
        }}
      >
        <Sparkles className="size-4 shrink-0 text-accent" strokeWidth={1.75} />
        <input
          className="min-w-0 flex-1 bg-transparent text-[13px] text-ink outline-none placeholder:text-faint"
          placeholder="Write a rule: “crypto: never more than $200 a day, Coinbase only”"
          value={text}
          onChange={(e) => setText(e.target.value)}
          aria-label="Write a rule"
          disabled={!host}
        />
        <button type="submit" className="k-btn k-btn-accent !h-8" disabled={!text.trim() || !host}>
          Make a rule
        </button>
      </form>

      {!host && (
        <p className="mb-4 text-[12px] text-faint">Rules are enforced by kestrel-core: open the Kestrel app or your Kestrel server.</p>
      )}
      {error && <p className="mb-4 rounded-[8px] bg-danger/12 px-3 py-2 text-[12px] text-danger">{error}</p>}

      <div className="k-label mb-2">Spending without asking</div>
      <div className="mb-6 flex flex-wrap items-center gap-1.5" role="radiogroup" aria-label="Spending without asking">
        <button
          role="radio"
          aria-checked={spendNow === null}
          disabled={!host}
          onClick={() => void act(() => rulesApi.setSpending(null))}
          className={`h-8 rounded-[8px] px-3 text-[12px] ${spendNow === null ? "bg-white/[0.1] text-ink" : "bg-black/20 text-mute hover:text-ink"}`}
        >
          Use space setting
        </button>
        {SPEND_STOPS.map((usd) => (
          <button
            key={usd}
            role="radio"
            aria-checked={spendNow === usd}
            disabled={!host}
            onClick={() => void act(() => rulesApi.setSpending(usd))}
            className={`h-8 rounded-[8px] px-3 font-mono text-[12px] tabular-nums ${
              spendNow === usd ? "bg-accent text-accent-ink" : "bg-black/20 text-mute hover:text-ink"
            }`}
          >
            {usd === 0 ? "Always ask" : `$${usd}/day`}
          </button>
        ))}
      </div>

      {drafts.length > 0 && (
        <>
          <div className="k-label mb-2">Waiting for you</div>
          <div className="mb-6 space-y-2">
            {drafts.map((c) => (
              <div
                key={c.id}
                className="rounded-[12px] bg-accent/[0.06] p-3.5 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--k-accent)_25%,transparent)]"
              >
                <div className="text-[13.5px] font-medium text-ink">{c.title}</div>
                <p className="mt-1 text-[12px] text-mute">{c.reads}</p>
                <div className="mt-3 flex gap-2">
                  {/* One tap at a time: while it saves the list doesn't move under a second tap. */}
                  <button
                    className="k-btn k-btn-accent !h-8"
                    disabled={busy !== null}
                    onClick={() => {
                      setBusy(c.id);
                      void act(() => rulesApi.setStatus(c.id, "active")).finally(() => setBusy(null));
                    }}
                  >
                    <Check className="size-3.5" /> {busy === c.id ? "Turning on…" : "Approve"}
                  </button>
                  <button
                    className="k-btn !h-8"
                    disabled={busy !== null}
                    onClick={() => {
                      setBusy(c.id);
                      void act(() => rulesApi.remove(c.id)).finally(() => setBusy(null));
                    }}
                  >
                    Discard
                  </button>
                </div>
              </div>
            ))}
          </div>
        </>
      )}

      <div className="k-label mb-2">Your rule cards</div>
      {mine.length === 0 ? (
        <p className="text-[12.5px] text-faint">No rules yet. Write one above, or tell Kestrel in chat (“never message anyone as me”).</p>
      ) : (
        <div className="divide-y divide-white/[0.05] overflow-hidden rounded-[12px] bg-black/20 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)]">
          {mine.map((c) => (
            <div key={c.id} className="flex items-start gap-3 px-3.5 py-3">
              <ShieldCheck className={`mt-0.5 size-4 shrink-0 ${c.status === "active" ? "text-ok" : "text-faint"}`} strokeWidth={1.75} />
              <div className="min-w-0 flex-1">
                <div className={`text-[13px] ${c.status === "active" ? "text-ink" : "text-faint line-through"}`}>{c.title}</div>
                <p className="mt-0.5 text-[11.5px] text-mute">{c.reads}</p>
                <p className="mt-0.5 text-[11px] text-faint">Added {relativeTime(c.createdAt)}</p>
              </div>
              <button
                className="k-btn !h-7 shrink-0"
                aria-label={c.status === "active" ? `Pause ${c.title}` : `Turn on ${c.title}`}
                onClick={() => void act(() => rulesApi.setStatus(c.id, c.status === "active" ? "off" : "active"))}
              >
                {c.status === "active" ? "Pause" : "Turn on"}
              </button>
              <button
                className="grid size-7 shrink-0 place-items-center rounded-[7px] text-faint hover:bg-danger/10 hover:text-danger"
                aria-label={`Delete ${c.title}`}
                onClick={() => void act(() => rulesApi.remove(c.id))}
              >
                <Trash2 className="size-3.5" />
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

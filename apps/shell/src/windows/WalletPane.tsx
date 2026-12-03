import { useCallback, useEffect, useState } from "react";
import { CreditCard, KeyRound, LockKeyhole, Trash2 } from "lucide-react";
import type { WalletEntry } from "@kestrel/protocols";
import { hasHost, inServer, wallet } from "../lib/host";
import { relativeTime } from "../lib/time";

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

type Draft =
  | { kind: "login"; id?: string; label: string; site: string; username: string; password: string }
  | { kind: "card"; id?: string; label: string; name: string; number: string; exp: string; cvc: string; zip: string };

const NEW_LOGIN: Draft = { kind: "login", label: "", site: "", username: "", password: "" };
const NEW_CARD: Draft = { kind: "card", label: "", name: "", number: "", exp: "", cvc: "", zip: "" };

/**
 * Passwords and cards. Saved encrypted next to your model keys; this screen (and every
 * agent) only ever sees the site, username and the card's last four digits. The Browser
 * fills them in for you — a login only on its own site, a card only when you say so.
 */
export function WalletPane() {
  const [items, setItems] = useState<WalletEntry[]>([]);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setItems(await wallet.list());
    } catch (e) {
      setError(msg(e));
    }
  }, []);
  useEffect(() => void load(), [load]);

  const save = async () => {
    if (!draft) return;
    setBusy(true);
    setError(null);
    try {
      if (draft.kind === "login") await wallet.saveLogin(draft);
      else await wallet.saveCard(draft);
      setDraft(null);
      await load();
    } catch (e) {
      setError(msg(e));
    } finally {
      setBusy(false);
    }
  };

  const edit = (e: WalletEntry) =>
    setDraft(
      e.kind === "login"
        ? { kind: "login", id: e.id, label: e.label, site: e.site ?? "", username: e.username ?? "", password: "" }
        : { kind: "card", id: e.id, label: e.label, name: "", number: "", exp: e.exp ?? "", cvc: "", zip: "" },
    );

  const set = (k: string, v: string) => setDraft((d) => (d ? ({ ...d, [k]: v } as Draft) : d));
  const field = (
    k: string,
    label: string,
    opts: { type?: string; placeholder?: string; auto?: string; mode?: "numeric" | "url" | "email" } = {},
  ) => (
    <label className="block">
      <span className="k-label mb-1 block">{label}</span>
      <input
        className="k-input w-full"
        type={opts.type ?? "text"}
        value={(draft as Record<string, string> | null)?.[k] ?? ""}
        onChange={(e) => set(k, e.target.value)}
        placeholder={opts.placeholder}
        autoComplete={opts.auto ?? "off"}
        inputMode={opts.mode}
        autoCapitalize="none"
        autoCorrect="off"
        spellCheck={false}
        aria-label={label}
      />
    </label>
  );

  return (
    <div data-testid="wallet-pane">
      <h2 className="text-[18px] font-semibold tracking-[-0.015em] text-ink">Passwords &amp; cards</h2>
      <p className="mt-1 mb-5 max-w-[620px] text-[12.5px] text-mute">
        Saved encrypted {inServer() ? "in your account's vault on this server" : "in your computer's keychain"}, next to your model keys.
        Nobody sees them again — not this screen, not your agents. The Browser types them in for you: a login only on its own site, a card
        only when you tap it (or approve an agent asking).
      </p>

      {!hasHost() ? (
        <p className="text-[12.5px] text-faint">Open Kestrel on your server or the desktop app to save passwords and cards.</p>
      ) : (
        <>
          {!draft && (
            <div className="mb-5 flex flex-wrap gap-2">
              <button className="k-btn k-btn-accent" onClick={() => setDraft(NEW_LOGIN)}>
                <KeyRound className="size-3.5" /> Add a login
              </button>
              <button className="k-btn" onClick={() => setDraft(NEW_CARD)}>
                <CreditCard className="size-3.5" /> Add a card
              </button>
            </div>
          )}

          {draft && (
            <div className="mb-6 max-w-[520px] space-y-3 rounded-[12px] bg-white/[0.03] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]">
              <div className="text-[13px] font-medium text-ink">
                {draft.id ? "Edit" : "New"} {draft.kind === "login" ? "login" : "card"}
              </div>
              {draft.kind === "login" ? (
                <>
                  {field("site", "Website", { placeholder: "ebay.com", mode: "url" })}
                  {field("username", "Username or email", { mode: "email" })}
                  {field("password", draft.id ? "Password (leave empty to keep it)" : "Password", {
                    type: "password",
                    auto: "new-password",
                  })}
                  {field("label", "Name (optional)", { placeholder: "eBay" })}
                </>
              ) : (
                <>
                  {field("number", draft.id ? "Card number (leave empty to keep it)" : "Card number", {
                    mode: "numeric",
                    placeholder: "1234 5678 9012 3456",
                  })}
                  <div className="grid grid-cols-3 gap-2">
                    {field("exp", "Expires", { placeholder: "MM/YY", mode: "numeric" })}
                    {field("cvc", draft.id ? "CVC (empty = keep)" : "CVC", { type: "password", mode: "numeric" })}
                    {field("zip", "Billing ZIP")}
                  </div>
                  {field("name", "Name on card")}
                  {field("label", "Name (optional)", { placeholder: "Everyday Visa" })}
                </>
              )}
              <div className="flex gap-2 pt-1">
                <button className="k-btn k-btn-accent" disabled={busy} onClick={() => void save()}>
                  {busy ? "Saving…" : "Save"}
                </button>
                <button
                  className="k-btn"
                  onClick={() => {
                    setDraft(null);
                    setError(null);
                  }}
                >
                  Cancel
                </button>
              </div>
            </div>
          )}

          {error && <div className="mb-4 max-w-[520px] rounded-[8px] bg-danger/15 px-3 py-2 text-[12px] text-ink">{error}</div>}

          {items.length === 0 ? (
            <p className="text-[12.5px] text-faint">Nothing saved yet.</p>
          ) : (
            <ul className="max-w-[620px] space-y-1" aria-label="Saved passwords and cards">
              {items.map((e) => (
                <li key={e.id} className="group flex items-center gap-3 rounded-[10px] px-3 py-2 hover:bg-white/[0.035]">
                  <div className="grid size-8 shrink-0 place-items-center rounded-[8px] bg-accent/10 text-accent">
                    {e.kind === "card" ? <CreditCard className="size-4" /> : <KeyRound className="size-4" />}
                  </div>
                  <button className="min-w-0 flex-1 text-left" onClick={() => edit(e)} aria-label={`Edit ${e.label}`}>
                    <div className="text-[13px] text-ink">{e.label}</div>
                    <div className="truncate font-mono text-[11px] text-faint">
                      {e.kind === "card"
                        ? `${e.brand ?? "Card"} •••• ${e.last4 ?? ""} · ${e.exp ?? ""}`
                        : `${e.username ?? "no username"} · ${(e.site ?? "").replace(/^https:\/\//, "")}`}
                      {" · "}
                      {relativeTime(e.updatedAt)}
                    </div>
                  </button>
                  <LockKeyhole className="size-3.5 shrink-0 text-faint" aria-hidden />
                  <button
                    className={`k-btn !h-7 !px-2 ${confirm === e.id ? "!text-danger" : ""}`}
                    aria-label={confirm === e.id ? `Really delete ${e.label}` : `Delete ${e.label}`}
                    onClick={() =>
                      confirm === e.id
                        ? void wallet
                            .remove(e.id)
                            .then(load)
                            .catch((x) => setError(msg(x)))
                            .finally(() => setConfirm(null))
                        : setConfirm(e.id)
                    }
                  >
                    {confirm === e.id ? "Delete" : <Trash2 className="size-3.5" />}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </div>
  );
}

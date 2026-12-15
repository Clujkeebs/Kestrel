import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Check, Copy, CreditCard, Eye, EyeOff, KeyRound, Search, ShieldAlert, Trash2, Upload, Wand2 } from "lucide-react";
import type { WalletEntry } from "@kestrel/protocols";
import { hasHost, inServer, wallet } from "../lib/host";
import { relativeTime } from "../lib/time";
import { setBreached, useBreached } from "../lib/breaches";

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

type Draft =
  | {
      kind: "login";
      id?: string;
      label: string;
      site: string;
      username: string;
      password: string;
      /** A new two-step key ("" = keep what's saved). */
      totp: string;
      /** Editing a login that has a key: what to do with it. */
      hadTotp?: boolean;
      removeTotp?: boolean;
    }
  | { kind: "card"; id?: string; label: string; name: string; number: string; exp: string; cvc: string; zip: string };

const NEW_LOGIN: Draft = { kind: "login", label: "", site: "", username: "", password: "", totp: "" };
const NEW_CARD: Draft = { kind: "card", label: "", name: "", number: "", exp: "", cvc: "", zip: "" };

type Filter = "all" | "weak" | "reused";

const isWeak = (e: WalletEntry) => e.kind === "login" && e.strength === "weak";
const isReused = (e: WalletEntry) => e.kind === "login" && (e.reused ?? 0) > 0;

/**
 * Passwords and cards. Saved encrypted next to your model keys; agents and pages never see
 * them, and the Browser types them in — a login only on its own site, a card only when you
 * say so. You can show or copy your own passwords (a server asks for your account password
 * first), make new ones, import an export from another manager, and see which are weak or
 * used on more than one site.
 */
export function WalletPane() {
  const [items, setItems] = useState<WalletEntry[]>([]);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [showDraftPassword, setShowDraftPassword] = useState(false);
  const file = useRef<HTMLInputElement>(null);

  const load = useCallback(async () => {
    try {
      setItems(await wallet.list());
    } catch (e) {
      setError(msg(e));
    }
  }, []);
  useEffect(() => void load(), [load]);

  const breachedIds = useBreached();
  const [checking, setChecking] = useState(false);
  // Have I Been Pwned, asked from Rust with a 5-character hash prefix per password; on request only.
  const checkBreaches = () => {
    setChecking(true);
    setError(null);
    void wallet
      .breached()
      .then((ids) => {
        setBreached(ids);
        setNote(
          ids.length
            ? `${ids.length} saved password${ids.length === 1 ? " is" : "s are"} in a known data breach. They're marked below; change them on their sites.`
            : "None of your saved passwords showed up in a known data breach.",
        );
      })
      .catch((e) => setError(msg(e)))
      .finally(() => setChecking(false));
  };
  const breached = items.filter((e) => breachedIds.has(e.id)).length;
  const weak = items.filter(isWeak).length;
  const reused = items.filter(isReused).length;
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter(
      (e) =>
        (filter === "all" || (filter === "weak" ? isWeak(e) : isReused(e))) &&
        (!q || [e.label, e.site, e.username, e.brand, e.last4].some((v) => v?.toLowerCase().includes(q))),
    );
  }, [items, query, filter]);

  const save = async () => {
    if (!draft) return;
    setBusy(true);
    setError(null);
    try {
      if (draft.kind === "login") {
        const { totp, removeTotp, hadTotp: _had, kind: _kind, ...rest } = draft;
        await wallet.saveLogin({ ...rest, totp: totp.trim() ? totp.trim() : removeTotp ? "" : undefined });
      } else await wallet.saveCard(draft);
      setDraft(null);
      await load();
    } catch (e) {
      setError(msg(e));
    } finally {
      setBusy(false);
    }
  };

  const importFile = async (f: File) => {
    setError(null);
    setNote(null);
    if (f.size > 5_000_000) return setError("That file is too big for a password export.");
    try {
      const r = await wallet.importCsv(await f.text());
      setNote(
        `Imported ${r.added} new login${r.added === 1 ? "" : "s"}` +
          (r.updated ? `, updated ${r.updated}` : "") +
          (r.skipped ? `, skipped ${r.skipped} without a usable website or password` : "") +
          ". Delete the exported file now: it holds your passwords in plain text.",
      );
      await load();
    } catch (e) {
      setError(msg(e));
    }
  };

  const edit = (e: WalletEntry) => {
    setShowDraftPassword(false);
    setDraft(
      e.kind === "login"
        ? {
            kind: "login",
            id: e.id,
            label: e.label,
            site: e.site ?? "",
            username: e.username ?? "",
            password: "",
            totp: "",
            hadTotp: !!e.totp,
          }
        : { kind: "card", id: e.id, label: e.label, name: "", number: "", exp: e.exp ?? "", cvc: "", zip: "" },
    );
  };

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
      <p className="mt-1 mb-4 max-w-[620px] text-[12.5px] text-mute">
        {inServer()
          ? "Encrypted in your account's vault on your Kestrel server, which holds the key."
          : "Encrypted in your computer's keychain."}{" "}
        Agents and web pages never see them. The Browser types a login only on its own site, and a card only when you say yes.
      </p>

      {!hasHost() ? (
        <p className="text-[12.5px] text-faint">Open Kestrel on your server or the desktop app to save passwords and cards.</p>
      ) : (
        <>
          {!draft && (
            <div className="mb-4 flex flex-wrap items-center gap-2">
              <button className="k-btn k-btn-accent" onClick={() => setDraft(NEW_LOGIN)}>
                <KeyRound className="size-3.5" /> Add a login
              </button>
              <button className="k-btn" onClick={() => setDraft(NEW_CARD)}>
                <CreditCard className="size-3.5" /> Add a card
              </button>
              <button
                className="k-btn"
                onClick={() => file.current?.click()}
                title="Chrome, Edge, 1Password, Bitwarden or Firefox CSV export"
              >
                <Upload className="size-3.5" /> Import…
              </button>
              <input
                ref={file}
                type="file"
                accept=".csv,text/csv"
                className="hidden"
                aria-label="Password export (CSV)"
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  e.target.value = "";
                  if (f) void importFile(f);
                }}
              />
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
                  <div>
                    <span className="k-label mb-1 block">{draft.id ? "New password (leave empty to keep it)" : "Password"}</span>
                    <div className="flex gap-2">
                      <input
                        className="k-input min-w-0 flex-1 font-mono"
                        type={showDraftPassword ? "text" : "password"}
                        value={draft.password}
                        onChange={(e) => set("password", e.target.value)}
                        autoComplete="new-password"
                        autoCapitalize="none"
                        autoCorrect="off"
                        spellCheck={false}
                        aria-label="Password"
                      />
                      <button
                        className="k-btn"
                        aria-label={showDraftPassword ? "Hide password" : "Show password"}
                        onClick={() => setShowDraftPassword((v) => !v)}
                      >
                        {showDraftPassword ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
                      </button>
                      <button
                        className="k-btn"
                        title="Make a strong password"
                        onClick={() =>
                          void wallet
                            .generate(20)
                            .then((p) => {
                              set("password", p);
                              setShowDraftPassword(true);
                            })
                            .catch((e) => setError(msg(e)))
                        }
                      >
                        <Wand2 className="size-3.5" /> Make one
                      </button>
                    </div>
                  </div>
                  {field(
                    "totp",
                    draft.hadTotp && !draft.removeTotp ? "Two-step key (saved; paste a new one to replace it)" : "Two-step key (optional)",
                    { placeholder: "The setup key or otpauth:// link the site shows" },
                  )}
                  {draft.hadTotp && (
                    <label className="flex items-center gap-2 text-[12px] text-mute">
                      <input
                        type="checkbox"
                        checked={!!draft.removeTotp}
                        onChange={(ev) => setDraft((d) => (d?.kind === "login" ? { ...d, removeTotp: ev.target.checked } : d))}
                      />
                      Remove the saved two-step key
                    </label>
                  )}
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

          {error && <div className="mb-4 max-w-[620px] rounded-[8px] bg-danger/15 px-3 py-2 text-[12px] text-ink">{error}</div>}
          {note && (
            <div role="status" className="mb-4 max-w-[620px] rounded-[8px] bg-accent/10 px-3 py-2 text-[12px] text-ink">
              {note}
            </div>
          )}

          {items.length > 0 && (breached > 0 || weak > 0 || reused > 0) && (
            <div className="mb-4 flex max-w-[620px] flex-wrap items-center gap-2 rounded-[10px] bg-accent/[0.08] px-3 py-2 text-[12px] text-ink">
              <ShieldAlert className="size-4 shrink-0 text-accent" aria-hidden />
              <span className="min-w-0 flex-1">
                {[
                  breached && `${breached} in a known data breach`,
                  weak && `${weak} weak`,
                  reused && `${reused} used on more than one site`,
                ]
                  .filter(Boolean)
                  .join(" · ")}
                . Change those first: open the site, change it there with Make one, then save it here.
              </span>
            </div>
          )}

          {items.length > 0 && (
            <div className="mb-3 flex max-w-[620px] flex-wrap items-center gap-2">
              <label className="relative min-w-[180px] flex-1">
                <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-faint" aria-hidden />
                <input
                  className="k-input w-full !pl-8"
                  placeholder="Search sites, usernames, cards"
                  aria-label="Search passwords and cards"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                />
              </label>
              {items.some((e) => e.kind === "login") && (
                <button className="k-btn !h-8 !px-2.5 !text-[12px]" disabled={checking} onClick={checkBreaches}>
                  {checking ? "Checking…" : "Check for breaches"}
                </button>
              )}
              {/* Filters only when there's something to filter: "Weak 0 · Reused 0" is noise. */}
              {(weak > 0 || reused > 0 || filter !== "all") && (
                <div className="flex gap-1" role="group" aria-label="Show">
                  {(["all", "weak", "reused"] as const).map((f) => (
                    <button
                      key={f}
                      aria-pressed={filter === f}
                      className={`k-btn !h-8 !px-2.5 !text-[12px] ${filter === f ? "!bg-white/[0.12] !text-ink" : ""}`}
                      onClick={() => setFilter(f)}
                    >
                      {f === "all" ? `All ${items.length}` : f === "weak" ? `Weak ${weak}` : `Reused ${reused}`}
                    </button>
                  ))}
                </div>
              )}
            </div>
          )}

          {items.length === 0 ? (
            <p className="text-[12.5px] text-faint">
              Nothing saved yet. Add a login, or import an export from Chrome, 1Password or Bitwarden.
            </p>
          ) : shown.length === 0 ? (
            <p className="text-[12.5px] text-faint">Nothing matches.</p>
          ) : (
            <ul className="max-w-[620px] space-y-1" aria-label="Saved passwords and cards">
              {shown.map((e) => (
                <Row
                  key={e.id}
                  e={e}
                  onEdit={() => edit(e)}
                  confirming={confirm === e.id}
                  onDelete={() =>
                    confirm === e.id
                      ? void wallet
                          .remove(e.id)
                          .then(load)
                          .catch((x) => setError(msg(x)))
                          .finally(() => setConfirm(null))
                      : setConfirm(e.id)
                  }
                />
              ))}
            </ul>
          )}
        </>
      )}
    </div>
  );
}

/** One saved item: what it is, its warnings, and Show / Copy for a login's password. */
function Row({ e, onEdit, onDelete, confirming }: { e: WalletEntry; onEdit: () => void; onDelete: () => void; confirming: boolean }) {
  const inBreach = useBreached().has(e.id);
  const [secret, setSecret] = useState<string | null>(null);
  const [asking, setAsking] = useState<"show" | "copy" | null>(null);
  const [account, setAccount] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  // A shown password hides itself again after 30 seconds.
  useEffect(() => {
    if (!secret) return;
    const t = window.setTimeout(() => setSecret(null), 30_000);
    return () => window.clearTimeout(t);
  }, [secret]);

  const copy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      setSecret(text);
      setErr("Couldn't copy here: it's shown instead.");
    }
  };

  const get = async (want: "show" | "copy", pass?: string) => {
    setErr(null);
    if (inServer() && !pass) return setAsking(want);
    try {
      const p = await wallet.reveal(e.id, pass);
      setAsking(null);
      setAccount("");
      if (want === "show") setSecret(p);
      else await copy(p);
    } catch (x) {
      setErr(msg(x));
    }
  };

  return (
    <li className="group rounded-[10px] px-3 py-2 hover:bg-white/[0.035]">
      <div className="flex items-center gap-3">
        <div className="grid size-8 shrink-0 place-items-center rounded-[8px] bg-accent/10 text-accent">
          {e.kind === "card" ? <CreditCard className="size-4" /> : <KeyRound className="size-4" />}
        </div>
        <button className="min-w-0 flex-1 text-left" onClick={onEdit} aria-label={`Edit ${e.label}`}>
          <div className="flex items-center gap-2 text-[13px] text-ink">
            <span className="truncate">{e.label}</span>
            {inBreach && <span className="rounded-[5px] bg-danger/15 px-1.5 py-px text-[10.5px] text-danger">In a data breach</span>}
            {isWeak(e) && <span className="rounded-[5px] bg-danger/15 px-1.5 py-px text-[10.5px] text-danger">Weak</span>}
            {isReused(e) && (
              <span className="rounded-[5px] bg-accent/15 px-1.5 py-px text-[10.5px] text-accent">
                Also used on {e.reused} other site{e.reused === 1 ? "" : "s"}
              </span>
            )}
          </div>
          <div className="truncate font-mono text-[11px] text-faint">
            {e.kind === "card"
              ? `${e.brand ?? "Card"} •••• ${e.last4 ?? ""} · ${e.exp ?? ""}`
              : `${e.username ?? "no username"} · ${(e.site ?? "").replace(/^https:\/\//, "")}`}
            {" · "}
            {relativeTime(e.updatedAt)}
          </div>
        </button>
        {e.kind === "login" && (
          <>
            <button
              className="k-btn !h-7 !px-2"
              aria-label={secret ? `Hide ${e.label} password` : `Show ${e.label} password`}
              onClick={() => (secret ? setSecret(null) : void get("show"))}
            >
              {secret ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
            </button>
            <button
              className="k-btn !h-7 !px-2"
              aria-label={`Copy ${e.label} password`}
              onClick={() => (secret ? void copy(secret) : void get("copy"))}
            >
              {copied ? <Check className="size-3.5 text-accent" /> : <Copy className="size-3.5" />}
            </button>
          </>
        )}
        <button
          className={`k-btn !h-7 !px-2 ${confirming ? "!text-danger" : ""}`}
          aria-label={confirming ? `Really delete ${e.label}` : `Delete ${e.label}`}
          onClick={onDelete}
        >
          {confirming ? "Delete" : <Trash2 className="size-3.5" />}
        </button>
      </div>
      {e.kind === "login" && e.totp && <TwoStepCode id={e.id} label={e.label} />}
      {secret && (
        <div
          className="mt-2 ml-11 rounded-[8px] bg-black/30 px-3 py-2 font-mono text-[13px] break-all text-ink select-all"
          aria-label="Password"
        >
          {secret}
        </div>
      )}
      {asking && (
        <form
          className="mt-2 ml-11 flex flex-wrap items-center gap-2"
          onSubmit={(ev) => {
            ev.preventDefault();
            void get(asking, account);
          }}
        >
          <input
            type="password"
            autoFocus
            className="k-input max-w-[220px]"
            placeholder="Your Kestrel password"
            aria-label="Your Kestrel password"
            autoComplete="current-password"
            value={account}
            onChange={(ev) => setAccount(ev.target.value)}
          />
          <button className="k-btn k-btn-accent !h-8" disabled={!account}>
            {asking === "show" ? "Show" : "Copy"}
          </button>
          <button type="button" className="k-btn !h-8" onClick={() => setAsking(null)}>
            Cancel
          </button>
        </form>
      )}
      {err && <div className="mt-1 ml-11 text-[11.5px] text-danger">{err}</div>}
    </li>
  );
}

/** A login's current two-step code, like an authenticator app: refreshes as it runs out. */
function TwoStepCode({ id, label }: { id: string; label: string }) {
  const [now, setNow] = useState<{ code: string; until: number } | null>(null);
  const [left, setLeft] = useState(0);
  const [err, setErr] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    let live = true;
    let timer = 0;
    const fetchCode = () =>
      void wallet
        .code(id)
        .then((c) => {
          if (!live) return;
          setErr(null);
          setNow({ code: c.code, until: Date.now() + c.secondsLeft * 1000 });
          timer = window.setTimeout(fetchCode, c.secondsLeft * 1000 + 250);
        })
        .catch((x) => live && setErr(msg(x)));
    fetchCode();
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [id]);

  useEffect(() => {
    if (!now) return;
    const tick = () => setLeft(Math.max(0, Math.ceil((now.until - Date.now()) / 1000)));
    tick();
    const t = window.setInterval(tick, 1000);
    return () => window.clearInterval(t);
  }, [now]);

  if (err) return <div className="mt-1 ml-11 text-[11.5px] text-danger">{err}</div>;
  if (!now) return null;
  const shown = now.code.length === 6 ? `${now.code.slice(0, 3)} ${now.code.slice(3)}` : now.code;
  return (
    <div className="mt-1.5 ml-11 flex items-center gap-2 text-[12px] text-mute">
      <span className="k-label">Two-step code</span>
      <span className="font-mono text-[14px] tracking-[0.08em] text-ink" aria-label={`${label} two-step code`}>
        {shown}
      </span>
      <span className={`font-mono text-[11px] ${left <= 5 ? "text-danger" : "text-faint"}`}>{left}s</span>
      <button
        className="k-btn !h-6 !px-1.5"
        aria-label={`Copy ${label} two-step code`}
        onClick={() =>
          void navigator.clipboard
            .writeText(now.code)
            .then(() => {
              setCopied(true);
              window.setTimeout(() => setCopied(false), 1500);
            })
            .catch(() => {})
        }
      >
        {copied ? <Check className="size-3 text-accent" /> : <Copy className="size-3" />}
      </button>
    </div>
  );
}

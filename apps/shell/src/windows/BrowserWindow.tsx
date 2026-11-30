import { useEffect, useState } from "react";
import { ArrowRight, CreditCard, Globe, KeyRound, LoaderCircle, X } from "lucide-react";
import type { WalletEntry } from "@kestrel/protocols";
import type { AppProps } from "../apps/types";
import { ghost, hasHost, inServer, wallet } from "../lib/host";
import { useActiveRealm } from "../stores/realmStore";
import { RemoteBrowser } from "./RemoteBrowser";

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** "kestrel.sh" → https://kestrel.sh, "best tacos austin" → a search. */
export function toUrl(input: string): string {
  const t = input.trim();
  if (/^https?:\/\//i.test(t)) return t;
  if (/^[^\s]+\.[a-z]{2,}(\/\S*)?$/i.test(t) || /^localhost(:\d+)?(\/\S*)?$/i.test(t)) {
    return `${/^localhost/i.test(t) ? "http" : "https"}://${t}`;
  }
  return `https://duckduckgo.com/?q=${encodeURIComponent(t)}`;
}

/**
 * The Browser app. On a Kestrel server it's a real Chromium running on the server, shown
 * live (works from an iPad or phone); on the desktop it opens a real browser window.
 * Every realm has its own profile, so the logins you make here are the ones that realm's
 * agents and background tabs use.
 */
export function BrowserWindow(_: AppProps) {
  const realm = useActiveRealm();
  const [available, setAvailable] = useState<boolean | null>(null);
  const [open, setOpen] = useState(false);
  const [address, setAddress] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [fills, setFills] = useState<WalletEntry[]>([]);
  const [note, setNote] = useState<string | null>(null);

  // Saved logins for the page on screen (and cards on https pages), refreshed as you browse.
  useEffect(() => {
    if (!open) return setFills([]);
    let live = true;
    const tick = () =>
      void wallet
        .forPage(realm.id)
        .then((f) => live && setFills(f))
        .catch(() => live && setFills([]));
    tick();
    const t = window.setInterval(tick, 3000);
    return () => {
      live = false;
      window.clearInterval(t);
    };
  }, [open, realm.id]);

  const fill = async (e: WalletEntry) => {
    setError(null);
    setNote(null);
    try {
      setNote(await wallet.fill(realm.id, e.id));
    } catch (x) {
      setError(msg(x));
    }
  };

  useEffect(() => {
    if (!hasHost()) return setAvailable(false);
    let live = true;
    void ghost
      .status()
      .then((s) => live && setAvailable(!!s.browser))
      .catch(() => live && setAvailable(false));
    // Already open for this realm (from background tab Studio or an earlier visit)? Pick it up.
    if (inServer()) {
      void ghost
        .remoteFrame(realm.id)
        .then(() => live && setOpen(true))
        .catch(() => {});
    }
    return () => {
      live = false;
    };
  }, [realm.id]);

  const go = async (input: string) => {
    if (!input.trim()) return;
    const url = toUrl(input);
    setBusy(true);
    setError(null);
    try {
      if (open) await ghost.remoteInput(realm.id, { kind: "navigate", url });
      else {
        await ghost.openWindow(realm.id, url, false);
        setOpen(true);
      }
    } catch (e) {
      const m = msg(e);
      // The window was closed elsewhere: open a fresh one.
      if (open && /No sign-in or recording window/i.test(m)) {
        try {
          await ghost.openWindow(realm.id, url, false);
        } catch (e2) {
          setError(msg(e2));
        }
      } else setError(m);
    } finally {
      setBusy(false);
    }
  };

  const close = async () => {
    try {
      await ghost.closeWindow(realm.id);
    } catch {
      /* already closed */
    }
    setOpen(false);
  };

  if (available === false) {
    return (
      <div className="grid h-full place-items-center p-8 text-center" data-testid="browser-app">
        <div className="max-w-[380px]">
          <Globe className="mx-auto mb-3 size-7 text-faint" />
          <div className="text-[14px] font-medium text-ink">No browser on this machine yet</div>
          <p className="mt-1.5 text-[12.5px] text-mute">
            {!hasHost()
              ? "This preview has no Kestrel behind it. Open Kestrel on your server or desktop app to browse."
              : inServer()
                ? "The Browser is for this server's owner and needs Chromium on the server. Kestrel installs it when the server starts."
                : "Install Chrome, Edge, Chromium or Brave, then reopen the Browser."}
          </p>
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-3" data-testid="browser-app">
      <form
        className="flex items-center gap-1.5"
        onSubmit={(e) => {
          e.preventDefault();
          void go(address);
        }}
      >
        <input
          className="k-input !h-9 flex-1 font-mono !text-[12.5px]"
          value={address}
          onChange={(e) => setAddress(e.target.value)}
          placeholder="Search or type an address"
          aria-label="Address"
          autoCapitalize="none"
          autoCorrect="off"
          spellCheck={false}
          inputMode="url"
        />
        <button type="submit" className="k-btn k-btn-accent !h-9" disabled={busy || !address.trim()} aria-label="Go">
          {busy ? <LoaderCircle className="size-4 animate-spin" /> : <ArrowRight className="size-4" />}
        </button>
        {open && inServer() && (
          <button type="button" className="k-btn !h-9 !px-2.5" aria-label="Close page" onClick={() => void close()}>
            <X className="size-4" />
          </button>
        )}
      </form>
      {open && fills.length > 0 && (
        <div className="flex flex-wrap items-center gap-1.5" aria-label="Fill from Passwords & cards">
          {fills.map((f) => (
            <button key={f.id} className="k-btn !h-7 !text-[11.5px]" onClick={() => void fill(f)}>
              {f.kind === "card" ? <CreditCard className="size-3.5" /> : <KeyRound className="size-3.5" />}
              Fill {f.kind === "card" ? `${f.brand ?? "card"} ${f.last4 ?? ""}` : f.username || f.label}
            </button>
          ))}
        </div>
      )}
      {note && <div className="rounded-[8px] bg-accent/10 px-3 py-2 text-[12px] text-ink">{note}</div>}
      {error && <div className="rounded-[8px] bg-danger/15 px-3 py-2 text-[12px] text-ink">{error}</div>}
      {open && inServer() ? (
        <RemoteBrowser realmId={realm.id} />
      ) : open ? (
        <div className="grid flex-1 place-items-center text-center text-[12.5px] text-mute">
          The page is open in its own browser window. Type a new address above to go somewhere else.
        </div>
      ) : (
        <div className="grid flex-1 place-items-center text-center">
          <div className="max-w-[420px] text-[12.5px] text-mute">
            {available === null ? (
              <LoaderCircle className="mx-auto size-5 animate-spin text-faint" />
            ) : (
              <>
                A real browser with its own profile for <span className="text-ink">{realm.name}</span>. Sign in to your sites here once —
                your agents and background tabs in this realm use the same sessions.
              </>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

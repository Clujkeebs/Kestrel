import { useEffect, useState } from "react";

/** Kestrel's "open this in the Browser" requests already carried out (each runs once). */
const handledGotos = new Set<string>();
import { ArrowRight, CreditCard, Globe, KeyRound, LoaderCircle, ShieldCheck, X } from "lucide-react";
import type { WalletEntry } from "@kestrel/protocols";
import type { AppProps } from "../apps/types";
import { ghost, hasHost, inServer, wallet } from "../lib/host";
import { useActiveRealm } from "../stores/realmStore";
import { RemoteBrowser } from "./RemoteBrowser";
import { SavePasswordBar } from "./SavePasswordBar";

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
export function BrowserWindow({ props }: AppProps) {
  const realm = useActiveRealm();
  const [available, setAvailable] = useState<boolean | null>(null);
  const [open, setOpen] = useState(false);
  const [address, setAddress] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [fills, setFills] = useState<WalletEntry[]>([]);
  const [note, setNote] = useState<string | null>(null);
  // The page's own address; the field shows it except while you're typing a new one.
  const [pageUrl, setPageUrl] = useState("");
  const [editing, setEditing] = useState(false);
  // The address asked for last, until the page on screen is that site: a site that never
  // answers gets an honest line instead of the old page sitting there.
  const [asked, setAsked] = useState<{ host: string; at: number } | null>(null);
  useEffect(() => {
    if (!asked) return;
    const host = (u: string) => {
      try {
        return new URL(u).hostname.replace(/^www\./, "");
      } catch {
        return "";
      }
    };
    // The page came (a redirect to forecast.weather.gov counts for weather.gov): the "hasn't
    // answered" line goes with it.
    const on = pageUrl ? host(pageUrl) : "";
    if (on && (on === asked.host || on.endsWith(`.${asked.host}`) || asked.host.endsWith(`.${on}`))) {
      setNote((n) => (n?.includes("hasn't answered yet") ? null : n));
      return setAsked(null);
    }
    const t = window.setTimeout(
      () =>
        setNote(
          `${asked.host} hasn't answered yet. Some sites are slow or turn away servers; try again, or ask Kestrel to look it up for you.`,
        ),
      Math.max(0, asked.at + 15_000 - Date.now()),
    );
    return () => window.clearTimeout(t);
  }, [asked, pageUrl]);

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

  const fillCode = async (e: WalletEntry) => {
    setError(null);
    setNote(null);
    try {
      setNote(await wallet.fillCode(realm.id, e.id));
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
    try {
      setAsked({ host: new URL(url).hostname.replace(/^www\./, ""), at: Date.now() });
      setNote(null);
    } catch {
      setAsked(null);
    }
    setBusy(true);
    setError(null);
    setEditing(false);
    try {
      if (open) await ghost.remoteInput(realm.id, { kind: "navigate", url });
      else {
        await ghost.openWindow(realm.id, url, false);
        setOpen(true);
      }
    } catch (e) {
      const m = msg(e);
      // The window was closed elsewhere: open a fresh one.
      // Typed again while the first page was still opening: the window is there, so go.
      if (!open && /already open/i.test(m)) {
        try {
          await ghost.remoteInput(realm.id, { kind: "navigate", url });
          setOpen(true);
        } catch (e2) {
          setError(msg(e2));
        }
      } else if (open && /No sign-in or recording window/i.test(m)) {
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

  // Kestrel brought the Browser up at an address ("open Depop in the Browser"): go there.
  const goto = typeof props.goto === "string" ? props.goto : "";
  const gotoAt = props.gotoAt;
  useEffect(() => {
    if (!goto || available === false) return;
    // A window drawn again keeps its props: the same request must not take them back to it
    // after they've typed another address (review 115: poshmark.com snapped back to Depop).
    const ask = `${goto}@${gotoAt ?? ""}`;
    if (handledGotos.has(ask)) return;
    handledGotos.add(ask);
    setAddress(goto);
    void go(goto);
    // Each request once: `gotoAt` changes when Kestrel asks again for the same address.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [goto, gotoAt]);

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
                ? "This server doesn't run a browser for your account right now. Kestrel's agents can still look things up for you with web search."
                : "Install Chrome, Edge, Chromium or Brave, then reopen the Browser."}
          </p>
        </div>
      </div>
    );
  }

  const remote = open && inServer();
  const addressForm = (
    <form
      className={`flex min-w-0 items-center gap-1.5 ${remote ? "flex-1" : "shrink-0"}`}
      onSubmit={(e) => {
        e.preventDefault();
        (e.currentTarget.elements.namedItem("address") as HTMLInputElement | null)?.blur();
        void go(address);
      }}
    >
      <input
        name="address"
        className={`k-input min-w-0 flex-1 !text-[13px] ${remote ? "!h-8 [@media(pointer:coarse)]:!h-10" : "!h-9"}`}
        value={editing || !remote ? address : pageUrl || address}
        onChange={(e) => setAddress(e.target.value)}
        onFocus={(e) => {
          const shown = remote && pageUrl ? pageUrl : address;
          if (remote && pageUrl) setAddress(pageUrl);
          setEditing(true);
          const el = e.currentTarget;
          // Select the address to replace it, unless they've already started typing: a fast
          // first keystroke would otherwise be selected and lost ("nstagram.com").
          requestAnimationFrame(() => {
            if (el.value === shown) el.select();
          });
        }}
        onBlur={() => setEditing(false)}
        placeholder="Search or type an address"
        aria-label="Address"
        autoCapitalize="none"
        autoCorrect="off"
        spellCheck={false}
        inputMode="url"
      />
      {(!remote || busy || (editing && address.trim() !== "" && address !== pageUrl)) && (
        <button
          type="submit"
          className={`k-btn k-btn-accent ${remote ? "!h-8" : "!h-9"}`}
          // Never disabled while a page loads: a disabled submit button makes the browser
          // ignore Enter, so an address typed during a slow load was silently dropped.
          disabled={!address.trim()}
          aria-label="Go"
          onMouseDown={(e) => e.preventDefault()}
        >
          {busy ? <LoaderCircle className="size-4 animate-spin" /> : <ArrowRight className="size-4" />}
        </button>
      )}
      {remote && (
        <button
          type="button"
          className="grid size-8 shrink-0 place-items-center rounded-[7px] text-mute hover:bg-white/[0.07] hover:text-ink max-sm:hidden [@media(pointer:coarse)]:size-10"
          aria-label="Close page"
          title="Close page"
          onClick={() => void close()}
        >
          <X className="size-4" />
        </button>
      )}
    </form>
  );

  return (
    <div className={`flex h-full min-h-0 flex-col ${remote ? "" : "gap-2 p-3"}`} data-testid="browser-app">
      {!remote && addressForm}
      {open && fills.length > 0 && (
        <div
          className={`flex flex-wrap items-center gap-1.5 ${remote ? "order-1 px-2 py-1.5" : ""}`}
          aria-label="Fill from Passwords & cards"
        >
          {fills.map((f) => (
            <button key={f.id} className="k-btn !h-7 !text-[11.5px]" onClick={() => void fill(f)}>
              {f.kind === "card" ? <CreditCard className="size-3.5" /> : <KeyRound className="size-3.5" />}
              Fill {f.kind === "card" ? `${f.brand ?? "card"} ${f.last4 ?? ""}` : f.username || f.label}
            </button>
          ))}
          {fills
            .filter((f) => f.kind === "login" && f.totp)
            .map((f) => (
              <button key={`code-${f.id}`} className="k-btn !h-7 !text-[11.5px]" onClick={() => void fillCode(f)}>
                <ShieldCheck className="size-3.5" />
                Fill code{fills.filter((x) => x.totp).length > 1 ? ` (${f.username || f.label})` : ""}
              </button>
            ))}
        </div>
      )}
      <SavePasswordBar realmId={realm.id} remote={remote} onDone={setNote} />
      {note && <div className={`bg-accent/10 px-3 py-2 text-[12px] text-ink ${remote ? "order-1" : "rounded-[8px]"}`}>{note}</div>}
      {error && <div className={`bg-danger/15 px-3 py-2 text-[12px] text-ink ${remote ? "order-1" : "rounded-[8px]"}`}>{error}</div>}
      {remote ? (
        <RemoteBrowser realmId={realm.id} addressBar={addressForm} onUrl={setPageUrl} />
      ) : open ? (
        <div className="grid flex-1 place-items-center text-center text-[12.5px] text-mute">
          The page is open in its own browser window. Type a new address above to go somewhere else.
        </div>
      ) : (
        <div className="grid flex-1 place-items-center overflow-y-auto p-4 text-center">
          <div className="max-w-[520px] text-[12.5px] text-mute">
            {available === null ? (
              <LoaderCircle className="mx-auto size-5 animate-spin text-faint" />
            ) : (
              <>
                <SavedSites onOpen={(site) => void go(site)} />A real browser with its own profile for{" "}
                <span className="text-ink">{realm.name}</span>. Sign in to your sites here once — your agents and background tabs in this
                realm use the same sessions.
              </>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

/** The start page: one tile per site they keep a login for, so the usual places are one tap. */
function SavedSites({ onOpen }: { onOpen: (site: string) => void }) {
  const [sites, setSites] = useState<{ site: string; host: string; username?: string }[]>([]);
  useEffect(() => {
    let live = true;
    void wallet
      .list()
      .then((all) => {
        const seen = new Set<string>();
        const out: { site: string; host: string; username?: string }[] = [];
        for (const e of all) {
          if (e.kind !== "login" || !e.site) continue;
          let host = e.site;
          try {
            host = new URL(e.site.includes("://") ? e.site : `https://${e.site}`).hostname.replace(/^www\./, "");
          } catch {
            /* keep what they saved */
          }
          if (seen.has(host)) continue;
          seen.add(host);
          out.push({ site: e.site, host, username: e.username });
        }
        if (live) setSites(out.slice(0, 12));
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);
  if (sites.length === 0) return null;
  return (
    <div className="mb-6 text-left">
      <h3 className="mb-2 font-mono text-[10.5px] tracking-[0.12em] text-faint uppercase">Your sites</h3>
      <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
        {sites.map((s) => (
          <button
            key={s.host}
            type="button"
            onClick={() => onOpen(s.site)}
            className="flex min-w-0 items-center gap-2.5 rounded-[10px] border border-line bg-white/[0.03] px-3 py-2.5 text-left hover:bg-white/[0.07]"
          >
            <span className="grid size-7 shrink-0 place-items-center rounded-[7px] bg-accent/15 text-[12px] font-semibold text-accent uppercase">
              {s.host.charAt(0)}
            </span>
            <span className="min-w-0">
              <span className="block truncate text-[12.5px] text-ink">{s.host}</span>
              {s.username && <span className="block truncate text-[11px] text-faint">{s.username}</span>}
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}

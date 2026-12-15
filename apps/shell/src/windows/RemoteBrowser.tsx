import { useEffect, useRef, useState, type PointerEvent as RPointerEvent, type ReactNode } from "react";
import { ArrowLeft, ArrowRight, Keyboard, LoaderCircle, RotateCw, ExternalLink } from "lucide-react";
import type { GhostRemoteInput } from "@kestrel/protocols";
import { ghost } from "../lib/host";

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

type Key = Extract<GhostRemoteInput, { kind: "key" }>["key"];
const KEYS: Record<string, Key> = {
  Enter: "Enter",
  Tab: "Tab",
  Escape: "Escape",
  Backspace: "Backspace",
  Delete: "Delete",
  ArrowDown: "ArrowDown",
  ArrowUp: "ArrowUp",
  ArrowLeft: "ArrowLeft",
  ArrowRight: "ArrowRight",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
};

/** Windows' content zoom (Settings → text size; 1.14 on touch): layout px → on-screen px. */
const contentZoom = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--k-content-zoom")) || 1;

const TOOL =
  "grid size-8 shrink-0 place-items-center rounded-[7px] text-mute transition-colors hover:bg-white/[0.07] hover:text-ink disabled:opacity-30 [@media(pointer:coarse)]:size-10";

interface Live {
  frame: string;
  url: string;
  title?: string;
  width: number;
  height: number;
}

/**
 * The Browser when Chromium runs on the Kestrel server: a live picture of the page (Chrome's
 * screencast, pushed as it changes) that you use directly — tap to click, drag to scroll, and
 * type with the keyboard straight into the page. Logins stay in this realm's profile.
 */
/** Bot checks and block pages, by their title (a 429 "Too many requests" too: review 120). */
const BOT_WALL =
  /just a moment|security verification|attention required|access denied|are you a robot|verify you are human|unusual traffic|you have been blocked|captcha|too many requests|wikimedia error|forbidden|^sorry\.?$|error 403|error 429|rate limit/i;

export function RemoteBrowser({
  realmId,
  addressBar,
  onUrl,
}: {
  realmId: string;
  /** The window's one address field, shown between Reload and the keyboard button. */
  addressBar?: ReactNode;
  /** The page's address as it changes (links, redirects, Back). */
  onUrl?: (url: string) => void;
}) {
  const [url, setUrl] = useState("");
  const [wall, setWall] = useState(false);
  const [has, setHas] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [keyboard, setKeyboard] = useState(false);
  const img = useRef<HTMLImageElement>(null);
  const size = useRef({ width: 1280, height: 800 });
  const keys = useRef<HTMLInputElement>(null);
  const queue = useRef<Promise<void>>(Promise.resolve());
  const onUrlRef = useRef(onUrl);
  onUrlRef.current = onUrl;
  // A fresh picture on demand: after a swipe ends, the last pushed frame can be from mid-scroll,
  // and a tap on it lands somewhere else (review 119).
  const refreshRef = useRef<() => void>(() => {});
  const settle = useRef(0);

  // Live frames: the server pushes one whenever the page changes. Falls back to snapshots.
  useEffect(() => {
    let alive = true;
    let poll = 0;
    let refit = 0;
    const show = (f: Live) => {
      size.current = { width: f.width || size.current.width, height: f.height || size.current.height };
      // A page laid out at another width than this window (a new tab, a site that opened its
      // own window) comes out small and soft: size it to the window again, at this screen's
      // sharpness.
      const zoom = contentZoom();
      const w = Math.round((wrap.current?.offsetWidth ?? 0) * zoom);
      if (f.width && w >= 200 && Math.abs(f.width - w) > 16 && Date.now() - refit > 3000) {
        refit = Date.now();
        const h = Math.round((wrap.current?.offsetHeight ?? 0) * zoom);
        if (h >= 150) send({ kind: "resize", width: w, height: h, scale: Math.min(2, window.devicePixelRatio || 1) });
      }
      if (img.current) img.current.src = `data:image/jpeg;base64,${f.frame}`;
      setHas(true);
      setUrl(f.url);
      setWall(BOT_WALL.test(f.title ?? ""));
      onUrlRef.current?.(f.url);
    };
    let polling = false;
    let retry = 0;
    const snapshots = () => {
      if (polling) return;
      polling = true;
      const tick = async () => {
        if (!alive || !polling) return;
        try {
          show(await ghost.remoteFrame(realmId));
          setError(null);
        } catch (e) {
          setError(msg(e));
        }
        poll = window.setTimeout(() => void tick(), 700);
      };
      void tick();
    };
    refreshRef.current = () =>
      void ghost
        .remoteFrame(realmId)
        .then((f) => alive && show(f))
        .catch(() => {});
    // One picture straight away: a page that isn't changing sends no live frames.
    void ghost
      .remoteFrame(realmId)
      .then((f) => alive && show(f))
      .catch(() => {});
    let failures = 0;
    let es: EventSource | null = null;
    const connect = () => {
      es = new EventSource(`/v1/browser/live?realm=${encodeURIComponent(realmId)}`, { withCredentials: true });
      es.addEventListener("frame", (e) => {
        failures = 0;
        setError(null);
        // Live again: stop the pictures.
        polling = false;
        window.clearTimeout(poll);
        try {
          show(JSON.parse((e as MessageEvent).data) as Live);
        } catch {
          /* a broken frame: the next one replaces it */
        }
      });
      es.addEventListener("closed", () => {
        // The window closed, or another screen took the live view over: keep showing the page
        // with pictures (they say so if it's really gone).
        es?.close();
        es = null;
        if (alive) snapshots();
      });
      es.onerror = () => {
        failures += 1;
        // A refused stream (403/404) closes for good: switch to pictures at once, not after
        // three tries that never come.
        if (failures >= 3 || es?.readyState === EventSource.CLOSED) {
          es?.close();
          es = null;
          if (!alive) return;
          snapshots();
          // Try the live view again in a while (it locked out for good before: audit).
          window.clearTimeout(retry);
          retry = window.setTimeout(() => {
            failures = 0;
            if (alive && !es) connect();
          }, 8000);
        }
      };
    };
    connect();
    return () => {
      alive = false;
      es?.close();
      window.clearTimeout(poll);
      window.clearTimeout(retry);
    };
  }, [realmId]);

  // Inputs go out one at a time, in order (typing fast must not reorder letters). While one is
  // on its way, the next letters and wheel turns gather into one request: typing at speed sent a
  // request per key and fell seconds behind (audit: "kestrel os r" of "kestrel os review").
  const waiting = useRef<GhostRemoteInput[]>([]);
  const pumping = useRef(false);
  const send = (input: GhostRemoteInput) => {
    const w = waiting.current;
    const last = w[w.length - 1];
    if (last?.kind === "type" && input.kind === "type" && last.text.length < 1500) {
      w[w.length - 1] = { kind: "type", text: last.text + input.text };
    } else if (last?.kind === "scroll" && input.kind === "scroll") {
      w[w.length - 1] = { kind: "scroll", dy: Math.max(-4000, Math.min(4000, last.dy + input.dy)) };
    } else {
      w.push(input);
    }
    if (pumping.current) return;
    pumping.current = true;
    queue.current = (async () => {
      for (let next = w.shift(); next; next = w.shift()) {
        try {
          await ghost.remoteInput(realmId, next);
          setError(null);
        } catch (e) {
          setError(msg(e));
        }
      }
      pumping.current = false;
    })();
  };

  // Once scrolling stops (inputs sent, the page's own smooth scroll done), take a new picture.
  const settled = () => {
    window.clearTimeout(settle.current);
    settle.current = window.setTimeout(() => void queue.current.then(() => refreshRef.current()), 350);
  };

  // Tap = click; drag = scroll (finger up moves the page down, like any touch screen).
  const drag = useRef<{ x: number; y: number; last: number; moved: boolean; pending: number; raf: number | null } | null>(null);
  const toPage = (cx: number, cy: number) => {
    const el = img.current;
    if (!el) return null;
    const r = el.getBoundingClientRect();
    if (cx < r.left || cy < r.top || cx > r.right || cy > r.bottom) return null;
    return { x: ((cx - r.left) / r.width) * size.current.width, y: ((cy - r.top) / r.height) * size.current.height };
  };
  const down = (e: RPointerEvent<HTMLDivElement>) => {
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { x: e.clientX, y: e.clientY, last: e.clientY, moved: false, pending: 0, raf: null };
  };
  const move = (e: RPointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d) return;
    if (!d.moved && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 8) return;
    d.moved = true;
    const scale = img.current ? size.current.height / img.current.getBoundingClientRect().height : 1;
    d.pending += (d.last - e.clientY) * scale;
    d.last = e.clientY;
    if (d.raf === null) {
      d.raf = requestAnimationFrame(() => {
        d.raf = null;
        if (Math.abs(d.pending) >= 1) send({ kind: "scroll", dy: Math.round(d.pending) });
        d.pending = 0;
      });
    }
  };
  const up = (e: RPointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    drag.current = null;
    if (d?.moved) settled();
    if (!d || d.moved) return;
    const p = toPage(e.clientX, e.clientY);
    if (!p) return;
    send({ kind: "click", ...p });
    // Keep the keyboard on the page after a tap (on a field, typing just works).
    if (keyboard) keys.current?.focus({ preventScroll: true });
    else wrap.current?.focus({ preventScroll: true });
  };
  const wrap = useRef<HTMLDivElement>(null);

  // Size the page to this window, so it fills it (and gets a site's phone layout on a phone)
  // instead of a 1280×800 picture with bands around it. Settles for a moment after resizes.
  useEffect(() => {
    const el = wrap.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    let t = 0;
    let sent = { width: 0, height: 0 };
    const fit = () => {
      // Layout size, not the on-screen box: the window's opening animation scales it. Times
      // the windows' content zoom (Settings → text size, 1.14 on touch), or the picture was
      // drawn small and stretched — soft text (audit).
      const zoom = contentZoom();
      const width = Math.round(el.offsetWidth * zoom);
      const height = Math.round(el.offsetHeight * zoom);
      if (width < 200 || height < 150) return;
      if (Math.abs(width - sent.width) < 8 && Math.abs(height - sent.height) < 8) return;
      sent = { width, height };
      send({ kind: "resize", width, height, scale: Math.min(2, window.devicePixelRatio || 1) });
    };
    const ro = new ResizeObserver(() => {
      window.clearTimeout(t);
      t = window.setTimeout(fit, 250);
    });
    ro.observe(el);
    return () => {
      ro.disconnect();
      window.clearTimeout(t);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [realmId]);

  // A hardware keyboard (or the iPad's, via the hidden field) types straight into the page.
  const onKey = (e: React.KeyboardEvent) => {
    if (e.altKey) return;
    if (e.metaKey || e.ctrlKey) {
      // Shortcuts in the page's field. Paste arrives as a paste event (below); everything else
      // stays with Kestrel.
      const c = e.key.toLowerCase();
      const k: Key | null = c === "a" ? "SelectAll" : c === "z" ? (e.shiftKey ? "Redo" : "Undo") : c === "y" ? "Redo" : null;
      if (k) {
        e.preventDefault();
        send({ kind: "key", key: k });
      } else if (c === "v" && e.target === wrap.current) {
        // Safari sends paste only to a text field: let the hidden one take it.
        keys.current?.focus({ preventScroll: true });
      }
      return;
    }
    const k = KEYS[e.key];
    if (k) {
      e.preventDefault();
      send({ kind: "key", key: k });
    } else if (e.key.length === 1 && e.target === wrap.current) {
      e.preventDefault();
      send({ kind: "type", text: e.key });
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col" data-testid="remote-browser">
      <div className="flex h-11 shrink-0 items-center gap-1 border-b border-white/[0.06] px-2 text-[11.5px]">
        <button className={TOOL} aria-label="Back" title="Back" onClick={() => send({ kind: "back" })}>
          <ArrowLeft className="size-4" />
        </button>
        <button className={TOOL} aria-label="Forward" title="Forward" onClick={() => send({ kind: "forward" })}>
          <ArrowRight className="size-4" />
        </button>
        <button className={TOOL} aria-label="Reload" title="Reload" onClick={() => url && send({ kind: "navigate", url })} disabled={!url}>
          <RotateCw className="size-4" />
        </button>
        {addressBar ?? <span className="min-w-0 flex-1 truncate text-mute">{url || "Opening…"}</span>}
        {/* A site that blocks the server opens fine from their own device and connection. */}
        <button
          className={TOOL}
          aria-label="Open on this device"
          title="Open on this device (for sites that block the server)"
          disabled={!url || !/^https?:/.test(url)}
          onClick={() => window.open(url, "_blank", "noopener,noreferrer")}
        >
          <ExternalLink className="size-4" />
        </button>
        <button
          title="Keyboard"
          className={`${TOOL} [@media(pointer:fine)]:hidden ${keyboard ? "!bg-accent/20 !text-ink" : ""}`}
          aria-label={keyboard ? "Hide keyboard" : "Keyboard"}
          aria-pressed={keyboard}
          onClick={() => {
            const on = !keyboard;
            setKeyboard(on);
            if (on) keys.current?.focus({ preventScroll: true });
            else keys.current?.blur();
          }}
        >
          <Keyboard className="size-4" />
        </button>
      </div>
      {wall && (
        <div role="status" className="flex flex-wrap items-center gap-2 bg-accent/10 px-3 py-2 text-[12px] text-ink">
          <span className="min-w-0 flex-1">
            This site is checking or refusing visits from servers. Tap its checkbox if one shows; if the page won't load, open it on this
            device.
          </span>
          <button className="k-btn !h-7 shrink-0 !text-[11.5px]" onClick={() => url && window.open(url, "_blank", "noopener")}>
            Open on this device
          </button>
        </div>
      )}
      <div
        ref={wrap}
        tabIndex={0}
        onKeyDown={onKey}
        onPaste={(e) => {
          // The hidden field's own paste arrives through its change event.
          if (e.target === keys.current) return;
          const t = e.clipboardData.getData("text/plain");
          if (t) {
            e.preventDefault();
            send({ kind: "type", text: t.slice(0, 2000) });
          }
        }}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onPointerCancel={() => (drag.current = null)}
        onWheel={(e) => {
          if (Math.abs(e.deltaY) > 2) {
            send({ kind: "scroll", dy: e.deltaY });
            settled();
          }
        }}
        title="Tap to click, drag to scroll. Passwords go straight to the site."
        className={`relative grid min-h-0 flex-1 touch-none place-items-center overflow-hidden outline-none ${has ? "bg-[#fff]" : "bg-black/30"}`}
        aria-label="Web page — tap to click, drag to scroll, type to enter text"
      >
        <img
          ref={img}
          alt={url ? `Live page: ${url}` : "Live page"}
          // Absolutely placed: a 1600px frame must never widen the window's layout.
          className={`pointer-events-none absolute inset-0 m-auto max-h-full max-w-full object-contain select-none ${has ? "" : "hidden"}`}
          draggable={false}
        />
        {!has && <LoaderCircle className="size-5 animate-spin text-faint" />}
        {/* The iPad's on-screen keyboard needs a real text field: this one passes every
            letter straight to the page and stays empty. */}
        <input
          ref={keys}
          aria-label="Type into the page"
          className="absolute bottom-0 left-0 h-px w-px opacity-0"
          autoCapitalize="none"
          autoCorrect="off"
          autoComplete="off"
          spellCheck={false}
          value=""
          onChange={(e) => {
            const t = e.target.value;
            if (t) send({ kind: "type", text: t });
          }}
          onKeyDown={(e) => {
            // Handled here only: bubbling to the page area sent every special key twice (audit).
            e.stopPropagation();
            onKey(e);
          }}
          onBlur={() => setKeyboard(false)}
        />
      </div>
      {error && <div className="bg-danger/15 px-3 py-2 text-[11.5px] text-ink">{error}</div>}
    </div>
  );
}

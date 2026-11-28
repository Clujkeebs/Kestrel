import { useEffect, useRef, useState } from "react";
import { ArrowDown, ArrowLeft, ArrowUp, CornerDownLeft, Delete, LoaderCircle, Send } from "lucide-react";
import type { GhostRemoteFrame, GhostRemoteInput } from "@kestrel/protocols";
import { ghost } from "../lib/host";

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * A browser window running headless on the Kestrel server, shown here as live snapshots.
 * Taps on the picture, typed text and keys go to the real page, so you can sign in to a
 * site (or record a recipe) from an iPad or phone. Logins stay in this realm's profile.
 */
export function RemoteBrowser({ realmId }: { realmId: string }) {
  const [frame, setFrame] = useState<GhostRemoteFrame | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const imgRef = useRef<HTMLImageElement>(null);
  const alive = useRef(true);
  const wake = useRef<() => void>(() => {});

  // Poll for snapshots: fast right after you act, slower while idle.
  useEffect(() => {
    alive.current = true;
    let timer = 0;
    let idle = 0;
    const tick = async () => {
      if (!alive.current) return;
      try {
        const f = await ghost.remoteFrame(realmId);
        if (!alive.current) return;
        setFrame(f);
        setError(null);
      } catch (e) {
        if (alive.current) setError(msg(e));
      }
      idle += 1;
      timer = window.setTimeout(() => void tick(), idle < 6 ? 450 : 1500);
    };
    wake.current = () => {
      idle = 0;
      window.clearTimeout(timer);
      timer = window.setTimeout(() => void tick(), 150);
    };
    void tick();
    return () => {
      alive.current = false;
      window.clearTimeout(timer);
    };
  }, [realmId]);

  const send = async (input: GhostRemoteInput) => {
    setSending(true);
    try {
      await ghost.remoteInput(realmId, input);
      setError(null);
    } catch (e) {
      setError(msg(e));
    } finally {
      setSending(false);
      wake.current();
    }
  };

  const tap = (e: React.MouseEvent<HTMLImageElement>) => {
    const img = imgRef.current;
    if (!img || !frame) return;
    const r = img.getBoundingClientRect();
    const x = ((e.clientX - r.left) / r.width) * frame.width;
    const y = ((e.clientY - r.top) / r.height) * frame.height;
    void send({ kind: "click", x, y });
  };

  const typeIt = (e: React.FormEvent) => {
    e.preventDefault();
    if (!text) return;
    const t = text;
    setText("");
    void send({ kind: "type", text: t });
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2" data-testid="remote-browser">
      <div className="flex items-center gap-1.5 text-[11.5px]">
        <button className="k-btn !h-7 !px-2" aria-label="Back" onClick={() => void send({ kind: "back" })}>
          <ArrowLeft className="size-3.5" />
        </button>
        <span className="min-w-0 flex-1 truncate font-mono text-mute">{frame?.url ?? "Opening…"}</span>
        {sending && <LoaderCircle className="size-3.5 shrink-0 animate-spin text-accent" />}
        <button className="k-btn !h-7 !px-2" aria-label="Scroll up" onClick={() => void send({ kind: "scroll", dy: -500 })}>
          <ArrowUp className="size-3.5" />
        </button>
        <button className="k-btn !h-7 !px-2" aria-label="Scroll down" onClick={() => void send({ kind: "scroll", dy: 500 })}>
          <ArrowDown className="size-3.5" />
        </button>
      </div>
      <div
        className="relative grid min-h-0 flex-1 place-items-center overflow-hidden rounded-[10px] bg-black/40 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.06)]"
        onWheel={(e) => {
          if (Math.abs(e.deltaY) > 4) void send({ kind: "scroll", dy: e.deltaY });
        }}
      >
        {frame ? (
          <img
            ref={imgRef}
            alt={`Live page: ${frame.title || frame.url}`}
            src={`data:image/jpeg;base64,${frame.frame}`}
            onClick={tap}
            className="max-h-full max-w-full cursor-pointer object-contain select-none"
            draggable={false}
          />
        ) : (
          <LoaderCircle className="size-5 animate-spin text-faint" />
        )}
      </div>
      <form className="flex items-center gap-1.5" onSubmit={typeIt}>
        <input
          className="k-input !h-8 flex-1"
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder="Tap a field on the page, then type here"
          aria-label="Text to type into the page"
          autoCapitalize="none"
          autoCorrect="off"
          spellCheck={false}
        />
        <button type="submit" className="k-btn k-btn-accent !h-8" disabled={!text} aria-label="Type into the page">
          <Send className="size-3.5" /> Type
        </button>
        <button
          type="button"
          className="k-btn !h-8 !px-2"
          aria-label="Backspace"
          onClick={() => void send({ kind: "key", key: "Backspace" })}
        >
          <Delete className="size-3.5" />
        </button>
        <button type="button" className="k-btn !h-8 !px-2" aria-label="Tab" onClick={() => void send({ kind: "key", key: "Tab" })}>
          Tab
        </button>
        <button type="button" className="k-btn !h-8 !px-2" aria-label="Enter" onClick={() => void send({ kind: "key", key: "Enter" })}>
          <CornerDownLeft className="size-3.5" />
        </button>
      </form>
      {error && <div className="rounded-[8px] bg-danger/15 px-3 py-2 text-[11.5px] text-ink">{error}</div>}
      <p className="text-[11px] text-faint">
        This browser runs on your Kestrel server. Passwords you type go straight to the site; Kestrel keeps the signed-in session for this
        realm's Ghost-Tabs.
      </p>
    </div>
  );
}

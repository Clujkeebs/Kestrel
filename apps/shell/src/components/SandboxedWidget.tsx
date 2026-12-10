import { createContext, useContext, useEffect, useMemo, useRef, useState } from "react";
import { RotateCcw, Sparkles } from "lucide-react";
import type { GeneratedWidget } from "@kestrel/protocols";
import { APPS } from "../apps/registry";
import type { AppId } from "../apps/types";
import { openApp } from "../lib/actions";
import { useChat } from "../stores/chatStore";
import { useGhostTabs } from "../stores/ghostTabStore";
import { useMutations } from "../stores/mutationStore";
import { useForge } from "../stores/forgeStore";
import { useActiveRealm } from "../stores/realmStore";
import { luminance, useAppearance } from "../stores/appearanceStore";
import { useRoi } from "../stores/roiStore";
import { useSettings } from "../stores/settingsStore";
import { useShell } from "../stores/shellStore";
import { forwardFrameKey } from "../lib/frameKeys";
import type { FromFrame, WidgetState } from "../widget-host/protocol";
import { forge, mutations as mutationsApi, onAppData, widgetHostUrl } from "../lib/host";
import { spaced } from "../lib/plainName";

const APP_NAME = /^[A-Z][A-Za-z0-9]{0,39}$/;

/**
 * Installed builds serve the sandbox from the dedicated kwidget:// origin (Rust-served,
 * CORS-enabled); dev and the browser preview use the same file from the dev server.
 */
let hostUrl: string | null = null;
export const WIDGET_HOST_URL = () => (hostUrl ??= widgetHostUrl());

const MAX_W = 480;
const MAX_H = 400;
const READY_TIMEOUT = 8000;

export function useWidgetState(): WidgetState {
  const realm = useActiveRealm();
  const { accent, clock24, reduceMotion } = useSettings();
  const agents = useChat((s) => s.activeStreams);
  const ghostTabs = useGhostTabs((s) => s.sessions.length);
  const roi = useRoi();
  const colors = useAppearance((s) => s.appearance.colors);
  const look = useMemo(
    () => ({
      theme: luminance(colors.surface) > 0.4 ? ("light" as const) : ("dark" as const),
      surface: colors.surface,
      raised: colors.raised,
      ink: colors.ink,
      mute: colors.mute,
      faint: colors.faint,
    }),
    [colors],
  );
  return {
    realm: { name: realm.name, slug: realm.slug, color: realm.accentColor },
    accent,
    clock24,
    reduceMotion,
    agentStats: { agents, ghostTabs },
    roi: { savedUsdMonth: roi.savedUsdMonth, efficiencyMultiplier: roi.efficiencyMultiplier, live: roi.live },
    look,
  };
}

/**
 * A generated widget in an opaque-origin sandbox. The frame can only talk to
 * us through a tiny, validated message vocabulary.
 */
const SIZE_KEY = "k-widget-size:";

/** Last measured size of a widget on this device (a display convenience; nothing breaks without it). */
function lastSize(id: string): { w: number; h: number } {
  try {
    const v = JSON.parse(localStorage.getItem(SIZE_KEY + id) ?? "null") as { w?: unknown; h?: unknown } | null;
    if (v && typeof v.w === "number" && typeof v.h === "number") return { w: v.w, h: v.h };
  } catch {
    /* storage off */
  }
  return { w: 260, h: 120 };
}

function saveSize(id: string, size: { w: number; h: number }) {
  try {
    localStorage.setItem(SIZE_KEY + id, JSON.stringify(size));
  } catch {
    /* storage off */
  }
}

/** Today on a phone: widgets fill the column's width instead of sizing to their content. */
export const WidgetFill = createContext(0);

export function SandboxedWidget({ widget }: { widget: GeneratedWidget }) {
  const fill = useContext(WidgetFill);
  const frame = useRef<HTMLIFrameElement>(null);
  // Start at the size it had last time, so Today doesn't reflow as each widget loads.
  const [size, setSize] = useState(() => lastSize(widget.name));
  const [error, setError] = useState<string | null>(null);
  const [ready, setReady] = useState(false);
  const [blank, setBlank] = useState(false);
  const [dashOnly, setDashOnly] = useState(false);
  const [dataTick, setDataTick] = useState(0);
  const state = useWidgetState();
  const stateRef = useRef(state);
  stateRef.current = state;
  const reads = useRef(new Set<string>());
  // `as` is the name the widget asked with, so its hook finds the answer.
  const asked = useRef(new Map<string, string>());
  const sendApp = (app: string, as?: string) => {
    if (as) asked.current.set(app, as);
    void forge
      .data(app)
      .catch(() => ({}))
      .then((data) => frame.current?.contentWindow?.postMessage({ type: "appData", app: asked.current.get(app) ?? app, data }, "*"));
  };

  useEffect(() => {
    const onMsg = (e: MessageEvent<FromFrame>) => {
      if (!frame.current || e.source !== frame.current.contentWindow) return;
      const m = e.data;
      if (!m || typeof m !== "object") return;
      const win = frame.current.contentWindow;
      switch (m.type) {
        case "ready":
          win?.postMessage({ type: "init", name: widget.name, source: widget.source, state: stateRef.current }, "*");
          break;
        case "size":
          setReady(true);
          {
            const next = { w: Math.max(40, Math.min(MAX_W, Number(m.w) || 0)), h: Math.max(24, Math.min(MAX_H, Number(m.h) || 0)) };
            setSize((cur) => (Math.abs(cur.w - next.w) < 2 && Math.abs(cur.h - next.h) < 2 ? cur : next));
            saveSize(widget.name, next);
          }
          break;
        case "error":
          setError(String(m.message).slice(0, 300));
          // The agent that just built it reads this: a crash is never reported as "built fine".
          void mutationsApi.rendered(widget.name, `Error: ${String(m.message).slice(0, 300)}`).catch(() => {});
          break;
        case "blank":
          setBlank(!!m.blank);
          break;
        case "text":
          // It drew words again (a crash on empty apps recovers once entries arrive).
          if (typeof m.text === "string" && m.text.trim()) setError(null);
          // Only a dash where a number should be ("Owed —", review 87) shows nothing too.
          if (typeof m.text === "string") setDashOnly(/(^|\s)[—–-](\s|$)/.test(m.text) && !/\d/.test(m.text));
          // Several copies of one widget (desktop + Today) report the same words: harmless.
          if (typeof m.text === "string") void mutationsApi.rendered(widget.name, m.text.slice(0, 2000)).catch(() => {});
          break;
        case "openApp":
          if (typeof m.id === "string" && m.id in APPS) openApp(m.id as AppId);
          break;
        case "key":
          forwardFrameKey(frame.current, m);
          break;
        case "ask":
          if (typeof m.text === "string") useShell.getState().askDrawer(m.text.slice(0, 2000));
          break;
        case "readApp":
          if (typeof m.app === "string" && m.app.length <= 60 && reads.current.size < 8) {
            // Widgets may name an app by its name (CardInventory) or its title (Card Inventory).
            const want = m.app.trim().toLowerCase();
            const app = useForge.getState().apps.find((a) => a.name.toLowerCase() === want || a.title.toLowerCase() === want);
            const name = app?.name ?? (APP_NAME.test(m.app) ? m.app : null);
            if (name) {
              reads.current.add(name);
              sendApp(name, m.app);
            }
          }
          break;
      }
    };
    window.addEventListener("message", onMsg);
    // Apps the widget reads stay live: an agent or the app itself changed the data.
    let offData: (() => void) | undefined;
    // One argument only: forEach would pass the app again as `as`, losing the name the widget asked with.
    void onAppData(() => {
      reads.current.forEach((app) => sendApp(app));
      // Look again at a widget that showed nothing: the app may have rows now.
      setDataTick((n) => n + 1);
    }).then((u) => (offData = u));
    const t = window.setTimeout(() => setReady((r) => (r ? r : (setError("The widget didn't start in time."), false))), READY_TIMEOUT);
    return () => {
      window.removeEventListener("message", onMsg);
      window.clearTimeout(t);
      offData?.();
    };
  }, [widget.name, widget.source]);

  // Push live OS state into the sandbox.
  useEffect(() => {
    if (ready) frame.current?.contentWindow?.postMessage({ type: "state", state }, "*");
  }, [ready, state]);
  useEffect(() => {
    if (ready) frame.current?.contentWindow?.postMessage({ type: "fill", w: fill }, "*");
  }, [ready, fill]);

  // Changed, and now it shows nothing: say so plainly and offer the way back, rather than a box
  // that silently went empty after a reply said it worked.
  const lastChange = useMutations((st) =>
    st.history.find((x) => x.widget === widget.name && x.status === "applied" && x.action === "updated"),
  );
  const brokeIt = blank && ready && widget.version > 1 && !!lastChange;
  // Blank while the app it reads has entries (review 86: "Owed · nothing to show yet" with $210
  // owed): its filter or keys are wrong, so say so and offer the fix, instead of a quiet box.
  const [missesRows, setMissesRows] = useState<string | null>(null);
  useEffect(() => {
    if (!(blank || dashOnly) || !ready || brokeIt) {
      setMissesRows(null);
      return;
    }
    const names = [...widget.source.matchAll(/useAppData\(\s*\W(\w+)\W/g)].map((m) => m[1] ?? "").filter(Boolean);
    if (!names.length) return;
    let gone = false;
    const t = window.setTimeout(() => {
      void Promise.all(
        names.map((n) =>
          forge
            .data(n)
            .then((d) =>
              Object.entries(d).some(([k, v]) => {
                if (k.startsWith("__")) return false;
                try {
                  const x = JSON.parse(v);
                  return Array.isArray(x) && x.length > 0;
                } catch {
                  return false;
                }
              })
                ? n
                : null,
            )
            .catch(() => null),
        ),
      ).then((hits) => {
        if (!gone) setMissesRows(hits.find((h) => h) ?? null);
      });
    }, 1500);
    return () => {
      gone = true;
      window.clearTimeout(t);
    };
  }, [blank, dashOnly, ready, brokeIt, widget.source, dataTick]);
  // Right after an agent changes a widget, say so out loud if it now shows nothing, so a
  // reply that calls it fixed isn't the last word.
  const toldFor = useRef(0);
  useEffect(() => {
    if (!brokeIt || !lastChange || toldFor.current === lastChange.id) return;
    if (Date.now() - lastChange.createdAt > 5 * 60_000) return;
    toldFor.current = lastChange.id;
    useShell.getState().toast({
      tone: "danger",
      title: `${spaced(widget.name)} shows nothing`,
      body: "Since its last change it shows nothing. Undo the change on the widget, or ask Kestrel to look again.",
    });
  }, [brokeIt, lastChange, widget.name]);
  if (error) {
    return (
      <div role="alert" className="k-glass w-[280px] rounded-[14px] p-3 text-[12px]">
        <div className="font-medium text-ink">{spaced(widget.name)} stopped working</div>
        <div className="mt-1 line-clamp-3 font-mono text-[11px] text-faint">{error}</div>
        <div className="mt-2.5 flex gap-1.5">
          <button
            className="k-btn !h-7 !text-[11px]"
            onClick={() =>
              useShell
                .getState()
                .askDrawer(
                  `Fix my ${spaced(widget.name)} widget (${widget.name}). It shows this error: "${error}". Rebuild it with create_widget (same name) so it works; don't undo it.`,
                  true,
                )
            }
          >
            <Sparkles className="size-3" /> Ask Kestrel to fix
          </button>
          <button className="k-btn !h-7 !text-[11px]" onClick={() => void useMutations.getState().remove(widget.name)}>
            <RotateCcw className="size-3" /> Remove
          </button>
        </div>
      </div>
    );
  }

  const frameEl = (
    <iframe
      ref={frame}
      title={`${spaced(widget.name)} widget`}
      src={WIDGET_HOST_URL()}
      sandbox="allow-scripts"
      referrerPolicy="no-referrer"
      className="block border-0 bg-transparent"
      style={{ width: size.w, height: size.h, opacity: ready ? 1 : 0, transition: "opacity 240ms" }}
    />
  );
  if (!brokeIt && missesRows)
    return (
      <div className="relative" style={{ width: Math.max(size.w, 240), height: Math.max(size.h, 64) }}>
        {frameEl}
        <div
          role="status"
          className="k-glass absolute inset-x-0 bottom-0 flex flex-wrap items-center gap-2 rounded-[10px] px-2.5 py-1.5 text-[11.5px] text-mute"
        >
          Shows nothing, though {spaced(missesRows)} has entries.
          <button
            className="k-btn !h-7 !text-[11px]"
            onClick={() =>
              useShell
                .getState()
                .askDrawer(
                  `My ${spaced(widget.name)} widget (${widget.name}) shows nothing, but ${spaced(missesRows)} has entries. Read the app, fix the widget's filter or field keys, and tell me what it shows now.`,
                  true,
                )
            }
          >
            <Sparkles className="size-3" /> Ask Kestrel to fix
          </button>
        </div>
      </div>
    );
  if (!brokeIt) return frameEl;
  return (
    // The note sits inside the widget's own box: a bar hanging below it ran under windows
    // and into the Dock.
    <div className="relative" style={{ width: Math.max(size.w, 240), height: Math.max(size.h, 64) }}>
      {frameEl}
      <div
        role="status"
        className="k-glass absolute inset-x-0 bottom-0 flex flex-wrap items-center gap-2 rounded-[10px] px-2.5 py-1.5 text-[11.5px] text-mute"
      >
        Shows nothing since its last change.
        <button
          className="k-btn !h-7 !text-[11px]"
          onClick={() =>
            void mutationsApi
              .undo(lastChange.id)
              .then(() => useMutations.getState().load())
              .catch(() => {})
          }
        >
          <RotateCcw className="size-3" /> Undo the change
        </button>
      </div>
    </div>
  );
}

import { useEffect, useRef, useState } from "react";
import { Hammer, Sparkles } from "lucide-react";
import type { AppProps } from "../apps/types";
import { APPS } from "../apps/registry";
import type { AppId } from "../apps/types";
import { WIDGET_HOST_URL, useWidgetState } from "../components/SandboxedWidget";
import { openApp } from "../lib/actions";
import { forge, onAppData } from "../lib/host";
import { useForge } from "../stores/forgeStore";
import { useShell } from "../stores/shellStore";
import { useWindows } from "../stores/windowStore";
import { forwardFrameKey } from "../lib/frameKeys";
import type { FromFrame } from "../widget-host/protocol";

const KEY = /^[A-Za-z0-9_.:-]{1,64}$/;

/** A forged app: generated TSX running in the kwidget:// sandbox, filling its own window. */
export function ForgedAppWindow({ windowId, props }: AppProps) {
  const name = String(props.name ?? "");
  const app = useForge((s) => s.apps.find((a) => a.name === name));
  const frame = useRef<HTMLIFrameElement>(null);
  const [error, setError] = useState<string | null>(null);
  const [ready, setReady] = useState(false);
  const state = useWidgetState();
  const stateRef = useRef(state);
  stateRef.current = state;
  const source = app?.source;

  useEffect(() => {
    if (app) useWindows.getState().setTitle(windowId, app.title);
  }, [app, windowId]);

  useEffect(() => {
    if (!source) return;
    setError(null);
    setReady(false);
    const onMsg = (e: MessageEvent<FromFrame>) => {
      if (!frame.current || e.source !== frame.current.contentWindow) return;
      const m = e.data;
      if (!m || typeof m !== "object") return;
      const win = frame.current.contentWindow;
      switch (m.type) {
        case "ready":
          void forge
            .data(name)
            .catch(() => ({}))
            .then((data) => win?.postMessage({ type: "init", name, source, state: stateRef.current, mode: "app", data }, "*"));
          break;
        case "size":
          setReady(true);
          break;
        case "error":
          setError(String(m.message).slice(0, 300));
          break;
        case "store":
          if (
            typeof m.key === "string" &&
            KEY.test(m.key) &&
            (m.value === null || (typeof m.value === "string" && m.value.length <= 524288))
          )
            void forge.setData(name, m.key, m.value).catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)));
          break;
        case "openApp":
          if (typeof m.id === "string" && m.id in APPS && !APPS[m.id as AppId].hidden) openApp(m.id as AppId);
          break;
        case "key":
          forwardFrameKey(frame.current, m);
          break;
        case "ask":
          if (typeof m.text === "string") useShell.getState().askDrawer(m.text.slice(0, 2000));
          break;
      }
    };
    window.addEventListener("message", onMsg);
    return () => window.removeEventListener("message", onMsg);
  }, [name, source]);

  useEffect(() => {
    if (ready) frame.current?.contentWindow?.postMessage({ type: "state", state }, "*");
  }, [ready, state]);

  // Opened from Spotlight on one entry: show that row.
  const find = typeof props.find === "string" ? props.find : "";
  const findAt = props.findAt;
  useEffect(() => {
    if (ready && find) frame.current?.contentWindow?.postMessage({ type: "find", text: find }, "*");
  }, [ready, find, findAt]);

  // An agent changed this app's data ("mark the Charizard sold"): show it without a reload.
  useEffect(() => {
    if (!ready) return;
    let off: (() => void) | undefined;
    void onAppData(() => {
      void forge
        .data(name)
        .then((data) => frame.current?.contentWindow?.postMessage({ type: "data", data }, "*"))
        .catch(() => {});
    }).then((u) => (off = u));
    return () => off?.();
  }, [ready, name]);

  if (!app) {
    return (
      <div className="grid h-full place-items-center p-8 text-center">
        <div>
          <Hammer className="mx-auto mb-3 size-6 text-faint" strokeWidth={1.5} />
          <div className="text-[13px] text-ink">{name || "This app"} isn't installed any more.</div>
          <div className="mt-1 text-[12px] text-mute">It may have been removed in My Apps.</div>
        </div>
      </div>
    );
  }

  return (
    <div className="relative h-full bg-surface">
      <iframe
        key={app.version}
        ref={frame}
        title={`${app.title} app`}
        src={WIDGET_HOST_URL()}
        sandbox="allow-scripts"
        referrerPolicy="no-referrer"
        className="block h-full w-full border-0 bg-transparent"
        style={{ opacity: ready ? 1 : 0, transition: "opacity 260ms" }}
      />
      {/* While the sandbox starts: the app's name over placeholder rows, never a blank window. */}
      {!ready && !error && (
        <div className="pointer-events-none absolute inset-0 animate-k-fade p-5" aria-label={`Opening ${app.title}`} role="status">
          <div className="text-[17px] font-semibold text-ink">{app.title}</div>
          <div className="mt-1 h-3 w-1/3 rounded bg-white/[0.06]" />
          <div className="mt-5 grid grid-cols-3 gap-3">
            {[0, 1, 2].map((i) => (
              <div key={i} className="k-skeleton h-16 rounded-[12px]" style={{ animationDelay: `${i * 120}ms` }} />
            ))}
          </div>
          <div className="mt-4 space-y-2.5">
            {[0, 1, 2, 3].map((i) => (
              <div key={i} className="k-skeleton h-11 rounded-[10px]" style={{ animationDelay: `${i * 120 + 200}ms` }} />
            ))}
          </div>
        </div>
      )}
      {error && (
        <div role="alert" className="k-glass absolute inset-x-4 bottom-4 rounded-[12px] p-3 text-[12px]">
          <div className="font-medium text-ink">{app.title} hit an error</div>
          <div className="mt-1 line-clamp-3 font-mono text-[11px] text-faint">{error}</div>
          <button
            className="k-btn mt-2 !h-7 !text-[11px]"
            onClick={() =>
              useShell
                .getState()
                .askDrawer(`The app ${app.name} ("${app.title}") fails with: "${error}". Fix it with create_app (same name).`, true)
            }
          >
            <Sparkles className="size-3" /> Ask Kestrel to fix
          </button>
        </div>
      )}
    </div>
  );
}

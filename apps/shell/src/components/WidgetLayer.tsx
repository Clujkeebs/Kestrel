import { useEffect, useRef, useState, type PointerEvent as RPointerEvent } from "react";
import { widgets } from "../widgets/registry";
import type { WidgetDefinition } from "../widget-sdk";
import { MENU_H } from "../lib/layout";
import { useSettings } from "../stores/settingsStore";
import { ErrorBoundary } from "./ErrorBoundary";

/** Desktop widgets float on the wallpaper, behind every window. Drag to place. */
function WidgetFrame({ def }: { def: WidgetDefinition }) {
  const saved = useSettings((s) => s.widgetPositions[def.id]);
  const [live, setLive] = useState<{ x: number; y: number } | null>(null);
  const [vp, setVp] = useState({ w: window.innerWidth, h: window.innerHeight });
  const drag = useRef<{ px: number; py: number; x: number; y: number; moved: boolean } | null>(null);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const on = () => setVp({ w: window.innerWidth, h: window.innerHeight });
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);

  const base = saved ?? def.defaultPosition(vp.w, vp.h);
  const el = ref.current;
  const w = el?.offsetWidth ?? 0;
  const h = el?.offsetHeight ?? 0;
  const pos = live ?? {
    x: Math.min(Math.max(8, base.x), Math.max(8, vp.w - w - 8)),
    y: Math.min(Math.max(MENU_H + 8, base.y), Math.max(MENU_H + 8, vp.h - h - 8)),
  };
  const Body = def.component;

  const down = (e: RPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { px: e.clientX, py: e.clientY, x: pos.x, y: pos.y, moved: false };
  };
  const move = (e: RPointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d) return;
    const dx = e.clientX - d.px;
    const dy = e.clientY - d.py;
    if (!d.moved && Math.hypot(dx, dy) < 4) return;
    d.moved = true;
    setLive({ x: d.x + dx, y: Math.max(MENU_H + 4, d.y + dy) });
  };
  const up = () => {
    if (live) useSettings.getState().setWidgetPosition(def.id, live);
    drag.current = null;
    setLive(null);
  };

  return (
    <div
      ref={ref}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={up}
      aria-label={`${def.name} widget`}
      className={`pointer-events-auto absolute animate-k-fade ${live ? "cursor-grabbing" : ""}`}
      style={{ left: pos.x, top: pos.y, animationDelay: "520ms", transition: live ? "none" : "filter 200ms" }}
    >
      <ErrorBoundary
        fallback={() => (
          <div className="k-glass rounded-[12px] px-3 py-2 text-[11.5px] text-faint">
            {def.name} crashed and was paused. Revert the last mutation to restore it.
          </div>
        )}
      >
        <Body />
      </ErrorBoundary>
    </div>
  );
}

export function WidgetLayer() {
  return (
    <div className="pointer-events-none absolute inset-0 z-[1]">
      {widgets.map((w) => (
        <WidgetFrame key={w.id} def={w} />
      ))}
    </div>
  );
}

import { useEffect, useMemo, useRef, useState, type PointerEvent as RPointerEvent } from "react";
import { widgets } from "../widgets/registry";
import type { WidgetDefinition } from "../widget-sdk";
import { MENU_H, todayRight, widgetsInline } from "../lib/layout";
import { useSettings } from "../stores/settingsStore";
import { ErrorBoundary } from "./ErrorBoundary";
import { SandboxedWidget, WidgetFill } from "./SandboxedWidget";
import { useMutations } from "../stores/mutationStore";
import { useShell } from "../stores/shellStore";
import { PINNED_CHAT_W, useAppearance } from "../stores/appearanceStore";

/** Desktop widgets float on the wallpaper, behind every window. Drag to place. */
function WidgetFrame({ def, handle = false, flow = false }: { def: WidgetDefinition; handle?: boolean; flow?: boolean }) {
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
  // Never on top of Today: widgets keep to the wallpaper on its right, and shrink to fit it.
  const minX = todayRight(vp.w);
  const room = vp.w - minX - 8;
  const pos = live ?? {
    x: Math.min(Math.max(minX, base.x), Math.max(minX, vp.w - w - 8)),
    y: Math.min(Math.max(MENU_H + 8, base.y), Math.max(MENU_H + 8, vp.h - h - 8)),
  };
  const Body = def.component;

  const down = (e: RPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    // A button on the widget's own card (Undo the change, Ask Kestrel to fix) is pressed, not dragged:
    // capturing the pointer would take its click away.
    if ((e.target as HTMLElement).closest("button,a,input,select,textarea")) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    // A widget in the flow starts from where it sits now; once dropped it keeps that place.
    const r = ref.current?.getBoundingClientRect();
    const from = flow && r ? { x: r.left, y: r.top } : pos;
    drag.current = { px: e.clientX, py: e.clientY, x: from.x, y: from.y, moved: false };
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
      className={`group/widget pointer-events-auto animate-k-fade ${flow && !live ? "relative" : "absolute"} ${live ? "cursor-grabbing" : ""}`}
      style={
        flow && !live
          ? { maxWidth: room, animationDelay: "520ms" }
          : { left: pos.x, top: pos.y, maxWidth: room, animationDelay: "520ms", transition: live ? "none" : "filter 200ms" }
      }
    >
      {handle && (
        <div
          aria-hidden
          title="Drag to move"
          className="mx-auto mb-1 h-[6px] w-14 cursor-grab rounded-full bg-white/0 transition-colors group-hover/widget:bg-white/25"
        />
      )}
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

/** The agent-built widgets, as desktop widget definitions. */
function useGenerated(): WidgetDefinition[] {
  const generated = useMutations((s) => s.widgets);
  return useMemo<WidgetDefinition[]>(
    () =>
      generated.map((w, i) => ({
        id: `gen:${w.name}`,
        name: w.name,
        component: () => <SandboxedWidget key={`${w.name}@${w.version}`} widget={w} />,
        defaultPosition: (vw: number) => ({ x: vw - 500 - (i % 2) * 300, y: 230 + Math.floor(i / 2) * 190 }),
      })),
    [generated],
  );
}

function useInline(): boolean {
  const [vw, setVw] = useState(() => window.innerWidth);
  useEffect(() => {
    const on = () => setVw(window.innerWidth);
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);
  // The chat beside the desktop (an 11" iPad) leaves too little room beside Today: the
  // widgets move into Today's list instead of disappearing until the chat closes.
  const chatOpen = useShell((s) => s.drawerOpen);
  const chatPinned = useAppearance((s) => s.appearance.chat === "pinned");
  const inset = (chatOpen || chatPinned) && vw >= 1100 ? PINNED_CHAT_W : 0;
  return widgetsInline(vw) || (inset > 0 && vw - inset - (todayRight(vw) + 8) - 24 < 240);
}

export function WidgetLayer() {
  const genDefs = useGenerated();
  const placed = useSettings((s) => s.widgetPositions);
  const inline = useInline();
  // The chat beside the desktop (open or pinned, on a wide screen) takes its strip: widgets
  // size to what's left instead of being cut off under it.
  const chatOpen = useShell((s) => s.drawerOpen);
  const chatPinned = useAppearance((s) => s.appearance.chat === "pinned");
  if (inline) return null;
  const inset = (chatOpen || chatPinned) && window.innerWidth >= 1100 ? PINNED_CHAT_W : 0;
  const all = [...widgets.map((d) => ({ d, handle: false })), ...genDefs.map((d) => ({ d, handle: true }))];
  const flowing = all.filter((w) => !placed[w.d.id]);
  // One width for every widget beside Today (like a dashboard's cards), so the column lines up
  // and a widget with little to show doesn't shrink to one word per line.
  const room = window.innerWidth - inset - (todayRight(window.innerWidth) + 8) - 24;
  const cols = Math.max(1, Math.min(2, Math.floor((room + 12) / (300 + 12))));
  const colW = Math.max(240, Math.min(380, Math.floor((room - 12 * (cols - 1)) / cols)));
  return (
    <div className="pointer-events-none absolute inset-0 z-[1]">
      {all
        .filter((w) => placed[w.d.id])
        .map((w) => (
          <WidgetFrame key={w.d.id} def={w.d} handle={w.handle} />
        ))}
      {/* Widgets nobody has placed yet sit in a grid right beside Today, like a dashboard:
          never on top of each other, never stranded at the far edge. */}
      <div
        // Scrolls inside its own area (above the Dock) when there are more widgets than fit.
        className="pointer-events-none absolute flex flex-row flex-wrap content-start items-start gap-3 overflow-x-hidden overflow-y-auto overscroll-contain [&>*]:pointer-events-auto"
        style={{ left: todayRight(window.innerWidth) + 8, right: "calc(var(--k-right-inset, 0px) + 24px)", top: MENU_H + 56, bottom: 120 }}
      >
        <WidgetFill.Provider value={colW}>
          {flowing.map((w) => (
            <WidgetFrame key={w.d.id} def={w.d} handle={w.handle} flow />
          ))}
        </WidgetFill.Provider>
      </div>
    </div>
  );
}

/** Phones and narrow screens: no room beside Today, so widgets sit in Today's list. */
export function InlineWidgets({ place = "bottom", listEmpty = false }: { place?: "top" | "bottom"; listEmpty?: boolean }) {
  const genDefs = useGenerated();
  const inline = useInline();
  // On a phone each widget spans the column, not a 220px card with empty space beside it.
  const box = useRef<HTMLElement>(null);
  const [fill, setFill] = useState(0);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const measure = () => setFill(window.innerWidth < 500 ? Math.floor(el.clientWidth - 16) : 0);
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [inline, genDefs.length]);
  // A phone shows them under the list; a wider screen (an iPad beside the chat) above it. With
  // nothing on the list, a phone shows them first too: under an empty list they sat behind the
  // chat bar.
  const top = window.innerWidth >= 700 || listEmpty;
  if (!inline || (widgets.length === 0 && genDefs.length === 0) || top !== (place === "top")) return null;
  return (
    <WidgetFill.Provider value={fill}>
      <section ref={box} aria-label="Widgets" className="mb-2">
        <h2 className="px-2 pt-2 pb-1 text-[11px] font-semibold tracking-[0.06em] text-faint uppercase">Widgets</h2>
        <div className="flex flex-wrap items-start gap-2 px-2 pb-1" data-testid="inline-widgets">
          {[...widgets, ...genDefs].map((d) => {
            const Body = d.component;
            return (
              <ErrorBoundary
                key={d.id}
                fallback={() => (
                  <div className="k-glass rounded-[12px] px-3 py-2 text-[11.5px] text-faint">{d.name} crashed and was paused.</div>
                )}
              >
                <div aria-label={`${d.name} widget`} className="shrink-0 snap-start">
                  <Body />
                </div>
              </ErrorBoundary>
            );
          })}
        </div>
      </section>
    </WidgetFill.Provider>
  );
}

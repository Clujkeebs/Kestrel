import { memo, Suspense, useEffect, useLayoutEffect, useRef, useState, type PointerEvent as RPointerEvent } from "react";
import { createPortal } from "react-dom";
import { Maximize2, Minimize2, Minus, Sparkles, X } from "lucide-react";
import { APPS } from "../apps/registry";
import { anchorCenter } from "../lib/anchors";
import { clampRect, maximizedRect, MENU_H, snapRect, touchLayout, type Rect } from "../lib/layout";
import { useShell } from "../stores/shellStore";
import { useWindows, type WinMode } from "../stores/windowStore";
import { useSnapPreview } from "./snapPreview";
import { ErrorBoundary } from "./ErrorBoundary";

type Dir = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";
type Phase = "shown" | "hiding" | "hidden" | "showing";

type Interaction =
  | { kind: "drag"; px: number; py: number; rect: Rect; mode: WinMode; moved: boolean; torn: boolean; snap: WinMode | null }
  | { kind: "resize"; dir: Dir; px: number; py: number; rect: Rect };

const HANDLES: { dir: Dir; cls: string; cursor: string }[] = [
  { dir: "n", cls: "top-[-3px] left-3 right-3 h-[7px]", cursor: "ns-resize" },
  { dir: "s", cls: "bottom-[-3px] left-3 right-3 h-[7px]", cursor: "ns-resize" },
  { dir: "e", cls: "right-[-3px] top-3 bottom-3 w-[7px]", cursor: "ew-resize" },
  { dir: "w", cls: "left-[-3px] top-3 bottom-3 w-[7px]", cursor: "ew-resize" },
  { dir: "ne", cls: "right-[-5px] top-[-5px] size-[16px]", cursor: "nesw-resize" },
  { dir: "nw", cls: "left-[-5px] top-[-5px] size-[16px]", cursor: "nwse-resize" },
  { dir: "se", cls: "right-[-5px] bottom-[-5px] size-[16px]", cursor: "nwse-resize" },
  { dir: "sw", cls: "left-[-5px] bottom-[-5px] size-[16px]", cursor: "nesw-resize" },
];

const MIN_SCALE = 0.06;

function OSWindowImpl({ id, focused, exposeRect }: { id: string; focused: boolean; exposeRect: Rect | null }) {
  const win = useWindows((s) => s.windows[id]);
  const coarse = typeof window !== "undefined" && (window.matchMedia?.("(pointer: coarse)").matches ?? false);
  const { focus, close, minimize, toggleMaximize, setRect, setMode } = useWindows.getState();
  // Keyboard focus follows the window that comes forward (opened from the dock, restored,
  // maximized): typing goes into it, not into the dock button that was clicked.
  useEffect(() => {
    // Not on touch screens: focusing a field there pops up the keyboard.
    if (!focused || exposeRect || window.matchMedia?.("(pointer: coarse)").matches) return;
    const root = rootRef.current;
    const active = document.activeElement as HTMLElement | null;
    if (!root || (active && root.contains(active))) return;
    const fromChrome = !active || active === document.body || !!active.closest('nav[aria-label="Dock"], header, [role="menu"]');
    if (!fromChrome) return;
    const t = window.setTimeout(() => {
      const target = root.querySelector<HTMLElement>(
        'textarea:not([disabled]), input:not([type=hidden]):not([disabled]), .xterm-helper-textarea, iframe, [tabindex="0"]',
      );
      (target ?? root).focus({ preventScroll: true });
    }, 120);
    return () => window.clearTimeout(t);
  }, [focused, exposeRect]);
  // Right-click on the title bar: the window menu (as on Windows and macOS).
  const [ctx, setCtx] = useState<{ x: number; y: number } | null>(null);
  useEffect(() => {
    if (!ctx) return;
    const off = () => setCtx(null);
    window.addEventListener("pointerdown", off);
    window.addEventListener("blur", off);
    return () => {
      window.removeEventListener("pointerdown", off);
      window.removeEventListener("blur", off);
    };
  }, [ctx]);
  const setSnap = useSnapPreview((s) => s.set);
  const [live, setLive] = useState<Rect | null>(null);
  const [animRect, setAnimRect] = useState(false);
  const [phase, setPhase] = useState<Phase>(win?.minimized ? "hidden" : "shown");
  const it = useRef<Interaction | null>(null);
  const dockTarget = useRef({ x: 0, y: 0 });
  const rootRef = useRef<HTMLDivElement>(null);

  // Minimize / restore choreography toward the window's Dock tile.
  const minimized = !!win?.minimized;
  useLayoutEffect(() => {
    if (!win) return;
    if (minimized && (phase === "shown" || phase === "showing")) {
      dockTarget.current = anchorCenter(`win:${id}`, `app:${win.appId}`);
      setPhase("hiding");
      const t = window.setTimeout(() => setPhase("hidden"), 420);
      return () => window.clearTimeout(t);
    }
    if (!minimized && (phase === "hidden" || phase === "hiding")) {
      dockTarget.current = anchorCenter(`win:${id}`, `app:${win.appId}`);
      setPhase("showing");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [minimized]);
  useEffect(() => {
    if (phase !== "showing") return;
    const r = requestAnimationFrame(() => requestAnimationFrame(() => setPhase("shown")));
    return () => cancelAnimationFrame(r);
  }, [phase]);

  if (!win) return null;
  const app = APPS[win.appId];
  const rect = live ?? win;
  const interacting = live !== null;
  const AppBody = app.component;

  const animateModeChange = (fn: () => void) => {
    setAnimRect(true);
    fn();
    window.setTimeout(() => setAnimRect(false), 280);
  };

  // ── Drag ────────────────────────────────────────────────────────────────
  const onTitleDown = (e: RPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || exposeRect) return;
    if ((e.target as HTMLElement).closest("[data-nodrag]")) return;
    focus(id);
    e.currentTarget.setPointerCapture(e.pointerId);
    it.current = {
      kind: "drag",
      px: e.clientX,
      py: e.clientY,
      rect: { x: win.x, y: win.y, w: win.w, h: win.h },
      mode: win.mode,
      moved: false,
      torn: false,
      snap: null,
    };
  };

  const onMove = (e: RPointerEvent<HTMLElement>) => {
    const cur = it.current;
    if (!cur) return;
    const dx = e.clientX - cur.px;
    const dy = e.clientY - cur.py;
    if (cur.kind === "drag") {
      if (!cur.moved && Math.hypot(dx, dy) < 4) return;
      cur.moved = true;
      // Tear a maximized/snapped window off, keeping the cursor at the same relative spot.
      if (cur.mode !== "normal" && !cur.torn) {
        const back = win.restore ?? { x: cur.rect.x, y: cur.rect.y, w: Math.round(cur.rect.w * 0.66), h: Math.round(cur.rect.h * 0.72) };
        const ratio = (cur.px - cur.rect.x) / cur.rect.w;
        cur.rect = { x: e.clientX - back.w * ratio, y: Math.max(MENU_H, e.clientY - 18), w: back.w, h: back.h };
        cur.px = e.clientX;
        cur.py = e.clientY;
        cur.torn = true;
        setLive(cur.rect);
        return;
      }
      setLive(clampRect({ ...cur.rect, x: cur.rect.x + dx, y: cur.rect.y + dy }));
      const vw = window.innerWidth;
      const snap: WinMode | null =
        e.clientX <= 6 ? "snap-left" : e.clientX >= vw - 6 ? "snap-right" : e.clientY <= MENU_H + 3 ? "maximized" : null;
      if (snap !== cur.snap) {
        cur.snap = snap;
        setSnap(snap ? (snap === "maximized" ? maximizedRect() : snapRect(snap === "snap-left" ? "left" : "right")) : null);
      }
    } else {
      const { dir, rect: r } = cur;
      const min = app.minSize;
      let { x, y, w, h } = r;
      if (dir.includes("e")) w = Math.max(min.w, r.w + dx);
      if (dir.includes("w")) {
        w = Math.max(min.w, r.w - dx);
        x = r.x + r.w - w;
      }
      if (dir.includes("s")) h = Math.max(min.h, r.h + dy);
      if (dir.includes("n")) {
        h = Math.max(min.h, r.h - dy);
        y = r.y + r.h - h;
        if (y < MENU_H) {
          h -= MENU_H - y;
          y = MENU_H;
        }
      }
      setLive({ x, y, w, h });
    }
  };

  const onUp = () => {
    const cur = it.current;
    it.current = null;
    document.body.style.cursor = "";
    if (!cur) return;
    if (cur.kind === "drag" && cur.snap) {
      setSnap(null);
      // Remember where the window was before the drag, not where it was dropped.
      if (cur.mode === "normal") setRect(id, cur.torn ? cur.rect : clampRect(cur.rect), "normal");
      const snap = cur.snap;
      animateModeChange(() => setMode(id, snap));
    } else if (live) {
      setRect(id, live, "normal");
    }
    setLive(null);
  };

  const onResizeDown = (dir: Dir, cursor: string) => (e: RPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || exposeRect) return;
    e.stopPropagation();
    focus(id);
    e.currentTarget.setPointerCapture(e.pointerId);
    document.body.style.cursor = cursor;
    it.current = { kind: "resize", dir, px: e.clientX, py: e.clientY, rect: { x: win.x, y: win.y, w: win.w, h: win.h } };
  };

  // ── Transform: Exposé grid, or genie toward the dock ───────────────────
  let transform = "none";
  let opacity = 1;
  let transition = "";
  if (phase !== "shown") {
    const t = dockTarget.current;
    const tx = t.x - rect.x - (rect.w * MIN_SCALE) / 2;
    const ty = t.y - rect.y - (rect.h * MIN_SCALE) / 2;
    transform = `translate(${tx}px, ${ty}px) scale(${MIN_SCALE})`;
    opacity = 0;
  } else if (exposeRect) {
    const s = exposeRect.w / rect.w;
    transform = `translate(${exposeRect.x - rect.x}px, ${exposeRect.y - rect.y}px) scale(${s})`;
  }
  if (phase === "hiding") transition = "transform 420ms cubic-bezier(0.55, 0, 0.3, 1), opacity 260ms ease-in 160ms";
  else if (phase === "showing") transition = "none";
  else if (!interacting) {
    const parts = ["transform 380ms cubic-bezier(0.22, 1, 0.36, 1)", "opacity 220ms ease-out"];
    if (animRect)
      parts.push(
        "left 260ms cubic-bezier(0.22,1,0.36,1)",
        "top 260ms cubic-bezier(0.22,1,0.36,1)",
        "width 260ms cubic-bezier(0.22,1,0.36,1)",
        "height 260ms cubic-bezier(0.22,1,0.36,1)",
      );
    transition = parts.join(", ");
  }

  const hidden = phase === "hidden";
  // Corner radius and glass come from the account's Appearance (CSS variables set in Rust-validated ranges).
  const radius = win.mode === "normal" ? "var(--k-win-radius, 12px)" : 10;

  return (
    <div
      ref={rootRef}
      tabIndex={-1}
      role="dialog"
      aria-label={win.title}
      data-focused={focused}
      onPointerDownCapture={() => {
        if (exposeRect) return;
        if (!focused) focus(id);
      }}
      onClick={
        exposeRect
          ? () => {
              focus(id);
              useShell.getState().setExpose(false);
            }
          : undefined
      }
      className={`group/win pointer-events-auto absolute ${win.closing ? "" : "animate-k-win"} ${
        exposeRect ? "cursor-pointer outline-offset-[6px] hover:outline-[5px] hover:outline-accent/80" : ""
      }`}
      style={{
        left: rect.x,
        top: rect.y,
        width: rect.w,
        height: rect.h,
        zIndex: win.z,
        borderRadius: radius,
        transform: win.closing ? `${transform === "none" ? "" : transform} scale(0.965)` : transform,
        opacity: win.closing ? 0 : opacity,
        transition: win.closing ? "transform 170ms ease-in, opacity 170ms ease-in" : transition,
        transformOrigin: "0 0",
        visibility: hidden ? "hidden" : "visible",
        willChange: interacting || phase !== "shown" || exposeRect ? "transform, left, top" : undefined,
      }}
    >
      {/* Visual shell — clips content to the rounded frame. Resize handles live outside it. */}
      <div
        data-win-frame
        className={`absolute inset-0 flex flex-col overflow-hidden ${focused ? "k-shadow-window" : "k-shadow-window-idle"}`}
        style={{
          borderRadius: radius,
          background: "var(--k-win-bg, rgb(20 20 24))",
          // No backdrop blur while dragging or resizing: re-blurring the page behind a moving
          // window every frame is what makes it stutter on an iPad.
        }}
      >
        {/* Title bar */}
        <div
          style={{ touchAction: "none" }}
          onPointerDown={onTitleDown}
          onPointerMove={onMove}
          onPointerUp={onUp}
          onPointerCancel={onUp}
          onContextMenu={(e) => {
            e.preventDefault();
            focus(id);
            setCtx({ x: e.clientX, y: e.clientY });
          }}
          onDoubleClick={(e) => {
            if ((e.target as HTMLElement).closest("[data-nodrag]") || exposeRect) return;
            animateModeChange(() => toggleMaximize(id));
          }}
          className="relative flex h-[38px] shrink-0 items-center border-b [@media(pointer:coarse)]:h-[46px] border-white/[0.06] bg-surface/85 px-3.5"
        >
          <div
            data-nodrag
            className="group/ctl flex w-[64px] items-center gap-[7px] [@media(pointer:coarse)]:w-auto [@media(pointer:coarse)]:gap-[16px]"
          >
            <WinDot label="Close" kind="close" focused={focused} onClick={() => close(id)} />
            {/* iPad and phone apps are full screen, like an iPad app: Home in the dock puts
                them away, so the desktop minimize/resize buttons aren't shown. */}
            {!touchLayout() && (
              <>
                <WinDot label="Minimize" kind="min" focused={focused} onClick={() => minimize(id)} />
                <WinDot
                  label={win.mode === "maximized" ? "Restore" : "Maximize"}
                  kind={win.mode === "maximized" ? "restore" : "max"}
                  focused={focused}
                  onClick={() => animateModeChange(() => toggleMaximize(id))}
                />
              </>
            )}
          </div>
          <div className="pointer-events-none flex min-w-0 flex-1 items-center justify-center gap-2">
            <app.icon className={`size-[13px] shrink-0 ${focused ? "text-mute" : "text-faint"}`} strokeWidth={1.75} />
            <span className={`truncate text-[12.5px] font-medium tracking-[-0.005em] ${focused ? "text-ink/90" : "text-faint"}`}>
              {win.title}
            </span>
          </div>
          <div className="flex w-[64px] justify-end">
            <button
              data-nodrag
              aria-label={`Make ${win.title} better`}
              title="Make this better: tell Kestrel what to change"
              onClick={() => useShell.getState().askDrawer(`Make my ${win.title} better: `)}
              className={`grid size-[22px] place-items-center rounded-[6px] transition-colors hover:bg-white/[0.08] hover:text-accent ${focused ? "text-faint" : "text-ghost"}`}
            >
              <Sparkles className="size-[13px]" strokeWidth={1.75} />
            </button>
          </div>
        </div>

        {/* Body */}
        <div className={`relative min-h-0 flex-1 overflow-hidden ${exposeRect ? "pointer-events-none" : ""}`}>
          {/* Text size + density from Appearance: zoom the content, keep it filling the window. */}
          <div
            className="absolute top-0 left-0"
            style={{
              // A scale transform, not CSS zoom: engines disagree on how zoom treats the
              // percentages below, which left a dead band on the right and bottom.
              transform: "scale(var(--k-content-zoom, 1))",
              transformOrigin: "0 0",
              width: "calc(100% / var(--k-content-zoom, 1))",
              height: "calc(100% / var(--k-content-zoom, 1))",
            }}
          >
            {AppBody ? <WindowContent appId={win.appId} id={id} props={win.props} /> : null}
          </div>
        </div>

        {/* 1px inner stroke above content */}
        <div
          className="pointer-events-none absolute inset-0 z-10"
          style={{
            borderRadius: radius,
            boxShadow: focused
              ? "inset 0 0 0 1px rgb(255 255 255 / 0.10), inset 0 1px 0 rgb(255 255 255 / 0.07)"
              : "inset 0 0 0 1px rgb(255 255 255 / 0.065)",
          }}
        />
      </div>

      {/* Resize handles — extend past the frame so corners are easy to grab */}
      {!exposeRect &&
        HANDLES.map((h) => (
          <div
            key={h.dir}
            // A finger needs a bigger target than a pointer, and no page panning while it drags.
            className={`absolute z-20 touch-none ${h.cls} ${coarse && h.dir.length === 2 ? "!size-[34px]" : ""} ${
              coarse && h.dir.length === 2 ? (h.dir[0] === "n" ? "!top-[-14px]" : "!bottom-[-14px]") : ""
            } ${coarse && h.dir.length === 2 ? (h.dir[1] === "w" ? "!left-[-14px]" : "!right-[-14px]") : ""}`}
            style={{ cursor: h.cursor }}
            onPointerDown={onResizeDown(h.dir, h.cursor)}
            onPointerMove={onMove}
            onPointerUp={onUp}
            onPointerCancel={onUp}
          />
        ))}
      {ctx &&
        createPortal(
          <div
            role="menu"
            aria-label={`${win.title} window`}
            className="k-glass-strong k-shadow-pop fixed z-[9800] w-[210px] animate-k-drop rounded-[10px] p-1 text-[13px]"
            style={{ left: Math.min(ctx.x, window.innerWidth - 220), top: Math.min(ctx.y, window.innerHeight - 260) }}
            onPointerDown={(e) => e.stopPropagation()}
          >
            {(
              [
                ["Minimize", () => minimize(id)],
                [win.mode === "maximized" ? "Restore size" : "Fill the screen", () => animateModeChange(() => toggleMaximize(id))],
                ["Snap left", () => animateModeChange(() => setMode(id, "snap-left"))],
                ["Snap right", () => animateModeChange(() => setMode(id, "snap-right"))],
                null,
                ["Close", () => close(id)],
              ] as const
            ).map((item, i) =>
              item ? (
                <button
                  key={item[0]}
                  role="menuitem"
                  className="flex h-8 w-full items-center rounded-[7px] px-2.5 text-left text-ink/90 hover:bg-white/[0.08]"
                  onClick={() => {
                    setCtx(null);
                    item[1]();
                  }}
                >
                  {item[0]}
                </button>
              ) : (
                <div key={i} className="my-1 h-px bg-white/[0.07]" />
              ),
            )}
          </div>,
          document.body,
        )}
    </div>
  );
}

function WinDot({
  kind,
  label,
  focused,
  onClick,
}: {
  kind: "close" | "min" | "max" | "restore";
  label: string;
  focused: boolean;
  onClick: () => void;
}) {
  const Glyph = kind === "close" ? X : kind === "min" ? Minus : kind === "max" ? Maximize2 : Minimize2;
  const hoverBg = kind === "close" ? "group-hover/ctl:bg-accent" : "group-hover/ctl:bg-[#E9E4D8]";
  const base = focused ? (kind === "close" ? "bg-accent/85" : "bg-[#3a3a44]") : "bg-[#2a2a31]";
  return (
    <button
      aria-label={label}
      title={label}
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
      // Touch screens: bigger dots with their marks showing and a finger-sized hit area.
      className={`relative grid size-[12px] place-items-center rounded-full after:absolute after:-inset-[7px] after:content-[''] [@media(pointer:coarse)]:size-[22px] [@media(pointer:coarse)]:after:-inset-[11px] shadow-[inset_0_0_0_0.5px_rgb(0_0_0/0.4),inset_0_1px_0_rgb(255_255_255/0.12)] transition-colors duration-150 ${base} ${hoverBg}`}
    >
      <Glyph
        className={`size-[8px] opacity-0 transition-opacity group-hover/ctl:opacity-100 [@media(pointer:coarse)]:size-[12px] [@media(pointer:coarse)]:opacity-100 ${kind === "close" ? "text-accent-ink" : "text-[#0a0a0c]"}`}
        strokeWidth={3}
      />
    </button>
  );
}

export const OSWindow = memo(OSWindowImpl);

/** The app inside a window. Memoized so moving or resizing the window doesn't redraw it. */
const WindowContent = memo(function WindowContent({
  appId,
  id,
  props,
}: {
  appId: keyof typeof APPS;
  id: string;
  props: Record<string, unknown>;
}) {
  const app = APPS[appId];
  const AppBody = app.component;
  if (!AppBody) return null;
  return (
    <ErrorBoundary
      fallback={(error, reset) => (
        <AppCrash name={app.name} error={error} onRestart={reset} onClose={() => useWindows.getState().close(id)} />
      )}
    >
      <Suspense
        fallback={
          // A quiet outline of an app while its code arrives, not a line of text.
          <div className="flex h-full gap-4 p-4" aria-label={`Opening ${app.name}`}>
            <div className="hidden w-[180px] shrink-0 space-y-2.5 sm:block">
              {[70, 55, 62, 48].map((w, i) => (
                <div key={i} className="k-skeleton h-3 rounded" style={{ width: `${w}%` }} />
              ))}
            </div>
            <div className="flex-1 space-y-3">
              <div className="k-skeleton h-5 w-1/3 rounded" />
              <div className="k-skeleton h-3 w-2/3 rounded" />
              <div className="k-skeleton h-3 w-1/2 rounded" />
            </div>
          </div>
        }
      >
        <AppBody windowId={id} props={props} />
      </Suspense>
    </ErrorBoundary>
  );
});

function AppCrash({ name, error, onRestart, onClose }: { name: string; error: Error; onRestart: () => void; onClose: () => void }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-3 bg-[#0c0c0f]/80 px-8 text-center">
      <div className="grid size-10 place-items-center rounded-full bg-danger/15 text-danger">!</div>
      <div className="text-[14px] font-semibold text-ink">{name} hit a snag</div>
      <p className="max-w-[360px] text-[12px] leading-relaxed text-mute">
        The crash was contained to this window — the rest of Kestrel is fine. Restart the app to pick up where you left off.
      </p>
      <code className="max-w-[420px] truncate rounded-[6px] bg-black/40 px-2 py-1 font-mono text-[11px] text-faint">{error.message}</code>
      <div className="mt-1 flex gap-2">
        <button className="k-btn k-btn-accent" onClick={onRestart}>
          Restart {name}
        </button>
        <button className="k-btn" onClick={onClose}>
          Close window
        </button>
      </div>
    </div>
  );
}

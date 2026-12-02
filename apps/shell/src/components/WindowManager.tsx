import { useEffect, useMemo, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { APPS } from "../apps/registry";
import { DOCK_RESERVE, MENU_H, viewport, type Rect } from "../lib/layout";
import { useShell } from "../stores/shellStore";
import { selectFocusedId, useWindows, type OSWin } from "../stores/windowStore";
import { OSWindow } from "./OSWindow";
import { useSnapPreview } from "./snapPreview";

const LABEL_H = 30;

/** Lay visible windows out on a balanced grid for Mission Control (Exposé). */
function exposeLayout(wins: OSWin[], vw: number, vh: number): Record<string, Rect> {
  const n = wins.length;
  if (!n) return {};
  // On a narrow window area (a pinned chat takes the right), the margins shrink with it.
  const pad = vw < 900 ? 24 : 56;
  const area = { x: pad, y: MENU_H + 64, w: vw - pad * 2, h: vh - MENU_H - 64 - DOCK_RESERVE - 16 };
  const gap = 32;
  const aspect = area.w / area.h;
  const cols = Math.max(1, Math.min(n, Math.round(Math.sqrt(n * aspect * 0.75))));
  const rows = Math.ceil(n / cols);
  const cellW = (area.w - gap * (cols - 1)) / cols;
  const cellH = (area.h - gap * (rows - 1)) / rows;
  const out: Record<string, Rect> = {};
  const sorted = [...wins].sort((a, b) => a.openedAt - b.openedAt);
  sorted.forEach((w, i) => {
    const row = Math.floor(i / cols);
    const inRow = row === rows - 1 ? n - row * cols : cols;
    const col = i % cols;
    const rowOffset = ((cols - inRow) * (cellW + gap)) / 2;
    const s = Math.min(cellW / w.w, (cellH - LABEL_H) / w.h, 0.8);
    const tw = w.w * s;
    const th = w.h * s;
    out[w.id] = {
      x: area.x + rowOffset + col * (cellW + gap) + (cellW - tw) / 2,
      y: area.y + row * (cellH + gap) + (cellH - LABEL_H - th) / 2,
      w: tw,
      h: th,
    };
  });
  return out;
}

export function WindowManager() {
  const ids = useWindows(useShallow((s) => Object.keys(s.windows)));
  const focusedId = useWindows(selectFocusedId);
  const zTop = useWindows((s) => s.zTop);
  const exposeOpen = useShell((s) => s.exposeOpen);
  const snap = useSnapPreview((s) => s.rect);
  // The free window area: a pinned side chat keeps its strip, so thumbnails lay out beside it.
  const [vp, setVp] = useState(viewport);
  useEffect(() => {
    if (exposeOpen) setVp(viewport());
  }, [exposeOpen]);

  useEffect(() => {
    const onResize = () => setVp(viewport());
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  const visible = useWindows(useShallow((s) => (exposeOpen ? Object.values(s.windows).filter((w) => !w.minimized && !w.closing) : [])));
  const layout = useMemo(() => (exposeOpen ? exposeLayout(visible, vp.w, vp.h) : {}), [exposeOpen, visible, vp]);

  return (
    <div className="pointer-events-none absolute inset-0 isolate z-10">
      {/* Mission Control veil */}
      {/* Only there while open: even invisible, a full-screen layer costs every frame. */}
      {exposeOpen && (
        <div
          onClick={() => useShell.getState().setExpose(false)}
          className="pointer-events-auto absolute inset-0 animate-k-fade bg-black/80"
          style={{ zIndex: 0 }}
        />
      )}

      {snap && (
        <div
          className="absolute animate-k-fade rounded-[12px] bg-accent/[0.08] shadow-[inset_0_0_0_1.5px_color-mix(in_oklab,var(--k-accent)_55%,transparent)] transition-all duration-200 ease-out-quint"
          style={{ left: snap.x, top: snap.y, width: snap.w, height: snap.h, zIndex: zTop }}
        />
      )}

      {ids.map((id) => (
        <OSWindow key={id} id={id} focused={!exposeOpen && id === focusedId} exposeRect={layout[id] ?? null} />
      ))}

      {exposeOpen && (
        <>
          <div className="absolute top-[46px] z-[2147483000] -translate-x-1/2 animate-k-drop text-center" style={{ left: vp.w / 2 }}>
            <div className="text-[13px] font-semibold tracking-[-0.01em] text-ink">Mission Control</div>
            <div className="mt-0.5 text-[11px] text-faint">
              {visible.length
                ? `${visible.length} window${visible.length === 1 ? "" : "s"} · click one to focus · Esc to leave`
                : "No open windows"}
            </div>
          </div>
          {visible.map((w) => {
            const r = layout[w.id];
            if (!r) return null;
            const Icon = APPS[w.appId].icon;
            return (
              <div
                key={w.id}
                className="pointer-events-none absolute z-[2147483000] flex animate-k-fade items-center justify-center gap-1.5 text-[11.5px] font-medium text-ink/85"
                style={{ left: r.x, top: r.y + r.h + 10, width: r.w }}
              >
                <Icon className="size-3.5 text-mute" strokeWidth={1.75} />
                <span className="truncate">{w.title}</span>
              </div>
            );
          })}
        </>
      )}
    </div>
  );
}

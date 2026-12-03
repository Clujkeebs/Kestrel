/** Desktop geometry shared by the window manager, dock and Exposé. */
export const MENU_H = 30;
export const DOCK_RESERVE = 104;
export const EDGE = 8;

/** Where the Today panel ends (it sits on the left: 16 or 24px in, up to 400 wide). */
/** Today's width beside widgets: as wide as leaves one widget column (~300px), 400–560px. */
export function todayWidth(vw: number): number {
  const left = vw >= 640 ? 24 : 16;
  return Math.min(vw - 32, Math.max(400, Math.min(560, vw - left - 16 - 300 - 24)));
}

export function todayRight(vw: number): number {
  const left = vw >= 640 ? 24 : 16;
  return left + todayWidth(vw) + 16;
}

/** Widgets need this much free wallpaper beside Today; with less, they live in Today's list. */
export const WIDGET_MIN_ROOM = 260;
export const widgetsInline = (vw: number) => vw - todayRight(vw) < WIDGET_MIN_ROOM;

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Space other chrome takes from the window area: a pinned side chat, and whether the dock shows. */
let insets = { right: 0, dock: true };
/** Returns true when the window area changed. */
export function setLayoutInsets(next: { right: number; dock: boolean }): boolean {
  const changed = next.right !== insets.right || next.dock !== insets.dock;
  insets = next;
  return changed;
}
const dockReserve = () => (insets.dock ? DOCK_RESERVE : EDGE);

/**
 * iPad and phone layout: apps open full screen, one at a time, and the dock's Home shows
 * Today. Touch screens and anything narrower than a laptop get it; desktops keep free windows.
 */
export function touchLayout(): boolean {
  if (typeof window === "undefined") return false;
  const coarse = window.matchMedia?.("(pointer: coarse)").matches ?? false;
  return window.innerWidth < 1280 || coarse;
}

/** The area windows live in (the screen minus a pinned side chat). */
export const viewport = () => ({ w: Math.max(320, window.innerWidth - insets.right), h: window.innerHeight });

export function maximizedRect(): Rect {
  const { w, h } = viewport();
  return { x: EDGE, y: MENU_H + EDGE, w: w - EDGE * 2, h: h - MENU_H - EDGE - dockReserve() };
}

export type SnapSide = "left" | "right" | "tl" | "tr" | "bl" | "br";

export function snapRect(side: SnapSide): Rect {
  const m = maximizedRect();
  const half = Math.floor((m.w - EDGE) / 2);
  const col = side === "left" || side === "tl" || side === "bl" ? { x: m.x, w: half } : { x: m.x + half + EDGE, w: m.w - half - EDGE };
  if (side === "left" || side === "right") return { ...m, ...col };
  const top = Math.floor((m.h - EDGE) / 2);
  const row = side === "tl" || side === "tr" ? { y: m.y, h: top } : { y: m.y + top + EDGE, h: m.h - top - EDGE };
  return { ...col, ...row };
}

/**
 * Where a dragged window would snap with the pointer at (x, y): a side edge fills that half,
 * a screen corner fills that quarter, the top edge fills the screen.
 */
export function snapAt(x: number, y: number): "maximized" | SnapSide | null {
  const { w: vw, h: vh } = viewport();
  const corner = 56;
  const atLeft = x <= 6;
  const atRight = x >= vw - 6;
  const atTop = y <= MENU_H + 3;
  const nearTop = y <= MENU_H + corner;
  const nearBottom = y >= vh - dockReserve() - corner;
  if (atLeft || (atTop && x <= corner)) return nearTop ? "tl" : nearBottom ? "bl" : "left";
  if (atRight || (atTop && x >= vw - corner)) return nearTop ? "tr" : nearBottom ? "br" : "right";
  if (atTop) return "maximized";
  return null;
}

/**
 * Keep a window reachable. With a mouse, at least a grabbable strip of the title bar stays on
 * screen; on a touch screen the whole window stays on screen and above the dock, because a
 * finger can't fish a half-hidden window back out.
 */
/** A desktop window that would run under the Dock moves up, then shrinks, to sit above it. */
export function fitAboveDock(r: Rect): Rect {
  const { h: vh } = viewport();
  const bottom = vh - DOCK_RESERVE;
  if (r.y + r.h <= bottom) return r;
  const y = Math.max(MENU_H + 4, bottom - r.h);
  return { ...r, y, h: Math.max(200, Math.min(r.h, bottom - y)) };
}

export function clampRect(r: Rect): Rect {
  const { w: vw, h: vh } = viewport();
  if (touchLayout()) {
    const w = Math.min(Math.max(r.w, 280), vw - EDGE * 2);
    const h = Math.min(Math.max(r.h, 200), vh - MENU_H - EDGE - dockReserve());
    const x = Math.min(Math.max(r.x, EDGE), vw - EDGE - w);
    const y = Math.min(Math.max(r.y, MENU_H + EDGE), vh - dockReserve() - h);
    return { x, y, w, h };
  }
  const w = Math.min(r.w, vw - EDGE * 2);
  const h = Math.min(r.h, vh - MENU_H - EDGE * 2);
  const x = Math.min(Math.max(r.x, -w + 120), vw - 120);
  const y = Math.min(Math.max(r.y, MENU_H), vh - 60);
  return { x, y, w, h };
}

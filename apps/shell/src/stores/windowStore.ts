import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { AppId } from "../apps/types";
import {
  clampRect,
  DOCK_RESERVE,
  fitAboveDock,
  maximizedRect,
  MENU_H,
  snapRect,
  touchLayout,
  viewport,
  type Rect,
  type SnapSide,
} from "../lib/layout";
import { uid } from "../lib/time";
import { isFiniteNum, safeMerge } from "../lib/persistSafe";

// A Record (not an array) so adding an AppId without listing it here fails tsc —
// unknown app ids are dropped on rehydrate, which silently lost forged windows once.
const KNOWN: Record<AppId, true> = {
  terminal: true,
  files: true,
  docs: true,
  "mission-control": true,
  "ghost-tab": true,
  "app-forge": true,
  browser: true,
  vault: true,
  forged: true,
  routines: true,
  meetings: true,
  setup: true,
};
const KNOWN_APPS = Object.keys(KNOWN) as AppId[];

/**
 * Window layouts are kept per kind of screen: a phone's full-screen apps shouldn't reappear
 * as stray windows on a desktop (and the other way round). Desktops keep the original key.
 */
function layoutKey(): string {
  if (typeof window === "undefined") return "kestrel.windows";
  // The device, not the browser window's current size: resizing a window keeps its layout.
  if (Math.min(window.screen?.width || 9999, window.screen?.height || 9999) < 600) return "kestrel.windows.phone";
  return window.matchMedia?.("(pointer: coarse)").matches ? "kestrel.windows.tablet" : "kestrel.windows";
}

export type WinMode = "normal" | "maximized" | "snap-left" | "snap-right" | "snap-tl" | "snap-tr" | "snap-bl" | "snap-br";
const WIN_MODES: WinMode[] = ["normal", "maximized", "snap-left", "snap-right", "snap-tl", "snap-tr", "snap-bl", "snap-br"];

/** The rect a snapped or full-screen mode fills, or null for a free window. */
export function modeRect(mode: WinMode): Rect | null {
  if (mode === "maximized") return maximizedRect();
  if (mode.startsWith("snap-")) return snapRect(mode.slice(5) as SnapSide);
  return null;
}

export interface OSWin extends Rect {
  id: string;
  appId: AppId;
  title: string;
  z: number;
  mode: WinMode;
  minimized: boolean;
  closing?: boolean;
  /** Rect to return to when leaving maximized/snapped. */
  restore?: Rect;
  props: Record<string, unknown>;
  openedAt: number;
}

export interface OpenOptions {
  title: string;
  size: { w: number; h: number };
  singleton: boolean;
  props?: Record<string, unknown>;
}

interface WindowState {
  windows: Record<string, OSWin>;
  zTop: number;
  seeded: boolean;
  open: (appId: AppId, opts: OpenOptions) => string;
  /** Home: every window out of the way, so Today shows. */
  showHome: () => void;
  close: (id: string) => void;
  focus: (id: string) => void;
  minimize: (id: string) => void;
  restoreWin: (id: string) => void;
  setRect: (id: string, rect: Rect, mode?: WinMode) => void;
  setMode: (id: string, mode: WinMode) => void;
  toggleMaximize: (id: string) => void;
  setTitle: (id: string, title: string) => void;
  setProps: (id: string, props: Record<string, unknown>) => void;
  closeAll: () => void;
  markSeeded: () => void;
  /** Re-fit every window to the current window area (after a pinned chat or the dock changes). */
  fitToScreen: () => void;
}

const CLOSE_MS = 170;

export const useWindows = create<WindowState>()(
  persist(
    (set, get) => ({
      windows: {},
      zTop: 10,
      seeded: false,

      open: (appId, { title, size, singleton, props = {} }) => {
        const s = get();
        if (singleton) {
          const existing = Object.values(s.windows).find((w) => w.appId === appId && !w.closing);
          if (existing) {
            set({
              zTop: s.zTop + 1,
              windows: {
                ...s.windows,
                [existing.id]: {
                  ...existing,
                  ...(existing.mode === "normal" && !touchLayout() ? fitAboveDock(existing) : {}),
                  minimized: false,
                  z: s.zTop + 1,
                  props: { ...existing.props, ...props },
                },
              },
            });
            return existing.id;
          }
        }
        const { w: vw, h: vh } = viewport();
        // Cascade onto the first step no open window already sits on, so a new window never
        // lands exactly on top of another with only its edges showing behind.
        const taken = Object.values(s.windows).filter((o) => !o.minimized && o.mode === "normal");
        const baseX = (vw0: number, w0: number) => Math.round((vw0 - w0) / 2 - 90);
        // Big enough to use without resizing: about 70% of the screen (an app's own larger
        // size wins), never past the edges.
        const w = Math.min(Math.max(size.w, Math.round(Math.min(vw * 0.7, 1120))), vw - 48);
        const h = Math.min(Math.max(size.h, Math.round(Math.min((vh - MENU_H - 120) * 0.88, 780))), vh - MENU_H - 120);
        // A new window sits wholly above the dock (an app's own taller size included).
        const room = vh - MENU_H - 8 - DOCK_RESERVE;
        const fitH = Math.max(200, Math.min(h, room));
        let k = 0;
        while (k < 8 && taken.some((o) => Math.abs(o.x - Math.max(8, Math.min(baseX(vw, w) + k * 30, vw - w - 8))) < 6)) k++;
        const y0 = Math.round(MENU_H + Math.max(28, (vh - MENU_H - 92 - fitH) / 2 - 40) + k * 26);
        const rect = clampRect({
          // Slightly left of center and cascading, but never past the left edge of the area.
          x: Math.max(8, Math.min(baseX(vw, w) + k * 30, vw - w - 8)),
          y: Math.max(MENU_H + 4, Math.min(y0, vh - DOCK_RESERVE - fitH)),
          w,
          h: fitH,
        });
        const id = uid("w_");
        // iPad / phone: full screen, like an app (the free-window size is kept for later).
        const full = touchLayout();
        set({
          zTop: s.zTop + 1,
          windows: {
            ...s.windows,
            [id]: full
              ? {
                  id,
                  appId,
                  title,
                  ...maximizedRect(),
                  restore: rect,
                  z: s.zTop + 1,
                  mode: "maximized",
                  minimized: false,
                  props,
                  openedAt: Date.now(),
                }
              : { id, appId, title, ...rect, z: s.zTop + 1, mode: "normal", minimized: false, props, openedAt: Date.now() },
          },
        });
        return id;
      },

      close: (id) => {
        const w = get().windows[id];
        if (!w || w.closing) return;
        set((s) => ({ windows: { ...s.windows, [id]: { ...w, closing: true } } }));
        window.setTimeout(() => {
          set((s) => {
            const next = { ...s.windows };
            delete next[id];
            return { windows: next };
          });
        }, CLOSE_MS);
      },

      focus: (id) => {
        const s = get();
        const w = s.windows[id];
        if (!w || (w.z === s.zTop && !w.minimized)) return;
        set({
          zTop: s.zTop + 1,
          windows: {
            ...s.windows,
            [id]: {
              ...w,
              // Back from the Dock: never sitting under it.
              ...(w.minimized && w.mode === "normal" && !touchLayout() ? fitAboveDock(w) : {}),
              z: s.zTop + 1,
              minimized: false,
            },
          },
        });
      },

      showHome: () =>
        set((s) => {
          const next: Record<string, OSWin> = {};
          for (const [id, w] of Object.entries(s.windows)) next[id] = { ...w, minimized: true };
          return { windows: next };
        }),

      minimize: (id) =>
        set((s) => {
          const w = s.windows[id];
          return w ? { windows: { ...s.windows, [id]: { ...w, minimized: true } } } : s;
        }),

      restoreWin: (id) => get().focus(id),

      setRect: (id, rect, mode) =>
        set((s) => {
          const w = s.windows[id];
          if (!w) return s;
          const m = mode ?? w.mode;
          return { windows: { ...s.windows, [id]: { ...w, ...rect, mode: m, restore: m === "normal" ? undefined : w.restore } } };
        }),

      setMode: (id, mode) =>
        set((s) => {
          const w = s.windows[id];
          if (!w || w.mode === mode) return s;
          const restore = w.mode === "normal" ? { x: w.x, y: w.y, w: w.w, h: w.h } : w.restore;
          const rect = modeRect(mode) ?? clampRect(restore ?? w);
          return { windows: { ...s.windows, [id]: { ...w, ...rect, mode, restore: mode === "normal" ? undefined : restore } } };
        }),

      fitToScreen: () =>
        set((s) => {
          const { w: vw } = viewport();
          const edge = 8;
          const next: Record<string, OSWin> = {};
          const full = touchLayout();
          for (const [id, w] of Object.entries(s.windows)) {
            if (w.mode === "maximized") next[id] = { ...w, ...maximizedRect() };
            else if (full) next[id] = { ...w, ...maximizedRect(), mode: "maximized", restore: { x: w.x, y: w.y, w: w.w, h: w.h } };
            else if (w.mode !== "normal") next[id] = { ...w, ...modeRect(w.mode) };
            else {
              const width = Math.min(w.w, vw - edge * 2);
              next[id] = { ...w, w: width, x: Math.min(Math.max(edge, w.x), vw - edge - width) };
            }
          }
          return { windows: next };
        }),

      toggleMaximize: (id) => {
        const w = get().windows[id];
        if (w) get().setMode(id, w.mode === "maximized" ? "normal" : "maximized");
      },

      setTitle: (id, title) =>
        set((s) => {
          const w = s.windows[id];
          return w && w.title !== title ? { windows: { ...s.windows, [id]: { ...w, title } } } : s;
        }),

      setProps: (id, props) =>
        set((s) => {
          const w = s.windows[id];
          return w ? { windows: { ...s.windows, [id]: { ...w, props } } } : s;
        }),

      closeAll: () => Object.keys(get().windows).forEach((id) => get().close(id)),
      markSeeded: () => set({ seeded: true }),
    }),
    {
      name: layoutKey(),
      version: 1,
      partialize: (s) => ({
        zTop: s.zTop,
        seeded: s.seeded,
        windows: Object.fromEntries(Object.entries(s.windows).filter(([, w]) => !w.closing)),
      }),
      // Drop anything malformed (unknown app, NaN geometry) before it can reach the renderer.
      merge: (persisted, current) => {
        const m = safeMerge(persisted, current);
        const windows: Record<string, OSWin> = {};
        for (const w of Object.values(m.windows ?? {}) as OSWin[]) {
          if (
            w &&
            typeof w.id === "string" &&
            KNOWN_APPS.includes(w.appId) &&
            [w.x, w.y, w.w, w.h, w.z].every(isFiniteNum) &&
            w.w > 0 &&
            w.h > 0 &&
            WIN_MODES.includes(w.mode)
          ) {
            windows[w.id] = {
              ...w,
              // A fresh visit opens on Home: windows from last time wait in the Dock.
              minimized: true,
              closing: false,
              props: w.props && typeof w.props === "object" ? w.props : {},
              title: String(w.title ?? ""),
            };
          }
        }
        const zTop = Math.max(isFiniteNum(m.zTop) ? m.zTop : 10, ...Object.values(windows).map((w) => w.z));
        return { ...m, windows, zTop };
      },
      // Re-fit persisted windows to whatever screen we booted on.
      onRehydrateStorage: () => (state) => {
        if (!state) return;
        const fixed: Record<string, OSWin> = {};
        for (const w of Object.values(state.windows)) {
          const rect = modeRect(w.mode) ?? (touchLayout() ? clampRect(w) : fitAboveDock(clampRect(w)));
          fixed[w.id] = { ...w, ...rect };
        }
        state.windows = fixed;
      },
    },
  ),
);

/** id of the top-most visible window, or null. */
export function selectFocusedId(s: WindowState): string | null {
  let best: OSWin | null = null;
  for (const w of Object.values(s.windows)) {
    if (w.minimized || w.closing) continue;
    if (!best || w.z > best.z) best = w;
  }
  return best?.id ?? null;
}

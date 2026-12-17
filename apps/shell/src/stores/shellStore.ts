import { create } from "zustand";
import type { BootInfo } from "@kestrel/protocols";
import { uid } from "../lib/time";

export interface Toast {
  id: string;
  title: string;
  body?: string;
  tone: "neutral" | "accent" | "danger";
  /** One button on the toast (e.g. Undo); a toast with one stays up 10 s. */
  action?: { label: string; run: () => void };
}

interface ShellState {
  spotlightOpen: boolean;
  spotlightSeed: string;
  drawerOpen: boolean;
  /** Text an app wants pre-filled in the AI drawer composer. */
  drawerDraft: string | null;
  /** When true the drawer sends the draft immediately (Spotlight /mutate). */
  drawerAutoSend: boolean;
  askDrawer: (text: string, send?: boolean) => void;
  takeDrawerDraft: () => string | null;
  exposeOpen: boolean;
  /** The keyboard shortcuts sheet (Ctrl+/). */
  shortcutsOpen: boolean;
  setShortcuts: (open: boolean) => void;
  menu: null | { kind: "kernel" | "realm" | "roi" | "desktop"; x: number; y: number };
  toasts: Toast[];
  haltCount: number;
  bootInfo: (BootInfo & { host: "tauri" | "server" | "browser" }) | null;
  setSpotlight: (open: boolean, seed?: string) => void;
  toggleSpotlight: () => void;
  setDrawer: (open: boolean) => void;
  toggleDrawer: () => void;
  setExpose: (open: boolean) => void;
  openMenu: (menu: ShellState["menu"]) => void;
  closeMenu: () => void;
  toast: (t: Omit<Toast, "id" | "tone"> & { tone?: Toast["tone"] }) => void;
  dismissToast: (id: string) => void;
  registerHalt: () => void;
  setBootInfo: (b: ShellState["bootInfo"]) => void;
}

export const useShell = create<ShellState>()((set, get) => ({
  spotlightOpen: false,
  spotlightSeed: "",
  drawerOpen: false,
  drawerDraft: null,
  drawerAutoSend: false,
  askDrawer: (text, send = false) => set({ drawerDraft: text, drawerOpen: true, drawerAutoSend: send }),
  takeDrawerDraft: () => {
    const d = get().drawerDraft;
    if (d !== null) set({ drawerDraft: null });
    return d;
  },
  exposeOpen: false,
  shortcutsOpen: false,
  setShortcuts: (shortcutsOpen) => set({ shortcutsOpen, menu: null }),
  menu: null,
  toasts: [],
  haltCount: 0,
  bootInfo: null,
  setSpotlight: (open, seed = "") =>
    set({ spotlightOpen: open, spotlightSeed: seed, menu: null, exposeOpen: open ? false : get().exposeOpen }),
  toggleSpotlight: () => get().setSpotlight(!get().spotlightOpen),
  setDrawer: (open) => set({ drawerOpen: open }),
  toggleDrawer: () => set((s) => ({ drawerOpen: !s.drawerOpen })),
  setExpose: (open) => set({ exposeOpen: open, menu: null, spotlightOpen: false }),
  openMenu: (menu) => set({ menu }),
  closeMenu: () => set({ menu: null }),
  toast: ({ tone = "neutral", ...t }) => {
    const id = uid("t_");
    set((s) => ({ toasts: [...s.toasts.slice(-3), { ...t, tone, id }] }));
    window.setTimeout(() => get().dismissToast(id), t.action ? 10_000 : 4200);
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
  registerHalt: () => set((s) => ({ haltCount: s.haltCount + 1 })),
  setBootInfo: (bootInfo) => set({ bootInfo }),
}));

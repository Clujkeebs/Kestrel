import { create } from "zustand";
import type { Appearance, AppearanceChange } from "@kestrel/protocols";
import { appearanceApi, hasHost } from "../lib/host";
import { setLayoutInsets } from "../lib/layout";
import { useSettings } from "./settingsStore";
import { useWindows } from "./windowStore";

/**
 * The OS's look and layout. kestrel-core owns and validates it (contrast, ranges); this
 * store only mirrors what Rust accepted and applies it as CSS variables. Agents change it
 * with the `set_appearance` tool; the operator changes it in Settings → Appearance.
 */
export const DEFAULT_APPEARANCE: Appearance = {
  palette: "obsidian",
  colors: { wall: "#070709", surface: "#121216", raised: "#18181d", ink: "#ececef", mute: "#9a9aa6", faint: "#7c7c88" },
  accent: "#FF5500",
  font: "kestrel",
  fontScale: 1,
  radius: 12,
  density: "comfortable",
  glass: 0.8,
  wallpaper: "contours",
  chat: "drawer",
  dock: "bottom",
};

export const PALETTES = ["obsidian", "graphite", "midnight", "forest", "ember", "slate", "paper", "daylight"] as const;

/** Relative luminance of a #RRGGBB color (0 black – 1 white). */
export function luminance(hex: string) {
  const n = parseInt(hex.slice(1), 16);
  const c = (v: number) => {
    const x = v / 255;
    return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * c((n >> 16) & 255) + 0.7152 * c((n >> 8) & 255) + 0.0722 * c(n & 255);
}

const FONT_STACKS: Record<Appearance["font"], string> = {
  // The default is the device's own interface font (San Francisco, Segoe UI, Roboto):
  // crisp at every size and nothing to download.
  kestrel: 'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI Variable Text", "Segoe UI", Roboto, "Helvetica Neue", sans-serif',
  system: 'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI Variable Text", "Segoe UI", Roboto, sans-serif',
  serif: 'ui-serif, "New York", "Iowan Old Style", Georgia, "Times New Roman", serif',
  rounded: 'ui-rounded, "SF Pro Rounded", "Nunito", "Varela Round", system-ui, sans-serif',
  mono: 'ui-monospace, "SF Mono", "Cascadia Mono", Menlo, Consolas, monospace',
};

const DENSITY: Record<Appearance["density"], number> = { compact: 0.92, comfortable: 1, roomy: 1.08 };

/** Width the pinned chat takes from the desktop (drawer width + its margin). */
export const PINNED_CHAT_W = 428;

const hexToRgb = (h: string) => {
  const n = parseInt(h.slice(1), 16);
  return `${(n >> 16) & 255} ${(n >> 8) & 255} ${n & 255}`;
};

const LAST_LOOK = "kestrel:last-look";

/** Before the account's look loads: paint this device's last one so a light look doesn't flash dark. */
export function paintLastLook() {
  try {
    const raw = localStorage.getItem(LAST_LOOK);
    if (!raw) return;
    const c = JSON.parse(raw) as Appearance["colors"];
    if (![c.wall, c.surface, c.raised, c.ink, c.mute].every((v) => typeof v === "string" && /^#[0-9a-f]{6}$/i.test(v))) return;
    const root = document.documentElement;
    for (const k of ["wall", "surface", "raised", "ink", "mute"] as const) root.style.setProperty(`--color-${k}`, c[k]);
    root.dataset.theme = luminance(c.surface) > 0.4 ? "light" : "dark";
  } catch {
    /* storage blocked: the account's look arrives a moment later anyway */
  }
}

/** Push a validated look into CSS custom properties (and the window-layout insets). */
export function applyAppearance(a: Appearance) {
  const root = document.documentElement;
  const set = (k: string, v: string) => root.style.setProperty(k, v);
  set("--color-wall", a.colors.wall);
  set("--color-canvas", a.colors.wall);
  set("--color-surface", a.colors.surface);
  set("--color-raised", a.colors.raised);
  set("--color-ink", a.colors.ink);
  set("--color-mute", a.colors.mute);
  // The old default grey (2.8:1) is lifted to a readable one; a chosen color stays.
  set("--color-faint", a.colors.faint.toLowerCase() === "#5d5d69" ? "#7c7c88" : a.colors.faint);
  set("--font-sans", FONT_STACKS[a.font] ?? FONT_STACKS.kestrel);
  set("--k-win-radius", `${a.radius}px`);
  // Windows are solid (no live blur: it's what made them lag). Glass only tints slightly.
  set("--k-win-bg", `rgb(${hexToRgb(a.colors.surface)})`);
  set("--k-win-blur", `blur(${Math.round(a.glass * 45)}px) saturate(${100 + Math.round(a.glass * 60)}%)`);
  // Window content is drawn a step larger than its 11–12px source sizes: 13px-class body on a
  // computer, bigger again for fingers (an iPad reads like an iPad, not a shrunk web page).
  const coarse = typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;
  const base = coarse ? 1.14 : 1.07;
  set("--k-content-zoom", String(+(base * a.fontScale * DENSITY[a.density]).toFixed(3)));
  root.dataset.wallpaper = a.wallpaper;
  // Paper and daylight (or any light custom look): hairlines and hovers flip to dark ink.
  root.dataset.theme = luminance(a.colors.surface) > 0.4 ? "light" : "dark";
  document.querySelector('meta[name="theme-color"]')?.setAttribute("content", a.colors.wall);
  try {
    localStorage.setItem(LAST_LOOK, JSON.stringify(a.colors));
  } catch {
    /* private window: no early paint next time, nothing else changes */
  }
  // A chat pinned on a computer is saved to the account: a phone or narrow window doesn't
  // keep its strip (that pushed the dock off a phone screen), like the drawer's own rule.
  const right = a.chat === "pinned" && typeof window !== "undefined" && window.innerWidth >= 1100 ? PINNED_CHAT_W : 0;
  set("--k-right-inset", `${right}px`);
  const changed = setLayoutInsets({ right, dock: a.dock !== "hidden" });
  // Windows make room for a pinned chat (and take the space back when it's unpinned).
  if (changed) useWindows.getState().fitToScreen();
  if (useSettings.getState().accent.toUpperCase() !== a.accent.toUpperCase()) useSettings.getState().setAccent(a.accent);
}

interface AppearanceState {
  appearance: Appearance;
  history: AppearanceChange[];
  error: string | null;
  loaded: boolean;
  load: () => Promise<void>;
  change: (patch: Partial<Appearance>, note?: string) => Promise<boolean>;
  undo: () => Promise<void>;
}

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

export const useAppearance = create<AppearanceState>()((set, get) => ({
  appearance: DEFAULT_APPEARANCE,
  history: [],
  error: null,
  loaded: false,
  load: async () => {
    if (!hasHost()) {
      applyAppearance(get().appearance);
      return;
    }
    try {
      const [appearance, history] = await Promise.all([appearanceApi.get(), appearanceApi.history()]);
      set({ appearance, history, error: null, loaded: true });
      applyAppearance(appearance);
    } catch (e) {
      set({ error: msg(e) });
    }
  },
  change: async (patch, note) => {
    if (!hasHost()) {
      set({ error: "Changing the look needs the Kestrel app or a Kestrel server — this is the browser preview." });
      return false;
    }
    try {
      const appearance = await appearanceApi.set(patch, note ?? "Changed in Settings");
      set({ appearance, error: null });
      applyAppearance(appearance);
      void appearanceApi.history().then((history) => set({ history }));
      return true;
    } catch (e) {
      set({ error: msg(e) });
      return false;
    }
  },
  undo: async () => {
    try {
      const appearance = await appearanceApi.undo();
      set({ appearance, error: null });
      applyAppearance(appearance);
      void appearanceApi.history().then((history) => set({ history }));
    } catch (e) {
      set({ error: msg(e) });
    }
  },
}));

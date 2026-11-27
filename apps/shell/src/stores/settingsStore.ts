import { create } from "zustand";
import { persist } from "zustand/middleware";

/**
 * Cosmetic, per-device preferences only. Anything security-relevant
 * (keys, tokens, permissions) lives in kestrel-core — never here.
 */
interface SettingsState {
  accent: string;
  grain: boolean;
  contours: boolean;
  glow: number; // 0..1 realm glow intensity
  reduceMotion: boolean;
  clock24: boolean;
  showSeconds: boolean;
  widgetPositions: Record<string, { x: number; y: number }>;
  setAccent: (hex: string) => void;
  set: (patch: Partial<Omit<SettingsState, "set" | "setAccent" | "setWidgetPosition">>) => void;
  setWidgetPosition: (id: string, pos: { x: number; y: number }) => void;
}

export const useSettings = create<SettingsState>()(
  persist(
    (set) => ({
      accent: "#FF5500",
      grain: true,
      contours: true,
      glow: 0.6,
      reduceMotion: false,
      clock24: false,
      showSeconds: false,
      widgetPositions: {},
      setAccent: (accent) => set({ accent }),
      set: (patch) => set(patch),
      setWidgetPosition: (id, pos) => set((s) => ({ widgetPositions: { ...s.widgetPositions, [id]: pos } })),
    }),
    { name: "kestrel.settings", version: 1 },
  ),
);

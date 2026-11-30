import { create } from "zustand";
import { persist } from "zustand/middleware";
import { safeMerge } from "../lib/persistSafe";
import { normalizeHex } from "../lib/color";
import type { ProviderId } from "@kestrel/protocols";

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
  /** Read chat replies aloud with the device's voice. */
  speakReplies: boolean;
  widgetPositions: Record<string, { x: number; y: number }>;
  /** Drawer model routing (not secret). */
  aiProvider: ProviderId;
  aiModels: Partial<Record<ProviderId, string>>;
  /** Auto: Kestrel picks the model for each step from the ones connected (server). */
  autoModel: boolean;
  setAiModel: (provider: ProviderId, model: string) => void;
  setAccent: (hex: string) => void;
  set: (patch: Partial<Omit<SettingsState, "set" | "setAccent" | "setWidgetPosition" | "setAiModel">>) => void;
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
      speakReplies: false,
      widgetPositions: {},
      // Everyone starts free: Kilo's free models need no key.
      aiProvider: "kilo",
      aiModels: { kilo: "kilo-auto/free" },
      autoModel: true,
      // Choosing a model by hand turns Auto off; Auto in the picker turns it back on.
      setAiModel: (provider, model) =>
        set((s) => ({ aiProvider: provider, aiModels: { ...s.aiModels, [provider]: model }, autoModel: false })),
      setAccent: (accent) => set({ accent }),
      set: (patch) => set(patch),
      setWidgetPosition: (id, pos) => set((s) => ({ widgetPositions: { ...s.widgetPositions, [id]: pos } })),
    }),
    {
      name: "kestrel.settings",
      version: 1,
      merge: (persisted, current) => {
        const m = safeMerge(persisted, current);
        return { ...m, accent: normalizeHex(m.accent) ?? current.accent, glow: Math.min(1, Math.max(0, Number(m.glow) || 0)) };
      },
    },
  ),
);

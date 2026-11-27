import { create } from "zustand";
import type { RoiUpdateEvent } from "@kestrel/protocols";

/** Fed by `kestrel:roi_update` events once the Context Engine lands (Sprint 2). */
interface RoiState extends RoiUpdateEvent {
  live: boolean;
  apply: (e: RoiUpdateEvent) => void;
}

export const useRoi = create<RoiState>()((set) => ({
  savedUsdMonth: 0,
  efficiencyMultiplier: 1,
  cacheHitPct: 0,
  live: false,
  apply: (e) => set({ ...e, live: true }),
}));

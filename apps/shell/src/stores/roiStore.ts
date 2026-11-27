import { create } from "zustand";
import { persist } from "zustand/middleware";
import { safeMerge } from "../lib/persistSafe";
import type { RoiUpdateEvent, TokenUsage } from "@kestrel/protocols";
import { cacheSavingsUsd } from "../lib/pricing";

/**
 * Live Token ROI. Fed by real `usage` blocks from every finished stream.
 * Sprint 2 moves the ledger into kestrel-core (`kestrel:roi_update`).
 */
interface RoiState extends RoiUpdateEvent {
  live: boolean;
  month: string;
  inputTokens: number;
  cachedTokens: number;
  outputTokens: number;
  record: (model: string, usage: TokenUsage) => void;
  apply: (e: RoiUpdateEvent) => void;
}

const monthKey = () => new Date().toISOString().slice(0, 7);

export const useRoi = create<RoiState>()(
  persist(
    (set, get) => ({
      savedUsdMonth: 0,
      efficiencyMultiplier: 1,
      cacheHitPct: 0,
      live: false,
      month: monthKey(),
      inputTokens: 0,
      cachedTokens: 0,
      outputTokens: 0,
      record: (model, u) => {
        const s = get();
        const fresh = s.month !== monthKey();
        const inputTokens = (fresh ? 0 : s.inputTokens) + u.inputTokens;
        const cachedTokens = (fresh ? 0 : s.cachedTokens) + u.cachedTokens;
        const outputTokens = (fresh ? 0 : s.outputTokens) + u.outputTokens;
        const promptTotal = inputTokens + cachedTokens;
        set({
          month: monthKey(),
          live: true,
          inputTokens,
          cachedTokens,
          outputTokens,
          savedUsdMonth: (fresh ? 0 : s.savedUsdMonth) + cacheSavingsUsd(model, u.cachedTokens),
          cacheHitPct: promptTotal ? (cachedTokens / promptTotal) * 100 : 0,
          efficiencyMultiplier: promptTotal ? promptTotal / (inputTokens + cachedTokens * 0.1) : 1,
        });
      },
      apply: (e) => set({ ...e, live: true }),
    }),
    { name: "kestrel.roi", version: 1, merge: (persisted, current) => safeMerge(persisted, current) },
  ),
);

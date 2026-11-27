import { create } from "zustand";
import type { Rect } from "../lib/layout";

/** Ghost rectangle shown while dragging a window toward a snap edge. */
export const useSnapPreview = create<{ rect: Rect | null; set: (rect: Rect | null) => void }>()((set) => ({
  rect: null,
  set: (rect) => set({ rect }),
}));

import { create } from "zustand";
import type { ForgedApp } from "@kestrel/protocols";
import { forge } from "../lib/host";
import { useShell } from "./shellStore";
import { useWindows } from "./windowStore";

/** Mirror of kestrel-core's forged_apps table. */
interface ForgeState {
  apps: ForgedApp[];
  load: () => Promise<ForgedApp[]>;
}

export const useForge = create<ForgeState>()((set) => ({
  apps: [],
  load: async () => {
    try {
      const apps = await forge.list();
      set({ apps });
      return apps;
    } catch {
      return [];
    }
  },
}));

/** Open (or focus) a forged app's window. */
/** When each built app was last opened on this device (a per-viewer convenience: the phone's
 * dock keeps the apps you use, not just the newest). */
export function lastOpened(name: string): number {
  try {
    return Number(JSON.parse(localStorage.getItem("kestrel.appOpened") ?? "{}")[name]) || 0;
  } catch {
    return 0;
  }
}

function markOpened(name: string) {
  try {
    const all = JSON.parse(localStorage.getItem("kestrel.appOpened") ?? "{}") as Record<string, number>;
    all[name] = Date.now();
    localStorage.setItem("kestrel.appOpened", JSON.stringify(all));
  } catch {
    /* private window: the dock falls back to newest first */
  }
}

export function openForged(name: string, find?: string) {
  markOpened(name);
  const app = useForge.getState().apps.find((a) => a.name === name);
  const wins = useWindows.getState();
  const existing = Object.values(wins.windows).find((w) => w.appId === "forged" && w.props.name === name);
  useShell.getState().setExpose(false);
  if (existing) {
    if (find) wins.setProps(existing.id, { ...existing.props, find, findAt: Date.now() });
    wins.focus(existing.id);
    return existing.id;
  }
  const props = find ? { name, find, findAt: Date.now() } : { name };
  return wins.open("forged", { title: app?.title ?? name, size: { w: 640, h: 480 }, singleton: false, props });
}

/** Messages between the shell and a sandboxed widget frame. */
export interface WidgetState {
  realm: { name: string; slug: string; color: string };
  accent: string;
  clock24: boolean;
  reduceMotion: boolean;
  agentStats: { agents: number; ghostTabs: number };
  roi: { savedUsdMonth: number; efficiencyMultiplier: number; live: boolean };
}

export type ToFrame = { type: "init"; name: string; source: string; state: WidgetState } | { type: "state"; state: WidgetState };

export type FromFrame =
  | { type: "ready" }
  | { type: "size"; w: number; h: number }
  | { type: "error"; message: string }
  | { type: "openApp"; id: string }
  | { type: "ask"; text: string };

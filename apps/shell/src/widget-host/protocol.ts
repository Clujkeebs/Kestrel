/** Messages between the shell and a sandboxed widget frame. */
export interface WidgetState {
  realm: { name: string; slug: string; color: string };
  accent: string;
  clock24: boolean;
  reduceMotion: boolean;
  agentStats: { agents: number; ghostTabs: number };
  roi: { savedUsdMonth: number; efficiencyMultiplier: number; live: boolean };
  /** The OS look, so widgets and apps match a light or dark palette. */
  look?: { theme: "light" | "dark"; surface: string; raised: string; ink: string; mute: string; faint: string };
}

export type ToFrame =
  | {
      type: "init";
      name: string;
      source: string;
      state: WidgetState;
      /** "app" = App Forge window: fill the frame and enable persistent storage. */
      mode?: "widget" | "app";
      /** App storage snapshot: key -> JSON text. */
      data?: Record<string, string>;
    }
  | { type: "state"; state: WidgetState }
  /** App storage changed outside the frame (an agent edited the app's data): the new snapshot. */
  | { type: "data"; data: Record<string, string> }
  /** A widget asked to read one of your apps' data (read-only): that app's snapshot. */
  | { type: "appData"; app: string; data: Record<string, string> }
  /** Spotlight opened this app on one entry: scroll to it and mark it for a moment. */
  | { type: "find"; text: string }
  /** On a phone's Today: fill this width (px) instead of sizing to the content. */
  | { type: "fill"; w: number };

export type FromFrame =
  | { type: "ready" }
  | { type: "size"; w: number; h: number }
  | { type: "error"; message: string }
  | { type: "openApp"; id: string }
  | { type: "ask"; text: string }
  /** An OS shortcut pressed while the frame has focus (modifier combos and F3 only). */
  | { type: "key"; key: string; code: string; ctrl: boolean; meta: boolean; shift: boolean; alt: boolean }
  /** App storage write (JSON text, or null to delete). The shell validates and Rust enforces limits. */
  | { type: "store"; key: string; value: string | null }
  /** Read one of your apps' data (widgets: read-only, by app name). */
  | { type: "readApp"; app: string }
  /** The widget shows nothing at all (no words, no pictures). */
  | { type: "blank"; blank: boolean }
  /** The words the widget shows now (so an agent can check what it really renders). */
  | { type: "text"; text: string };

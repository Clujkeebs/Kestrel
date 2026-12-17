import type { ComponentType, LazyExoticComponent } from "react";
import type { LucideIcon } from "lucide-react";

export type AppId =
  | "terminal"
  | "files"
  | "docs"
  | "mission-control"
  | "ghost-tab"
  | "app-forge"
  | "browser"
  | "vault"
  | "forged"
  | "routines"
  | "meetings"
  | "setup";

export interface AppProps {
  windowId: string;
  props: Record<string, unknown>;
}

export interface AppDef {
  id: AppId;
  name: string;
  /** One-line description used by Spotlight. */
  blurb: string;
  icon: LucideIcon;
  /** Loaded on first open (its own chunk), so the desktop appears fast. */
  component?: ComponentType<AppProps> | LazyExoticComponent<ComponentType<AppProps>>;
  /** Apps with a custom launch behaviour (e.g. Mission Control toggles Exposé). */
  launch?: () => void;
  size: { w: number; h: number };
  minSize: { w: number; h: number };
  singleton: boolean;
  /** Sprint in which the real app ships; renders the install-pending view until then. */
  arrivesIn?: string;
  keywords?: string[];
  /** Not launchable directly (e.g. the host window for forged apps). */
  hidden?: boolean;
}

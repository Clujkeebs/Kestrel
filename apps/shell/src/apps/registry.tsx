import {
  AlarmClock,
  AudioLines,
  Sparkles,
  FileText,
  FolderOpen,
  Ghost,
  Globe,
  Hammer,
  LayoutGrid,
  Settings2,
  SquareTerminal,
} from "lucide-react";
import type { AppDef, AppId } from "./types";
import { useShell } from "../stores/shellStore";
import { lazy } from "react";

// Each app is its own chunk, fetched the first time it opens.
const TerminalWindow = lazy(() => import("../windows/TerminalWindow").then((m) => ({ default: m.TerminalWindow })));
const DocsWindow = lazy(() => import("../windows/DocsWindow").then((m) => ({ default: m.DocsWindow })));
const FilesWindow = lazy(() => import("../windows/FilesWindow").then((m) => ({ default: m.FilesWindow })));
const GhostTabStudio = lazy(() => import("../windows/GhostTabStudio").then((m) => ({ default: m.GhostTabStudio })));
const VaultSettingsWindow = lazy(() => import("../windows/VaultSettingsWindow").then((m) => ({ default: m.VaultSettingsWindow })));
const BrowserWindow = lazy(() => import("../windows/BrowserWindow").then((m) => ({ default: m.BrowserWindow })));
const AppForgeWindow = lazy(() => import("../windows/AppForgeWindow").then((m) => ({ default: m.AppForgeWindow })));
const ForgedAppWindow = lazy(() => import("../windows/ForgedAppWindow").then((m) => ({ default: m.ForgedAppWindow })));
const RoutinesWindow = lazy(() => import("../windows/RoutinesWindow").then((m) => ({ default: m.RoutinesWindow })));
const MeetingsWindow = lazy(() => import("../windows/MeetingsWindow").then((m) => ({ default: m.MeetingsWindow })));
const SetupAssistant = lazy(() => import("../windows/SetupAssistant").then((m) => ({ default: m.SetupAssistant })));

// Once the desktop is up and idle, fetch every app's code so a window opens straight to its
// content (no "Opening…" frame). The Terminal (the biggest) comes last.
if (typeof window !== "undefined") {
  const warm = () =>
    [
      () => import("../windows/FilesWindow"),
      () => import("../windows/RoutinesWindow"),
      () => import("../windows/AppForgeWindow"),
      () => import("../windows/ForgedAppWindow"),
      () => import("../windows/VaultSettingsWindow"),
      () => import("../windows/DocsWindow"),
      () => import("../windows/MeetingsWindow"),
      () => import("../windows/BrowserWindow"),
      () => import("../windows/GhostTabStudio"),
      () => import("../windows/TerminalWindow"),
    ].reduce(
      (p, load) =>
        p.then(() =>
          load().then(
            () => undefined,
            () => undefined,
          ),
        ),
      Promise.resolve(),
    );
  const idle = (window as unknown as { requestIdleCallback?: (f: () => void, o?: object) => void }).requestIdleCallback;
  window.setTimeout(() => (idle ? idle(() => void warm(), { timeout: 6000 }) : void warm()), 6000);
}

/** Fetch every app's code once the desktop is up, so the first open is instant. */
export function preloadApps() {
  const all = [
    () => import("../windows/TerminalWindow"),
    () => import("../windows/DocsWindow"),
    () => import("../windows/FilesWindow"),
    () => import("../windows/GhostTabStudio"),
    () => import("../windows/VaultSettingsWindow"),
    () => import("../windows/BrowserWindow"),
    () => import("../windows/AppForgeWindow"),
    () => import("../windows/ForgedAppWindow"),
    () => import("../windows/RoutinesWindow"),
    () => import("../windows/MeetingsWindow"),
    () => import("../windows/SetupAssistant"),
  ];
  for (const load of all) void load().catch(() => {});
}

/**
 * Every app the shell can launch. Order here is Dock order.
 * Apps without a `component` render the honest install-pending view.
 */
export const APPS: Record<AppId, AppDef> = {
  terminal: {
    id: "terminal",
    name: "Terminal",
    blurb: "Kestrel shell — commands, realms, windows",
    icon: SquareTerminal,
    component: TerminalWindow,
    size: { w: 720, h: 460 },
    minSize: { w: 420, h: 240 },
    singleton: false,
    keywords: ["shell", "console", "cli", "command"],
  },
  files: {
    id: "files",
    name: "Files",
    blurb: "Browse, preview and open your files",
    icon: FolderOpen,
    component: FilesWindow,
    size: { w: 920, h: 580 },
    minSize: { w: 560, h: 320 },
    singleton: false,
    keywords: ["finder", "explorer", "folders", "documents", "downloads", "disk"],
  },
  docs: {
    id: "docs",
    name: "Docs",
    blurb: "Local-first markdown workspace",
    icon: FileText,
    component: DocsWindow,
    size: { w: 900, h: 600 },
    minSize: { w: 520, h: 320 },
    singleton: true,
    keywords: ["notes", "markdown", "write", "editor"],
  },
  "mission-control": {
    id: "mission-control",
    name: "Mission Control",
    blurb: "See every window at once",
    icon: LayoutGrid,
    launch: () => useShell.getState().setExpose(!useShell.getState().exposeOpen),
    size: { w: 0, h: 0 },
    minSize: { w: 0, h: 0 },
    singleton: true,
    keywords: ["expose", "overview", "windows", "agents"],
  },
  "ghost-tab": {
    id: "ghost-tab",
    name: "Web Recorder",
    blurb: "Background browser tabs: read pages, run saved web routines, watch them live",
    icon: Ghost,
    component: GhostTabStudio,
    size: { w: 1080, h: 640 },
    minSize: { w: 720, h: 420 },
    singleton: true,
    keywords: ["automation", "browser", "scrape", "recipe", "web", "mcp"],
  },
  routines: {
    id: "routines",
    name: "Routines",
    blurb: "Scheduled recipes and agent tasks — here, or on Metal 24/7",
    icon: AlarmClock,
    component: RoutinesWindow,
    size: { w: 820, h: 560 },
    minSize: { w: 520, h: 360 },
    singleton: true,
    keywords: ["schedule", "cron", "automation", "daily", "metal", "runner", "background"],
  },
  meetings: {
    id: "meetings",
    name: "Meetings",
    blurb: "Take notes in a meeting: live transcript, then a summary and tasks",
    icon: AudioLines,
    component: MeetingsWindow,
    size: { w: 820, h: 560 },
    minSize: { w: 420, h: 360 },
    singleton: true,
    keywords: ["meeting", "notes", "notetaker", "transcript", "record", "call", "minutes", "dictation"],
  },
  "app-forge": {
    id: "app-forge",
    name: "My Apps",
    blurb: "Describe a tool and Kestrel builds it as an app with its own window",
    icon: Hammer,
    component: AppForgeWindow,
    size: { w: 760, h: 520 },
    minSize: { w: 480, h: 360 },
    singleton: true,
    keywords: ["generate", "build", "make", "create", "app", "tool"],
  },
  setup: {
    id: "setup",
    name: "Setup Assistant",
    blurb: "Connect a model, set the safety dial, try a first task",
    icon: Sparkles,
    component: SetupAssistant,
    size: { w: 680, h: 520 },
    minSize: { w: 560, h: 460 },
    singleton: true,
    keywords: ["setup", "onboarding", "welcome", "start", "first run", "connect model"],
  },
  forged: {
    id: "forged",
    name: "App",
    blurb: "An app you asked Kestrel to build",
    icon: Hammer,
    component: ForgedAppWindow,
    size: { w: 640, h: 480 },
    minSize: { w: 320, h: 240 },
    singleton: false,
    hidden: true,
  },
  browser: {
    id: "browser",
    name: "Browser",
    blurb: "A real browser. Sign in once; your agents use the same sessions",
    icon: Globe,
    component: BrowserWindow,
    size: { w: 960, h: 600 },
    minSize: { w: 420, h: 360 },
    singleton: true,
    keywords: ["web", "chromium", "tabs", "internet", "website", "sign in", "login"],
  },
  vault: {
    id: "vault",
    name: "Settings",
    blurb: "Account, AI models, passwords & cards, spaces, look",
    icon: Settings2,
    component: VaultSettingsWindow,
    size: { w: 820, h: 560 },
    minSize: { w: 560, h: 380 },
    singleton: true,
    keywords: ["settings", "preferences", "keys", "api", "accent", "theme", "realms", "vault"],
  },
};

export const DOCK_ORDER: AppId[] = ["browser", "files", "docs", "meetings", "app-forge", "routines", "terminal"];
export const DOCK_SYSTEM: AppId[] = ["vault"];

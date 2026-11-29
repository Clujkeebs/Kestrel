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
import { TerminalWindow } from "../windows/TerminalWindow";
import { DocsWindow } from "../windows/DocsWindow";
import { FilesWindow } from "../windows/FilesWindow";
import { GhostTabStudio } from "../windows/GhostTabStudio";
import { VaultSettingsWindow } from "../windows/VaultSettingsWindow";
import { BrowserWindow } from "../windows/BrowserWindow";
import { AppForgeWindow } from "../windows/AppForgeWindow";
import { ForgedAppWindow } from "../windows/ForgedAppWindow";
import { RoutinesWindow } from "../windows/RoutinesWindow";
import { MeetingsWindow } from "../windows/MeetingsWindow";
import { SetupAssistant } from "../windows/SetupAssistant";
import { useShell } from "../stores/shellStore";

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
    name: "Kestrel Docs",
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
    name: "Ghost-Tab Studio",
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
    name: "Vault & Settings",
    blurb: "Providers, realms, appearance",
    icon: Settings2,
    component: VaultSettingsWindow,
    size: { w: 820, h: 560 },
    minSize: { w: 560, h: 380 },
    singleton: true,
    keywords: ["settings", "preferences", "keys", "api", "accent", "theme", "realms"],
  },
};

export const DOCK_ORDER: AppId[] = ["terminal", "files", "docs", "mission-control", "ghost-tab", "routines", "app-forge", "browser"];
export const DOCK_SYSTEM: AppId[] = ["vault"];

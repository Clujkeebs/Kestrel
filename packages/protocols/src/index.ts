/**
 * @kestrel/protocols — the single source of truth for every message that
 * crosses the Rust <-> TypeScript boundary. Mirror of Blueprint §19.
 *
 * Rule: if a command or event is not declared here, the shell must not use it.
 */

/** Tauri `invoke` command names (UI -> Rust). */
export const Commands = {
  /** Sprint 0 — host snapshot for About / neofetch. */
  bootInfo: "kestrel_boot_info",
  /** Sprint 1 — vault + gateway (declared now, wired later). */
  vaultSetKey: "vault_set_key",
  vaultStatus: "vault_status",
  vaultDeleteKey: "vault_delete_key",
  gatewayListModels: "gateway_list_models",
  chatStreamStart: "chat_stream_start",
  chatStreamCancel: "chat_stream_cancel",
  /** Sprint 2 — realms. */
  realmCreate: "realm_create",
  realmList: "realm_list",
  realmUpdate: "realm_update",
  realmDelete: "realm_delete",
  realmMessages: "realm_messages",
  realmClear: "realm_clear",
  /** Sprint 3 — Live Mutation Engine (widgets are created by the agent's create_widget tool). */
  widgetList: "widget_list",
  widgetRemove: "widget_remove",
  /** What a widget shows on screen (its words), reported by the device that rendered it. */
  widgetRendered: "widget_rendered",
  mutationRevertLast: "mutation_revert_last",
  mutationHistory: "mutation_history",
  mutationDetail: "mutation_detail",
  mutationUndo: "mutation_undo",
  /** Real terminal sessions. */
  ptySpawn: "pty_spawn",
  ptyWrite: "pty_write",
  ptyResize: "pty_resize",
  ptyKill: "pty_kill",
  /** Files app (confined to the home folder; deletes go to the Trash). */
  filesPlaces: "files_places",
  filesList: "files_list",
  filesPreview: "files_preview",
  filesMkdir: "files_mkdir",
  filesRename: "files_rename",
  filesTrash: "files_trash",
  filesUntrash: "files_untrash",
  filesOpen: "files_open",
  /** Save an uploaded file into a home folder (default "Context"). Never overwrites. */
  filesUpload: "files_upload",
  /** Passwords and cards: masked entries only ({@link WalletEntry}). */
  walletList: "wallet_list",
  /** Ids of saved logins whose password is in a known data breach (only a 5-character hash prefix leaves the device). */
  walletBreached: "wallet_breached",
  walletSaveLogin: "wallet_save_login",
  walletSaveCard: "wallet_save_card",
  walletDelete: "wallet_delete",
  /** Saved items that may fill on the Browser's open page. */
  walletForPage: "wallet_for_page",
  /** Type one saved item into the Browser's open page (Rust does the typing). */
  walletFill: "wallet_fill",
  /** A login's password for its owner (a server checks the account password first). */
  walletReveal: "wallet_reveal",
  /** Logins from a Chrome / 1Password / Bitwarden CSV export → {@link WalletImportResult}. */
  walletImport: "wallet_import",
  /** A new random password, made in Rust. */
  walletGenerate: "wallet_generate",
  /** A login just typed into the Browser, waiting for "Save password?" → {@link WalletLoginOffer} | null. */
  walletLoginOffer: "wallet_login_offer",
  /** A saved login's current two-step code → {@link WalletCode}. */
  walletCode: "wallet_code",
  /** Type that code into the Browser page (its own site only). */
  walletFillCode: "wallet_fill_code",
  /** Save or dismiss that login. */
  walletAnswerLoginOffer: "wallet_answer_login_offer",
  /** Desktop ⇄ Kestrel Cloud: sign in to your server and trade encrypted sync snapshots. */
  cloudStatus: "cloud_status",
  cloudConnect: "cloud_connect",
  cloudSyncNow: "cloud_sync_now",
  cloudDisconnect: "cloud_disconnect",
  /** Ghost-Tabs (Sprint 4). */
  ghostStatus: "ghost_status",
  ghostRecipes: "ghost_recipes",
  ghostRecipeDelete: "ghost_recipe_delete",
  ghostRun: "ghost_run",
  ghostBrowse: "ghost_browse",
  ghostStop: "ghost_stop",
  ghostWindowOpen: "ghost_window_open",
  ghostWindowClose: "ghost_window_close",
  ghostRecipeSave: "ghost_recipe_save",
  /** Agent teams: specialists with a role, tool groups and an optional model. */
  teamList: "team_list",
  teamSave: "team_save",
  teamDelete: "team_delete",
  /** Rule cards: the operator's limits (kestrel-core::rules). Only the operator activates them. */
  rulesList: "rules_list",
  rulesSetStatus: "rules_set_status",
  rulesDelete: "rules_delete",
  rulesSetSpending: "rules_set_spending",
  /** The OS's look and layout as validated data (kestrel-core::appearance). */
  appearanceGet: "appearance_get",
  appearanceSet: "appearance_set",
  appearanceUndo: "appearance_undo",
  appearanceHistory: "appearance_history",
  /** Docs app: documents stored in kestrel-core, so they follow the account. */
  docsList: "docs_list",
  docsSave: "docs_save",
  docsDelete: "docs_delete",
  /** Tasks: the to-do list on the Today screen (agents add with add_task). */
  taskList: "task_list",
  taskAdd: "task_add",
  taskEdit: "task_edit",
  taskDone: "task_done",
  taskDelete: "task_delete",
  /** Remote control of a sign-in/recording window running headless (on a server). */
  ghostRemoteFrame: "ghost_remote_frame",
  ghostRemoteInput: "ghost_remote_input",
  /** App Forge (Sprint 7): generated mini-apps, sandboxed, with brokered storage. */
  forgeList: "forge_list",
  forgeUndo: "forge_undo",
  forgeRemove: "forge_remove",
  forgeData: "forge_data",
  forgeDataSet: "forge_data_set",
  /** Monthly token budget per realm (enforced in Rust; local models exempt). */
  realmBudget: "realm_budget",
  realmBudgetSet: "realm_budget_set",
  /** Hash-chained audit log of every agent action. */
  auditList: "audit_list",
  auditVerify: "audit_verify",
  /** Spotlight search: files (home, by name) + this realm's chats and memory. */
  searchAll: "search_all",
  /** MCP host: local Model Context Protocol servers whose tools agents may use. */
  mcpList: "mcp_list",
  mcpSave: "mcp_save",
  mcpRemove: "mcp_remove",
  mcpReconnect: "mcp_reconnect",
  /** Remote connector sign-in (OAuth): returns the page to open. */
  mcpOauthStart: "mcp_oauth_start",
  /** The connector catalog, and adding one from it in one step. */
  connectorCatalog: "connector_catalog",
  connectorAdd: "connector_add",
  /** Server: "Sign in with OpenRouter" (one account for Claude, GPT, Gemini…): the page to open. */
  openrouterSignin: "openrouter_signin",
  /** Routines: scheduled recipes/prompts on this computer or on Metal (kestrel-runner). */
  routineList: "routine_list",
  /** Email triggers for routines: one mailbox (IMAP, app password in the vault). */
  /** This account's Claude connector address token (MCP at /v1/mcp/<token>). */
  connectorToken: "connector_token",
  /** Bring in a Claude data export (.zip or conversations.json, base64): chats become searchable, memories saved. */
  claudeImport: "claude_import",
  /** Server: replies still being written (request id, space, text so far). */
  chatLive: "chat_live",
  /** This month's use per model (tokens, and cost at list prices when known). */
  usageMonth: "usage_month",
  /** Is this account set up (the setup guide finished, or things already built)? */
  onboardingState: "onboarding_state",
  onboardingSet: "onboarding_set",
  /** Server: the device's IANA time zone, so schedules follow the person, not the server. */
  setTimezone: "set_timezone",
  /** The same, in pieces, for exports over the upload limit (server). */
  claudeImportPart: "claude_import_part",
  /** The initiative engine: Kestrel works on your goals on its own every few hours. */
  initiativeStatus: "initiative_status",
  initiativeSet: "initiative_set",
  initiativeRunNow: "initiative_run_now",
  /** A "Needs you" item was handled: it leaves Today. Args: { id, text }. */
  initiativeResolve: "initiative_resolve",
  /** Calendars by their private iCal link (read-only; the link lives in the vault). */
  calendarList: "calendar_list",
  calendarAdd: "calendar_add",
  calendarRemove: "calendar_remove",
  calendarEvents: "calendar_events",
  mailStatus: "mail_status",
  mailConnect: "mail_connect",
  mailDisconnect: "mail_disconnect",
  /** Email sending: one SMTP account (address + app password in the vault). Agents send with it only after a yes. */
  mailSendStatus: "mail_send_status",
  mailSendConnect: "mail_send_connect",
  mailSendDisconnect: "mail_send_disconnect",
  /** Stripe: the operator's own secret key (vault only) for payment links. UI sees { hasKey, masked }. */
  stripeStatus: "stripe_status",
  stripeConnect: "stripe_connect",
  stripeDisconnect: "stripe_disconnect",
  routineSave: "routine_save",
  routineDelete: "routine_delete",
  routineRunNow: "routine_run_now",
  /** Updates: check GitHub Releases; download + SHA256SUMS-verify in Rust. */
  updateCheck: "update_check",
  updateInstall: "update_install",
  /** Encrypted folder sync (Sprint 5). */
  syncStatus: "sync_status",
  syncSetFolder: "sync_set_folder",
  syncSetPassphrase: "sync_set_passphrase",
  syncForgetPassphrase: "sync_forget_passphrase",
  syncNow: "sync_now",
  /** `.seed` export / import (Sprint 7). */
  seedExport: "seed_export",
  seedPreview: "seed_preview",
  seedImport: "seed_import",
  /** Long-term realm memory. */
  memoryList: "memory_list",
  memoryAdd: "memory_add",
  memoryForget: "memory_forget",
  memoryPin: "memory_pin",
  /** Semantic recall (opt-in embeddings on top of FTS5). */
  memorySemanticStatus: "memory_semantic_status",
  memorySemanticSet: "memory_semantic_set",
  memorySemanticIndex: "memory_semantic_index",
  /** Agent approvals (autonomy dial). */
  approvalRespond: "approval_respond",
  /** Always-on safety. */
  killSwitchTrigger: "kill_switch_trigger",
} as const;

/** Tauri event names (Rust -> UI). */
export const Events = {
  token: "kestrel:token",
  roiUpdate: "kestrel:roi_update",
  ptyOutput: "kestrel:pty",
  tool: "kestrel:tool",
  widgetsChanged: "kestrel:widgets",
  /** The task list changed (an agent added or ticked off a task). */
  tasks: "kestrel:tasks",
  /** Forged apps changed. `open: true` = the agent just forged one; open it. */
  apps: "kestrel:apps",
  /** An agent changed the data inside an app (open app windows reload their data). */
  appData: "kestrel:app-data",
  /** A routine finished on this computer. */
  routine: "kestrel:routine",
  /** The initiative engine finished a run (payload: InitiativeEntry). */
  initiative: "kestrel:initiative",
  /** A newer release was found by the launch-time check. */
  update: "kestrel:update",
  /** A sync round finished (manual or the 5-minute background timer). */
  sync: "kestrel:sync",
  ghost: "kestrel:ghost",
  /** The base agent set up or changed a specialist: reload team_list. */
  team: "kestrel:team",
  /** An agent proposed a rule card (a draft waiting for approval): reload rules_list. */
  rules: "kestrel:rules",
  /** The look changed (an agent used set_appearance): reload it with appearance_get. */
  appearance: "kestrel:appearance",
  /** An agent created a realm (create_realm): reload realm_list. */
  realms: "kestrel:realms",
  approval: "kestrel:approval",
  ptyExit: "kestrel:pty_exit",
} as const;

export interface BootInfo {
  coreVersion: string;
  os: string;
  arch: string;
  family: string;
  bootedAtMs: number;
  uptimeMs: number;
}

export type ProviderId = "anthropic" | "openai" | "google" | "xai" | "kilo" | "openrouter" | "ollama";

/** `vault_status` never returns raw keys — only presence + a masked preview. */
export interface VaultProviderStatus {
  provider: ProviderId;
  hasKey: boolean;
  masked: string | null;
  /** Ollama only: endpoint URL (not a secret). */
  endpoint: string | null;
  /** Set when the OS keychain could not be read. */
  error: string | null;
}

export interface VaultSetKeyResult {
  ok: boolean;
  masked: string;
}

export interface ChatMessageParam {
  role: "user" | "assistant";
  content: string;
}

/** History is assembled in Rust from this realm's rows only. */
export interface ChatStartArgs {
  requestId: string;
  realmId: string;
  provider: ProviderId;
  model: string;
  text: string;
  /** Talk to a specialist on the team (TeamAgent.id) instead of the base agent. */
  agentId?: string | null;
  /** The operator's day on their device, e.g. "Sunday, 2026-11-29 (America/Los_Angeles)". */
  localDay?: string;
  /** Auto: pick the model for each step from the ones connected (Kestrel on a server). */
  auto?: boolean;
}

export interface StoredMessage {
  id: number;
  role: "user" | "assistant";
  content: string;
  provider: string | null;
  model: string | null;
  status: "done" | "error" | "stopped";
  error: string | null;
  usage: TokenUsage | null;
  at: number;
  /** The steps the reply took, in their final state (kept so a reload shows them). */
  tools?: { name: string; summary: string; status: "done" | "error" | "denied"; output?: string }[];
}

export interface RealmPatch {
  name?: string;
  systemRules?: string;
  accentColor?: string;
  defaultBrainModel?: string;
  defaultHandsModel?: string;
  autonomy?: Autonomy;
}

export interface KillSwitchResult {
  streamsCancelled: number;
}

export interface TokenUsage {
  inputTokens: number;
  cachedTokens: number;
  outputTokens: number;
}

export interface TokenEvent {
  requestId: string;
  delta: string;
  done: boolean;
  usage?: TokenUsage;
  /** Present on the final event when the stream failed or was stopped. */
  error?: string;
}

export interface RoiUpdateEvent {
  savedUsdMonth: number;
  efficiencyMultiplier: number;
  cacheHitPct: number;
}

export interface Realm {
  id: string;
  name: string;
  slug: string;
  systemRules: string;
  defaultBrainModel: string;
  defaultHandsModel: string;
  accentColor: string;
  /** Agent autonomy dial, enforced in Rust. */
  autonomy: Autonomy;
}

export type Autonomy = "ask_always" | "ask_risky" | "autopilot";
export type Risk = "read" | "create" | "modify" | "high";

export interface ToolEvent {
  requestId: string;
  callId: string;
  name: string;
  summary: string;
  risk: Risk;
  /** `skipped`: turned back before it ran; the shell drops the step. */
  status: "running" | "awaiting" | "done" | "error" | "denied" | "skipped";
  output: string | null;
}

export interface ApprovalRequest {
  requestId: string;
  approvalId: string;
  callId: string;
  name: string;
  summary: string;
  detail: string;
  risk: Risk;
  /** For money actions: the price, shown before approving ("$20.00 / month"). */
  cost?: string | null;
}

export interface PtyOutputEvent {
  id: number;
  data: string;
}

export interface PtyExitEvent {
  id: number;
  code: number | null;
}

export interface FileEntry {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
  modifiedMs: number;
  hidden: boolean;
}

export interface FileListing {
  path: string;
  parent: string | null;
  entries: FileEntry[];
  truncated: boolean;
}

export interface FilePlace {
  name: string;
  path: string;
}

export interface FilePreview {
  path: string;
  size: number;
  text: string | null;
  reason: string | null;
}

export type MemoryKind = "fact" | "preference" | "note";

export interface MemoryItem {
  id: number;
  kind: MemoryKind;
  content: string;
  pinned: boolean;
  /** "operator" or "agent" */
  source: string;
  updatedAt: number;
}

export interface GeneratedWidget {
  name: string;
  source: string;
  prompt: string;
  version: number;
  updatedAt: number;
}

export interface Mutation {
  id: number;
  widget: string;
  action: "created" | "updated" | "removed";
  prompt: string;
  status: "applied" | "reverted";
  createdAt: number;
}

export type GhostStep =
  | { action: "goto"; url: string }
  | { action: "click"; selector: string }
  | { action: "type"; selector: string; text: string }
  | { action: "press"; key: string }
  | { action: "wait"; selector?: string | null; ms?: number | null }
  | { action: "extract"; name: string; selector: string; attr?: string | null; all?: boolean };

export interface GhostRecipe {
  id: number;
  name: string;
  description: string;
  domain: string;
  inputSchema: { properties?: Record<string, unknown> };
  steps: GhostStep[];
  version: number;
  updatedAt: number;
  risk: Risk;
}

export interface GhostEvent {
  id: string;
  realmId: string;
  label: string;
  /** "offer": a login was typed into a realm's Browser (url = site, title = username). */
  status: "running" | "done" | "error" | "stopped" | "offer";
  step: number;
  total: number;
  url: string | null;
  title: string | null;
  /** base64 JPEG Peek frame */
  frame: string | null;
  detail: string | null;
}

/** A snapshot of a remote (headless) browser window: JPEG + where it is. */
export interface GhostRemoteFrame {
  /** JPEG, base64. */
  frame: string;
  url: string;
  title: string;
  /** Viewport in CSS pixels; taps are sent in these coordinates. */
  width: number;
  height: number;
}

/** One operator input for a remote browser window. */
export type GhostRemoteInput =
  | { kind: "click"; x: number; y: number }
  | { kind: "type"; text: string }
  | {
      kind: "key";
      key:
        | "Enter"
        | "Tab"
        | "Escape"
        | "Backspace"
        | "Delete"
        | "ArrowDown"
        | "ArrowUp"
        | "ArrowLeft"
        | "ArrowRight"
        | "Home"
        | "End"
        | "PageUp"
        | "PageDown"
        /** Ctrl/⌘ shortcuts in the page's field: select all, undo, redo. */
        | "SelectAll"
        | "Undo"
        | "Redo";
    }
  | { kind: "scroll"; dy: number }
  | { kind: "back" }
  | { kind: "forward" }
  | { kind: "navigate"; url: string }
  /** Fit the page to the viewer's window (CSS pixels) so it fills it. */
  | { kind: "resize"; width: number; height: number; scale?: number };

export type ToolGroup = "files" | "shell" | "web" | "memory" | "build" | "routines" | "rules" | "look" | "team" | "connectors";

/** The built-in setup guide that runs a new operator's first conversation (`ChatStartArgs.agentId`). */
export const SETUP_AGENT_ID = "kestrel-setup";

/** A specialist on the operator's Kestrel team. */
export interface TeamAgent {
  id: string;
  name: string;
  role: string;
  tools: ToolGroup[];
  provider: string;
  model: string;
  createdAt: number;
}

/** One rule card. `reads` is Kestrel's deterministic plain-language reading of `rule`. */
export interface RuleCard {
  id: string;
  title: string;
  status: "draft" | "active" | "off";
  reads: string;
  createdAt: number;
  rule: {
    when: string[];
    realm?: string | null;
    require: { field: string; op: string; value: unknown }[];
    onViolation: "ask" | "block";
    onMatch?: "allow" | "ask" | "block" | null;
  };
}

export type AppearanceFont = "kestrel" | "system" | "serif" | "rounded" | "mono";

/** How the OS looks and is laid out. Validated in Rust (contrast, ranges) before it applies. */
export interface Appearance {
  palette: string;
  colors: { wall: string; surface: string; raised: string; ink: string; mute: string; faint: string };
  accent: string;
  font: AppearanceFont;
  fontScale: number;
  radius: number;
  density: "compact" | "comfortable" | "roomy";
  glass: number;
  wallpaper: "glow" | "contours" | "solid" | "grid";
  chat: "drawer" | "pinned";
  dock: "bottom" | "hidden";
}

export interface AppearanceChange {
  id: number;
  note: string;
  createdAt: number;
}

/** A to-do on the Today screen. `due` is "YYYY-MM-DD" or "". */
/** One run of the initiative engine (Kestrel working on its own). */
export interface InitiativeEntry {
  id: number;
  at: number;
  realmId: string;
  status: "ok" | "needs_you" | "error";
  done: string[];
  needs: string[];
  report: string;
}

export interface InitiativeStatus {
  enabled: boolean;
  nextAt: number | null;
  running: boolean;
  entries: InitiativeEntry[];
  /** What routines did in the last day (newest first). */
  routineRuns: { id: string; name: string; at: number; status: string; summary: string }[];
  /** It has open tasks or memory to work from. */
  hasContext?: boolean;
}

export interface Task {
  id: string;
  realmId: string;
  title: string;
  notes: string;
  due: string;
  source: "you" | "agent";
  createdAt: number;
  doneAt: number | null;
}

/** A Docs app document (Markdown). The title is derived from the first line. */
export interface StoredDoc {
  id: string;
  title: string;
  body: string;
  updatedAt: number;
}

export interface GhostStatus {
  browser: string | null;
  active: number;
}

/** Counts of what the `.seed` exporter scrubbed. */
export interface SeedScrubReport {
  secrets: number;
  emails: number;
  phones: number;
  typedValues: number;
}

export interface SeedExportResult {
  path: string;
  report: SeedScrubReport;
  realms: number;
  widgets: number;
  recipes: number;
}

/** What a `.seed` will (preview) or did (import) add. Nothing existing is ever overwritten. */
export interface SeedPlan {
  name: string;
  author: string;
  description: string;
  accent: string | null;
  realms: string[];
  widgets: string[];
  recipes: string[];
  apps: string[];
  /** Agent team members. */
  team: string[];
  /** Rule cards (they arrive as drafts to approve). */
  rules: string[];
  /** Routines (they arrive paused; switch each on in Routines). */
  routines?: string[];
  skipped: string[];
}

/** One widget change with both sides of its source (history viewer). */
export interface MutationDetail {
  mutation: Mutation;
  before: string | null;
  after: string | null;
}

export interface SyncPeer {
  deviceId: string;
  deviceName: string;
  exportedAt: number;
}

/** The passphrase itself never crosses IPC — only whether one is in the keychain. */
export interface SyncInfo {
  deviceId: string;
  deviceName: string;
  folder: string | null;
  lastSyncAt: number | null;
  peers: SyncPeer[];
  hasPassphrase: boolean;
}

export interface SyncMergeReport {
  realms: number;
  messages: number;
  memory: number;
  widgets: number;
  recipes: number;
  apps: number;
  deleted: number;
  rejected: string[];
}

export interface SyncOutcome {
  merged: SyncMergeReport;
  peers: SyncPeer[];
  problems: string[];
  wrote: string;
  at: number;
}

export type EmbedProvider = "off" | "ollama" | "openai" | "google";

export interface SemanticStatus {
  provider: EmbedProvider;
  model: string | null;
  indexed: number;
  total: number;
}

export interface ForgedApp {
  name: string;
  title: string;
  blurb: string;
  source: string;
  prompt: string;
  version: number;
  canUndo: boolean;
  updatedAt: number;
}

export interface UpdateInfo {
  current: string;
  latest: string;
  newer: boolean;
  notes: string;
  publishedAt: string;
  pageUrl: string;
  assetName: string | null;
  assetUrl: string | null;
  assetSize: number | null;
  /** null = the release can't be verified yet, so Kestrel won't download it. */
  sumsUrl: string | null;
}

export type RoutineKind = "recipe" | "prompt";
export type RoutineRunner = "desktop" | "metal";
export type RoutineStatus = "" | "ok" | "error" | "needs_you";

/** A connected calendar (its private link stays in the vault). */
export interface CalendarFeed {
  name: string;
  addedAt: number;
}

export interface CalendarEvent {
  calendar: string;
  title: string;
  start: number;
  end: number;
  allDay: boolean;
  location: string;
}

export interface CalendarEvents {
  events: CalendarEvent[];
  /** Calendars that couldn't be read just now, with why. */
  errors: string[];
}

/** The mailbox email triggers read (never the password). */
export interface MailStatus {
  connected: boolean;
  user: string;
  host: string;
  lastCheck: number | null;
  lastError: string;
}

/** The account agents send email from (never the password). Args to connect: { address, password, host?, port? }. */
export interface MailSendStatus {
  connected: boolean;
  address: string;
  host: string;
  port: number;
}

/** The Stripe key agents make payment links with: only whether it's set and its masked form. */
export interface StripeStatus {
  hasKey: boolean;
  masked: string;
  /** A live key takes real payments; a test key only test cards. */
  live: boolean;
}

export interface Routine {
  id: string;
  realmId: string;
  name: string;
  kind: RoutineKind;
  /** Recipe name, or the prompt. */
  target: string;
  inputs: Record<string, string>;
  /** "every:<minutes>" (15+) | "daily:HH:MM" */
  schedule: string;
  runner: RoutineRunner;
  enabled: boolean;
  provider: string;
  model: string;
  lastRunAt: number | null;
  nextRunAt: number | null;
  lastStatus: RoutineStatus;
  lastOutput: string;
  updatedAt: number;
}

export interface RoutineDraft {
  id?: string;
  realmId: string;
  name: string;
  kind: RoutineKind;
  target: string;
  inputs?: Record<string, string>;
  schedule: string;
  runner: RoutineRunner;
  enabled?: boolean;
  provider?: string;
  model?: string;
}

export interface RoutineRun {
  id: string;
  name: string;
  realmId: string;
  status: RoutineStatus;
  output: string;
}

export interface McpServerConfig {
  /** lowercase-with-dashes */
  name: string;
  /** Local server: the program to start. Empty for a remote one. */
  command: string;
  /** Remote server: its https address. Empty for a local one. */
  url?: string;
  /** Remote sign-in: "bearer" (API key) | "oauth" | "none". */
  auth?: string;
  args: string[];
  /** Names only — values live in the OS keychain. */
  envKeys: string[];
  /** "ask" = High risk (default) · "read" = trusted read-only. */
  trust: "ask" | "read";
  enabled: boolean;
}

/** A service in the connector catalog (kestrel-core::catalog). */
export interface CatalogEntry {
  id: string;
  name: string;
  category: string;
  blurb: string;
  url: string;
  auth: "oauth" | "bearer" | "none";
  keyHelp: string;
  readOnly: boolean;
}

export interface CatalogIndirect {
  name: string;
  category: string;
  via: string;
  why: string;
}

export interface McpToolInfo {
  name: string;
  description: string;
  readOnlyHint: boolean;
}

export interface McpServerStatus {
  config: McpServerConfig;
  state: "off" | "connecting" | "ready" | "error";
  error: string | null;
  serverName: string | null;
  tools: McpToolInfo[];
}

export interface McpEntry extends McpServerStatus {
  envPresent: string[];
}

export interface SearchResults {
  files: { path: string; name: string; parent: string; isDir: boolean }[];
  messages: { id: number; role: "user" | "assistant"; snippet: string; at: number }[];
  memories: { id: number; kind: MemoryKind; content: string }[];
  /** Entries inside their built apps ("Marcus Bell" in Clients). */
  records?: { app: string; appTitle: string; label: string; detail: string }[];
  filesReady: boolean;
}

export interface AuditEntry {
  id: number;
  at: number;
  realmId: string;
  tool: string;
  summary: string;
  risk: "read" | "create" | "modify" | "high";
  outcome: "done" | "denied" | "declined" | "needs_you" | "error";
  /** For "done": "allowed" (dial) or "approved" (you). Otherwise the reason. */
  detail: string;
  hash: string;
}

export interface AuditCheck {
  ok: boolean;
  entries: number;
  brokenAt: number | null;
}

export interface BudgetStatus {
  /** 0 = no budget. */
  monthlyTokens: number;
  usedTokens: number;
  resetsAt: number;
}

/** A saved login or card as the UI may see it: never a password, number or code. */
export interface WalletEntry {
  id: string;
  kind: "login" | "card";
  label: string;
  site?: string;
  username?: string;
  brand?: string;
  last4?: string;
  exp?: string;
  updatedAt: number;
  /** Logins: how hard the password is to guess. */
  strength?: "weak" | "fair" | "strong";
  /** Logins: how many other saved logins use the same password. */
  reused?: number;
  /** Logins: a two-step key is saved with it (Kestrel shows its codes). */
  totp?: boolean;
}

export interface WalletCode {
  code: string;
  secondsLeft: number;
}

export interface WalletLoginOffer {
  site: string;
  username: string;
  state: "new" | "changed";
}

export interface WalletImportResult {
  added: number;
  updated: number;
  skipped: number;
}

/** Desktop ⇄ Kestrel Cloud link (no session or passphrase ever reaches the UI). */
export interface CloudStatus {
  connected: boolean;
  url?: string | null;
  username?: string | null;
}

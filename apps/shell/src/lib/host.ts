/**
 * Host bridge. The shell runs in two hosts:
 *   - Tauri v2 (production): IPC to kestrel-core over `invoke`.
 *   - Browser preview (`pnpm dev`, kestrel.sh demo): no Rust; we degrade honestly.
 *
 * Every IPC call goes through here so the protocol contract in
 * @kestrel/protocols stays the only vocabulary the UI speaks.
 */
import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  Commands,
  Events,
  type BootInfo,
  type ChatStartArgs,
  type KillSwitchResult,
  type FileListing,
  type ForgedApp,
  type GhostEvent,
  type GhostRecipe,
  type GhostStep,
  type GhostStatus,
  type GeneratedWidget,
  type Mutation,
  type MutationDetail,
  type MemoryItem,
  type McpEntry,
  type McpServerConfig,
  type McpServerStatus,
  type MemoryKind,
  type EmbedProvider,
  type SemanticStatus,
  type FilePlace,
  type FilePreview,
  type ApprovalRequest,
  type AuditCheck,
  type AuditEntry,
  type BudgetStatus,
  type ToolEvent,
  type PtyExitEvent,
  type PtyOutputEvent,
  type Realm,
  type RealmPatch,
  type Routine,
  type RoutineDraft,
  type RoutineRun,
  type SearchResults,
  type SeedExportResult,
  type SeedPlan,
  type SyncInfo,
  type SyncOutcome,
  type StoredMessage,
  type ProviderId,
  type TokenEvent,
  type UpdateInfo,
  type VaultProviderStatus,
  type VaultSetKeyResult,
} from "@kestrel/protocols";

export const inTauri = (): boolean => {
  try {
    return isTauri();
  } catch {
    return false;
  }
};

/** Thrown when a feature needs the native app (keychain, network proxy). */
export class NeedsDesktopError extends Error {
  constructor(what: string) {
    super(
      `${what} runs in the Kestrel desktop app — a browser tab can't reach your OS keychain. Download the app or run \`pnpm tauri dev\`.`,
    );
  }
}

/** IPC errors arrive as plain strings from Rust; normalize to Error. */
async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw new Error(typeof e === "string" ? e : e instanceof Error ? e.message : "Unexpected error from kestrel-core");
  }
}

const pageBootedAt = Date.now();

export async function fetchBootInfo(): Promise<BootInfo & { host: "tauri" | "browser" }> {
  if (inTauri()) {
    const info = await call<BootInfo>(Commands.bootInfo);
    return { ...info, host: "tauri" };
  }
  const ua = navigator.userAgent;
  const os = /Mac/.test(ua) ? "macos" : /Win/.test(ua) ? "windows" : /Linux/.test(ua) ? "linux" : "unknown";
  return {
    host: "browser",
    coreVersion: "offline",
    os,
    arch: "web",
    family: "web",
    bootedAtMs: pageBootedAt,
    uptimeMs: Date.now() - pageBootedAt,
  };
}

export async function vaultStatus(): Promise<VaultProviderStatus[]> {
  if (!inTauri()) throw new NeedsDesktopError("The vault");
  return call(Commands.vaultStatus);
}

export async function vaultSetKey(provider: ProviderId, apiKey: string): Promise<VaultSetKeyResult> {
  if (!inTauri()) throw new NeedsDesktopError("The vault");
  return call(Commands.vaultSetKey, { providerId: provider, apiKey });
}

export async function vaultDeleteKey(provider: ProviderId): Promise<void> {
  if (!inTauri()) throw new NeedsDesktopError("The vault");
  return call(Commands.vaultDeleteKey, { providerId: provider });
}

export async function listModels(provider: ProviderId): Promise<string[]> {
  if (!inTauri()) throw new NeedsDesktopError("Model discovery");
  return call(Commands.gatewayListModels, { providerId: provider });
}

export async function chatStart(args: ChatStartArgs): Promise<void> {
  if (!inTauri()) throw new NeedsDesktopError("Live model streaming");
  return call(Commands.chatStreamStart, { args });
}

export async function chatCancel(requestId: string): Promise<boolean> {
  if (!inTauri()) return false;
  return call(Commands.chatStreamCancel, { requestId });
}

export async function killSwitch(): Promise<KillSwitchResult> {
  if (!inTauri()) return { streamsCancelled: 0 };
  return call(Commands.killSwitchTrigger);
}

export async function onToken(handler: (e: TokenEvent) => void): Promise<UnlistenFn> {
  if (!inTauri()) return () => {};
  return listen<TokenEvent>(Events.token, (e) => handler(e.payload));
}

export async function ptySpawn(cols: number, rows: number): Promise<number> {
  if (!inTauri()) throw new NeedsDesktopError("A real shell");
  return call(Commands.ptySpawn, { cols, rows });
}

export async function ptyWrite(id: number, data: string): Promise<void> {
  return call(Commands.ptyWrite, { id, data });
}

export async function ptyResize(id: number, cols: number, rows: number): Promise<void> {
  return call(Commands.ptyResize, { id, cols, rows });
}

export async function ptyKill(id: number): Promise<boolean> {
  return call(Commands.ptyKill, { id });
}

export async function onPtyOutput(handler: (e: PtyOutputEvent) => void): Promise<UnlistenFn> {
  if (!inTauri()) return () => {};
  return listen<PtyOutputEvent>(Events.ptyOutput, (e) => handler(e.payload));
}

export async function onPtyExit(handler: (e: PtyExitEvent) => void): Promise<UnlistenFn> {
  if (!inTauri()) return () => {};
  return listen<PtyExitEvent>(Events.ptyExit, (e) => handler(e.payload));
}

export const realmList = (): Promise<Realm[]> => call(Commands.realmList);
export const realmCreate = (name: string, systemRules: string, accentColor: string): Promise<Realm> =>
  call(Commands.realmCreate, { name, systemRules, accentColor });
export const realmUpdate = (id: string, patch: RealmPatch): Promise<Realm> => call(Commands.realmUpdate, { id, patch });
export const realmDelete = (id: string): Promise<void> => call(Commands.realmDelete, { id });
export const realmMessages = (realmId: string, limit = 200): Promise<StoredMessage[]> => call(Commands.realmMessages, { realmId, limit });
export const realmClear = (realmId: string): Promise<void> => call(Commands.realmClear, { realmId });

export const files = {
  places: (): Promise<FilePlace[]> => call(Commands.filesPlaces),
  list: (path: string): Promise<FileListing> => call(Commands.filesList, { path }),
  preview: (path: string): Promise<FilePreview> => call(Commands.filesPreview, { path }),
  mkdir: (parent: string, name: string): Promise<string> => call(Commands.filesMkdir, { parent, name }),
  rename: (path: string, newName: string): Promise<string> => call(Commands.filesRename, { path, newName }),
  trash: (path: string): Promise<void> => call(Commands.filesTrash, { path }),
  open: (path: string): Promise<void> => call(Commands.filesOpen, { path }),
};

export const approvalRespond = (approvalId: string, allow: boolean): Promise<boolean> =>
  call(Commands.approvalRespond, { approvalId, allow });

export async function onTool(handler: (e: ToolEvent) => void): Promise<UnlistenFn> {
  if (!inTauri()) return () => {};
  return listen<ToolEvent>(Events.tool, (e) => handler(e.payload));
}

export async function onApproval(handler: (e: ApprovalRequest) => void): Promise<UnlistenFn> {
  if (!inTauri()) return () => {};
  return listen<ApprovalRequest>(Events.approval, (e) => handler(e.payload));
}

export const memory = {
  list: (realmId: string): Promise<MemoryItem[]> => call(Commands.memoryList, { realmId }),
  add: (realmId: string, kind: MemoryKind, content: string): Promise<MemoryItem> => call(Commands.memoryAdd, { realmId, kind, content }),
  forget: (realmId: string, id: number): Promise<boolean> => call(Commands.memoryForget, { realmId, id }),
  pin: (realmId: string, id: number, pinned: boolean): Promise<boolean> => call(Commands.memoryPin, { realmId, id, pinned }),
};

export const mutations = {
  widgets: (): Promise<GeneratedWidget[]> => (inTauri() ? call(Commands.widgetList) : Promise.resolve([])),
  remove: (name: string): Promise<void> => call(Commands.widgetRemove, { name }),
  revertLast: (): Promise<string | null> => call(Commands.mutationRevertLast),
  history: (limit = 50): Promise<Mutation[]> => (inTauri() ? call(Commands.mutationHistory, { limit }) : Promise.resolve([])),
  detail: (id: number): Promise<MutationDetail> => call(Commands.mutationDetail, { id }),
  undo: (id: number): Promise<string> => call(Commands.mutationUndo, { id }),
};

export async function onWidgetsChanged(handler: () => void): Promise<UnlistenFn> {
  if (!inTauri()) return () => {};
  return listen(Events.widgetsChanged, () => handler());
}

/** Installed builds load the widget sandbox from its own Rust-served kwidget:// origin. */
export function widgetHostUrl(): string {
  if (!inTauri() || import.meta.env.DEV) return "/widget-host.html";
  try {
    return convertFileSrc("widget-host.html", "kwidget");
  } catch {
    return "/widget-host.html";
  }
}

export const ghost = {
  status: (): Promise<GhostStatus> => call(Commands.ghostStatus),
  recipes: (realmId: string): Promise<GhostRecipe[]> => call(Commands.ghostRecipes, { realmId }),
  remove: (realmId: string, name: string): Promise<boolean> => call(Commands.ghostRecipeDelete, { realmId, name }),
  run: (realmId: string, name: string, inputs: Record<string, string>): Promise<unknown> =>
    call(Commands.ghostRun, { realmId, name, inputs }),
  browse: (realmId: string, url: string): Promise<{ title?: string; text?: string; url?: string }> =>
    call(Commands.ghostBrowse, { realmId, url }),
  stop: (id: string): Promise<boolean> => call(Commands.ghostStop, { id }),
  openWindow: (realmId: string, url: string, record: boolean): Promise<void> => call(Commands.ghostWindowOpen, { realmId, url, record }),
  closeWindow: (realmId: string): Promise<GhostStep[]> => call(Commands.ghostWindowClose, { realmId }),
  save: (realmId: string, name: string, description: string, inputs: string[], steps: GhostStep[]): Promise<GhostRecipe> =>
    call(Commands.ghostRecipeSave, { realmId, name, description, inputs, steps }),
};

/** `.seed` files: shareable setups. Export scrubs secrets/PII in Rust; import never overwrites. */
export const seeds = {
  exportSeed: (name: string, author: string, description: string, accent: string): Promise<SeedExportResult> =>
    call(Commands.seedExport, { name, author, description, accent }),
  preview: (raw: string): Promise<SeedPlan> => call(Commands.seedPreview, { raw }),
  importSeed: (raw: string): Promise<SeedPlan> => call(Commands.seedImport, { raw }),
};

/** Encrypted folder sync. The passphrase goes straight to the OS keychain in Rust. */
export const sync = {
  status: (): Promise<SyncInfo> => call(Commands.syncStatus),
  setFolder: (folder: string | null): Promise<void> => call(Commands.syncSetFolder, { folder }),
  setPassphrase: (passphrase: string): Promise<void> => call(Commands.syncSetPassphrase, { passphrase }),
  forgetPassphrase: (): Promise<void> => call(Commands.syncForgetPassphrase),
  now: (): Promise<SyncOutcome> => call(Commands.syncNow),
};

export async function onSync(handler: (o: SyncOutcome) => void): Promise<UnlistenFn> {
  if (!inTauri()) return () => {};
  return listen<SyncOutcome>(Events.sync, (e) => handler(e.payload));
}

/** Semantic recall settings. Embeddings are requested by Rust, never by the WebView. */
export const semantic = {
  status: (realmId: string): Promise<SemanticStatus> => call(Commands.memorySemanticStatus, { realmId }),
  set: (provider: EmbedProvider, model?: string): Promise<void> => call(Commands.memorySemanticSet, { provider, model: model ?? null }),
  index: (realmId: string): Promise<SemanticStatus> => call(Commands.memorySemanticIndex, { realmId }),
};

/** App Forge. Apps run only in the kwidget:// sandbox; storage is brokered by Rust. */
export const forge = {
  list: (): Promise<ForgedApp[]> => (inTauri() ? call(Commands.forgeList) : Promise.resolve([])),
  undo: (name: string): Promise<ForgedApp> => call(Commands.forgeUndo, { name }),
  remove: (name: string): Promise<boolean> => call(Commands.forgeRemove, { name }),
  data: (name: string): Promise<Record<string, string>> => call(Commands.forgeData, { name }),
  setData: (name: string, key: string, value: string | null): Promise<void> => call(Commands.forgeDataSet, { name, key, value }),
};

export async function onApps(handler: (e: { open: boolean }) => void): Promise<UnlistenFn> {
  if (!inTauri()) return () => {};
  return listen<{ open: boolean }>(Events.apps, (e) => handler(e.payload));
}

/** Realm token budgets. */
export const budget = {
  get: (realmId: string): Promise<BudgetStatus | null> => (inTauri() ? call(Commands.realmBudget, { realmId }) : Promise.resolve(null)),
  set: (realmId: string, monthlyTokens: number): Promise<void> => call(Commands.realmBudgetSet, { realmId, monthlyTokens }),
};

/** Audit log (read-only from the UI). */
export const audit = {
  list: (realmId?: string, limit = 200): Promise<AuditEntry[]> =>
    inTauri() ? call(Commands.auditList, { realmId: realmId ?? null, limit }) : Promise.resolve([]),
  verify: (): Promise<AuditCheck> => call(Commands.auditVerify),
};

/** Spotlight search. Realm walls apply: only this realm's chats and memory. */
export const searchAll = (realmId: string, query: string): Promise<SearchResults | null> =>
  inTauri() ? call(Commands.searchAll, { realmId, query }) : Promise.resolve(null);

/** MCP servers. Env values go to the keychain in Rust; the UI only learns which are set. */
export const mcp = {
  list: (): Promise<McpEntry[]> => (inTauri() ? call(Commands.mcpList) : Promise.resolve([])),
  save: (config: McpServerConfig, env: Record<string, string>): Promise<McpServerStatus> => call(Commands.mcpSave, { config, env }),
  remove: (name: string): Promise<boolean> => call(Commands.mcpRemove, { name }),
  reconnect: (name: string): Promise<McpServerStatus> => call(Commands.mcpReconnect, { name }),
};

/** Routines. Scheduling, claiming and running all happen in kestrel-core. */
export const routines = {
  list: (realmId?: string): Promise<Routine[]> =>
    inTauri() ? call(Commands.routineList, { realmId: realmId ?? null }) : Promise.resolve([]),
  save: (draft: RoutineDraft): Promise<Routine> => call(Commands.routineSave, { draft }),
  remove: (id: string): Promise<boolean> => call(Commands.routineDelete, { id }),
  runNow: (id: string): Promise<void> => call(Commands.routineRunNow, { id }),
};

export async function onRoutine(handler: (r: RoutineRun) => void): Promise<UnlistenFn> {
  if (!inTauri()) return () => {};
  return listen<RoutineRun>(Events.routine, (e) => handler(e.payload));
}

/** Software updates. URLs never come from the UI: Rust installs only what it fetched itself. */
export const updates = {
  check: (): Promise<UpdateInfo | null> => call(Commands.updateCheck),
  install: (): Promise<string> => call(Commands.updateInstall),
};

export async function onUpdate(handler: (u: UpdateInfo) => void): Promise<UnlistenFn> {
  if (!inTauri()) return () => {};
  return listen<UpdateInfo>(Events.update, (e) => handler(e.payload));
}

export async function onGhost(handler: (e: GhostEvent) => void): Promise<UnlistenFn> {
  if (!inTauri()) return () => {};
  return listen<GhostEvent>(Events.ghost, (e) => handler(e.payload));
}

export const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
/** Platform-correct modifier glyph for shortcut hints. */
export const MOD = isMac ? "⌘" : "Ctrl+";

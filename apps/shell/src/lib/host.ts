/**
 * Host bridge. The shell runs in three hosts:
 *   - Tauri v2 (desktop): IPC to kestrel-core over `invoke`.
 *   - A Kestrel server (`kestrel-runner --serve`, e.g. on an iPad): the same commands over
 *     `POST /v1/ipc/<command>`, and events over Server-Sent Events (`/v1/events`).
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
  type Appearance,
  type CatalogEntry,
  type CatalogIndirect,
  type InitiativeEntry,
  type InitiativeStatus,
  type AppearanceChange,
  type RuleCard,
  type TeamAgent,
  type ToolGroup,
  type WalletEntry,
  type WalletImportResult,
  type WalletLoginOffer,
  type WalletCode,
  type CloudStatus,
  type BootInfo,
  type ChatStartArgs,
  type KillSwitchResult,
  type FileListing,
  type ForgedApp,
  type GhostEvent,
  type GhostRecipe,
  type GhostRemoteFrame,
  type GhostRemoteInput,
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
  type StoredDoc,
  type CalendarEvents,
  type CalendarFeed,
  type MailStatus,
  type MailSendStatus,
  type StripeStatus,
  type Task,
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

/** Served by a Kestrel server: it marks its page with <meta name="kestrel-host" content="server">. */
const servedByKestrel =
  typeof document !== "undefined" && document.querySelector('meta[name="kestrel-host"]')?.getAttribute("content") === "server";

/** Kestrel OS on a server, in a browser tab (an iPad, a phone, any computer). */
export const inServer = (): boolean => servedByKestrel && !inTauri();

/** A real kestrel-core is behind this page (desktop app or server), not the offline preview. */
export const hasHost = (): boolean => inTauri() || inServer();

/** Thrown when an IPC call reaches a server session that has ended. */
export class SignedOutError extends Error {}

/**
 * Is the server reachable? Kestrel restarts for a minute on each update: the shell says so
 * ("updating, back in a moment") and checks every few seconds until it's back.
 */
let offlineSince: number | null = null;
let probe: ReturnType<typeof setInterval> | null = null;
export function connectionState(): { offline: boolean; since: number | null } {
  return { offline: offlineSince !== null, since: offlineSince };
}
function setOffline(off: boolean) {
  if (typeof window === "undefined") return;
  if (off && offlineSince === null) {
    offlineSince = Date.now();
    window.dispatchEvent(new CustomEvent("kestrel:connection", { detail: { offline: true } }));
    probe ??= setInterval(() => {
      void fetch("/v1/server", { cache: "no-store" })
        .then((r) => r.ok && setOffline(false))
        .catch(() => {});
    }, 3000);
  } else if (!off && offlineSince !== null) {
    const away = Date.now() - offlineSince;
    offlineSince = null;
    if (probe) clearInterval(probe);
    probe = null;
    window.dispatchEvent(new CustomEvent("kestrel:connection", { detail: { offline: false, away } }));
  }
}

async function serverCall<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  let res: Response;
  try {
    res = await fetch(`/v1/ipc/${cmd}`, {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json", "X-Kestrel": "1" },
      body: JSON.stringify(args ?? {}),
    });
  } catch {
    setOffline(true);
    throw new Error("Can't reach Kestrel right now: it may be updating. It reconnects by itself.");
  }
  if (res.status === 502 || res.status === 503 || res.status === 504) {
    setOffline(true);
    throw new Error("Kestrel is updating. Back in a moment; it reconnects by itself.");
  }
  setOffline(false);
  const body = (await res.json().catch(() => ({}))) as { ok?: T; error?: string };
  if (res.status === 401) {
    window.dispatchEvent(new Event("kestrel:signed-out"));
    throw new SignedOutError(body.error ?? "Please sign in.");
  }
  if (!res.ok) throw new Error(body.error ?? `Kestrel server error ${res.status}`);
  return body.ok as T;
}

/** One EventSource per tab, shared by every listener. */
type Handler = (payload: unknown) => void;
const serverListeners = new Map<string, Set<Handler>>();
let source: EventSource | null = null;
/** Resolves once `source` is connected: events sent before that are gone for good. */
let sourceOpen: Promise<void> = Promise.resolve();
let everOpened = false;

function attach(es: EventSource, event: string, listeners: Set<Handler>) {
  es.addEventListener(event, (e) => {
    let data: unknown = null;
    try {
      data = JSON.parse((e as MessageEvent<string>).data);
    } catch {
      return;
    }
    for (const h of listeners) h(data);
  });
}

/**
 * (Re)open the event stream. A stream refused before sign-in (401) is closed for good by
 * the browser, so we reopen it ourselves — otherwise Terminal output, chat tokens and
 * approvals would go silent until a reload.
 */
function openSource(): EventSource {
  const es = new EventSource("/v1/events", { withCredentials: true });
  sourceOpen = new Promise<void>((resolve) => {
    es.addEventListener("open", () => resolve(), { once: true });
    es.addEventListener("open", () => setOffline(false));
    // Back after a drop: whatever was built meanwhile sent its events into the gap (live check:
    // the setup built a widget and an app, and Home showed neither). Everyone reloads.
    es.addEventListener("open", () => {
      if (everOpened) window.dispatchEvent(new Event("kestrel:resync"));
      everOpened = true;
    });
    // Don't hang callers forever on a server that's down; they'll see errors elsewhere.
    window.setTimeout(resolve, 8000);
  });
  for (const [event, listeners] of serverListeners) attach(es, event, listeners);
  es.onerror = () => {
    // Still reconnecting a few seconds later: the server is away (most often an update).
    window.setTimeout(() => {
      if (source === es && es.readyState !== EventSource.OPEN) setOffline(true);
    }, 4000);
    if (es.readyState !== EventSource.CLOSED || source !== es) return;
    source = null;
    window.setTimeout(() => {
      if (!source && serverListeners.size) source = openSource();
    }, 1500);
  };
  return es;
}

if (typeof window !== "undefined") {
  window.addEventListener("kestrel:signed-in", () => {
    source?.close();
    source = serverListeners.size ? openSource() : null;
  });
}

function serverListen<T>(event: string, handler: (payload: T) => void): UnlistenFn {
  if (!source) source = openSource();
  let set = serverListeners.get(event);
  if (!set) {
    set = new Set();
    serverListeners.set(event, set);
    attach(source, event, set);
  }
  const h = handler as Handler;
  set.add(h);
  return () => {
    set.delete(h);
  };
}

/** Subscribe to a host event (Tauri event or server SSE). */
async function on<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  if (inServer()) {
    const off = serverListen<T>(event, handler);
    // Callers start work right after listening (a shell prints its prompt at once):
    // make sure the stream is live first.
    await sourceOpen;
    return off;
  }
  if (!inTauri()) return () => {};
  return listen<T>(event, (e) => handler(e.payload));
}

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
  if (inServer()) return serverCall<T>(cmd, args);
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw new Error(typeof e === "string" ? e : e instanceof Error ? e.message : "Unexpected error from kestrel-core");
  }
}

const pageBootedAt = Date.now();

export async function fetchBootInfo(): Promise<BootInfo & { host: "tauri" | "server" | "browser" }> {
  if (hasHost()) {
    const info = await call<BootInfo>(Commands.bootInfo);
    return { ...info, host: inServer() ? "server" : "tauri" };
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
  if (!hasHost()) throw new NeedsDesktopError("The vault");
  return call(Commands.vaultStatus);
}

export async function vaultSetKey(provider: ProviderId, apiKey: string): Promise<VaultSetKeyResult> {
  if (!hasHost()) throw new NeedsDesktopError("The vault");
  return call(Commands.vaultSetKey, { providerId: provider, apiKey });
}

export async function vaultDeleteKey(provider: ProviderId): Promise<void> {
  if (!hasHost()) throw new NeedsDesktopError("The vault");
  return call(Commands.vaultDeleteKey, { providerId: provider });
}

export async function listModels(provider: ProviderId): Promise<string[]> {
  if (!hasHost()) throw new NeedsDesktopError("Model discovery");
  return call(Commands.gatewayListModels, { providerId: provider });
}

/** "Sunday, 2026-11-29 (America/Los_Angeles)": the operator's own day, so agents date things right. */
export function localDay(d = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  const weekday = d.toLocaleDateString("en-US", { weekday: "long" });
  let zone = "";
  try {
    zone = Intl.DateTimeFormat().resolvedOptions().timeZone ?? "";
  } catch {
    /* no time zone info */
  }
  return `${weekday}, ${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}${zone ? ` (${zone})` : ""}`;
}

export async function chatStart(args: ChatStartArgs): Promise<void> {
  if (!hasHost()) throw new NeedsDesktopError("Live model streaming");
  return call(Commands.chatStreamStart, { args: { localDay: localDay(), ...args } });
}

export async function chatCancel(requestId: string): Promise<boolean> {
  if (!hasHost()) return false;
  return call(Commands.chatStreamCancel, { requestId });
}

export async function killSwitch(): Promise<KillSwitchResult> {
  if (!hasHost()) return { streamsCancelled: 0 };
  return call(Commands.killSwitchTrigger);
}

export async function onToken(handler: (e: TokenEvent) => void): Promise<UnlistenFn> {
  return on<TokenEvent>(Events.token, handler);
}

export async function ptySpawn(cols: number, rows: number): Promise<number> {
  if (!hasHost()) throw new NeedsDesktopError("A real shell");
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
  return on<PtyOutputEvent>(Events.ptyOutput, handler);
}

export async function onPtyExit(handler: (e: PtyExitEvent) => void): Promise<UnlistenFn> {
  return on<PtyExitEvent>(Events.ptyExit, handler);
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
  /** Put the last trashed item from `path` back (the Undo after Move to Trash). */
  untrash: (path: string): Promise<void> => call(Commands.filesUntrash, { path }),
  open: (path: string): Promise<void> => call(Commands.filesOpen, { path }),
  /** Save a file from this device into the home folder (default "Context"). */
  upload: (name: string, dataBase64: string, folder = "Context"): Promise<string> =>
    call(Commands.filesUpload, { folder, name, dataBase64 }),
};

/** Read a picked file as base64 (no data: prefix) for {@link files.upload}. */
export function fileToBase64(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result).replace(/^data:[^,]*,/, ""));
    r.onerror = () => reject(new Error(`Couldn't read ${file instanceof File ? file.name : "that file"}.`));
    r.readAsDataURL(file);
  });
}

/** Passwords and cards. The UI only ever gets masked entries back. */
export const wallet = {
  list: (): Promise<WalletEntry[]> => (hasHost() ? call(Commands.walletList) : Promise.resolve([])),
  /** Ids of saved logins found in a known data breach. Asks a public service, so only on request. */
  breached: (): Promise<string[]> => call(Commands.walletBreached),
  /** `totp`: the site's two-step key; leave it out to keep the saved one, "" to remove it. */
  saveLogin: (v: { id?: string; label: string; site: string; username: string; password: string; totp?: string }): Promise<WalletEntry> =>
    call(Commands.walletSaveLogin, { ...v, id: v.id ?? null, totp: v.totp ?? null }),
  /** A saved login's current two-step code. */
  code: (id: string): Promise<WalletCode> => call(Commands.walletCode, { id }),
  fillCode: (realmId: string, id: string): Promise<string> => call(Commands.walletFillCode, { realmId, id }),
  saveCard: (v: {
    id?: string;
    label: string;
    name: string;
    number: string;
    exp: string;
    cvc: string;
    zip: string;
  }): Promise<WalletEntry> => call(Commands.walletSaveCard, { id: v.id ?? null, ...v }),
  remove: (id: string): Promise<boolean> => call(Commands.walletDelete, { id }),
  forPage: (realmId: string): Promise<WalletEntry[]> => call(Commands.walletForPage, { realmId }),
  fill: (realmId: string, id: string): Promise<string> => call(Commands.walletFill, { realmId, id }),
  /** A login's password, for its owner. A server checks the account password first. */
  reveal: (id: string, password?: string): Promise<string> => call(Commands.walletReveal, { id, password: password ?? null }),
  /** Logins from a Chrome, 1Password or Bitwarden CSV export. */
  importCsv: (csv: string): Promise<WalletImportResult> => call(Commands.walletImport, { csv }),
  /** A new random password (made in Rust). */
  generate: (length = 20): Promise<string> => call(Commands.walletGenerate, { length }),
  /** A login just typed into this realm's Browser, waiting for "Save password?" (null: none, or already saved). */
  loginOffer: (realmId: string): Promise<WalletLoginOffer | null> => call(Commands.walletLoginOffer, { realmId }),
  answerLoginOffer: (realmId: string, save: boolean): Promise<string> => call(Commands.walletAnswerLoginOffer, { realmId, save }),
};

export const approvalRespond = (approvalId: string, allow: boolean): Promise<boolean> =>
  call(Commands.approvalRespond, { approvalId, allow });

export async function onTool(handler: (e: ToolEvent) => void): Promise<UnlistenFn> {
  return on<ToolEvent>(Events.tool, handler);
}

export async function onApproval(handler: (e: ApprovalRequest) => void): Promise<UnlistenFn> {
  return on<ApprovalRequest>(Events.approval, handler);
}

export const memory = {
  list: (realmId: string): Promise<MemoryItem[]> => call(Commands.memoryList, { realmId }),
  add: (realmId: string, kind: MemoryKind, content: string): Promise<MemoryItem> => call(Commands.memoryAdd, { realmId, kind, content }),
  forget: (realmId: string, id: number): Promise<boolean> => call(Commands.memoryForget, { realmId, id }),
  pin: (realmId: string, id: number, pinned: boolean): Promise<boolean> => call(Commands.memoryPin, { realmId, id, pinned }),
};

export const mutations = {
  widgets: (): Promise<GeneratedWidget[]> => (hasHost() ? call(Commands.widgetList) : Promise.resolve([])),
  remove: (name: string): Promise<void> => call(Commands.widgetRemove, { name }),
  /** What a widget shows (its words): lets an agent check its own change. Quietly skipped off-host. */
  rendered: (name: string, text: string): Promise<void> => (hasHost() ? call(Commands.widgetRendered, { name, text }) : Promise.resolve()),
  revertLast: (): Promise<string | null> => call(Commands.mutationRevertLast),
  history: (limit = 50): Promise<Mutation[]> => (hasHost() ? call(Commands.mutationHistory, { limit }) : Promise.resolve([])),
  detail: (id: number): Promise<MutationDetail> => call(Commands.mutationDetail, { id }),
  undo: (id: number): Promise<string> => call(Commands.mutationUndo, { id }),
};

export async function onWidgetsChanged(handler: () => void): Promise<UnlistenFn> {
  return on(Events.widgetsChanged, () => handler());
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
  /** The open sign-in/recording window as a snapshot (browser running headless on a server). */
  remoteFrame: (realmId: string): Promise<GhostRemoteFrame> => call(Commands.ghostRemoteFrame, { realmId }),
  /** A tap, typed text, key, scroll, back or new address for that window. */
  remoteInput: (realmId: string, input: GhostRemoteInput): Promise<void> => call(Commands.ghostRemoteInput, { realmId, input }),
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

/** Desktop ⇄ Kestrel Cloud. Rust signs in and keeps the session + passphrase in the keychain. */
export const cloud = {
  status: (): Promise<CloudStatus> => (inTauri() ? call(Commands.cloudStatus) : Promise.resolve({ connected: false })),
  connect: (url: string, username: string, password: string): Promise<SyncOutcome> =>
    call(Commands.cloudConnect, { url, username, password }),
  now: (): Promise<SyncOutcome> => call(Commands.cloudSyncNow),
  disconnect: (): Promise<void> => call(Commands.cloudDisconnect),
};

export async function onSync(handler: (o: SyncOutcome) => void): Promise<UnlistenFn> {
  return on<SyncOutcome>(Events.sync, handler);
}

/** Semantic recall settings. Embeddings are requested by Rust, never by the WebView. */
export const semantic = {
  status: (realmId: string): Promise<SemanticStatus> => call(Commands.memorySemanticStatus, { realmId }),
  set: (provider: EmbedProvider, model?: string): Promise<void> => call(Commands.memorySemanticSet, { provider, model: model ?? null }),
  index: (realmId: string): Promise<SemanticStatus> => call(Commands.memorySemanticIndex, { realmId }),
};

/** App Forge. Apps run only in the kwidget:// sandbox; storage is brokered by Rust. */
export const forge = {
  list: (): Promise<ForgedApp[]> => (hasHost() ? call(Commands.forgeList) : Promise.resolve([])),
  undo: (name: string): Promise<ForgedApp> => call(Commands.forgeUndo, { name }),
  remove: (name: string): Promise<boolean> => call(Commands.forgeRemove, { name }),
  data: (name: string): Promise<Record<string, string>> => call(Commands.forgeData, { name }),
  setData: (name: string, key: string, value: string | null): Promise<void> => call(Commands.forgeDataSet, { name, key, value }),
};

export async function onApps(handler: (e: { open: boolean }) => void): Promise<UnlistenFn> {
  return on<{ open: boolean }>(Events.apps, handler);
}

/** Agent teams: specialists with a role, tool groups and an optional model. */
export const teamApi = {
  list: (): Promise<TeamAgent[]> => call(Commands.teamList),
  save: (name: string, role: string, tools: ToolGroup[], provider = "", model = ""): Promise<TeamAgent> =>
    call(Commands.teamSave, { name, role, tools, provider, model }),
  remove: (id: string): Promise<boolean> => call(Commands.teamDelete, { id }),
};

export async function onRealms(handler: () => void): Promise<UnlistenFn> {
  return on(Events.realms, () => handler());
}

export async function onTeam(handler: () => void): Promise<UnlistenFn> {
  return on(Events.team, () => handler());
}

/** Rule cards. Agents can only draft them; activating, pausing and deleting happen here. */
export const rulesApi = {
  list: (): Promise<RuleCard[]> => call(Commands.rulesList),
  setStatus: (id: string, status: "active" | "off"): Promise<void> => call(Commands.rulesSetStatus, { id, status }),
  remove: (id: string): Promise<boolean> => call(Commands.rulesDelete, { id }),
  setSpending: (usdPerDay: number | null): Promise<void> => call(Commands.rulesSetSpending, { usdPerDay }),
};

export async function onRules(handler: () => void): Promise<UnlistenFn> {
  return on(Events.rules, () => handler());
}

/** The OS's look and layout (validated in Rust; agents change it with set_appearance). */
export const appearanceApi = {
  get: (): Promise<Appearance> => call(Commands.appearanceGet),
  set: (patch: Partial<Appearance>, note?: string): Promise<Appearance> => call(Commands.appearanceSet, { patch, note: note ?? null }),
  undo: (): Promise<Appearance> => call(Commands.appearanceUndo),
  history: (): Promise<AppearanceChange[]> => call(Commands.appearanceHistory),
};

export async function onAppearance(handler: () => void): Promise<UnlistenFn> {
  return on(Events.appearance, () => handler());
}

/** Docs app documents, stored in kestrel-core (follows the account across devices). */
/** The to-do list. Empty (not faked) without Kestrel behind the page. */
export const tasksApi = {
  list: (): Promise<Task[]> => (hasHost() ? call(Commands.taskList) : Promise.resolve([])),
  add: (realmId: string, title: string, due = ""): Promise<Task> => call(Commands.taskAdd, { realmId, title, due }),
  edit: (id: string, patch: { title?: string; due?: string }): Promise<Task> => call(Commands.taskEdit, { id, ...patch }),
  done: (id: string, done: boolean): Promise<Task> => call(Commands.taskDone, { id, done }),
  remove: (id: string): Promise<boolean> => call(Commands.taskDelete, { id }),
};

export async function onTasks(handler: () => void): Promise<UnlistenFn> {
  return on(Events.tasks, () => handler());
}

export const docsApi = {
  list: (): Promise<StoredDoc[]> => call(Commands.docsList),
  save: (id: string, body: string): Promise<StoredDoc> => call(Commands.docsSave, { id, body }),
  remove: (id: string): Promise<boolean> => call(Commands.docsDelete, { id }),
};

/** Realm token budgets. */
export const budget = {
  get: (realmId: string): Promise<BudgetStatus | null> => (hasHost() ? call(Commands.realmBudget, { realmId }) : Promise.resolve(null)),
  set: (realmId: string, monthlyTokens: number): Promise<void> => call(Commands.realmBudgetSet, { realmId, monthlyTokens }),
};

/** Audit log (read-only from the UI). */
export const audit = {
  list: (realmId?: string, limit = 200): Promise<AuditEntry[]> =>
    hasHost() ? call(Commands.auditList, { realmId: realmId ?? null, limit }) : Promise.resolve([]),
  verify: (): Promise<AuditCheck> => call(Commands.auditVerify),
};

/** Spotlight search. Realm walls apply: only this realm's chats and memory. */
export const searchAll = (realmId: string, query: string): Promise<SearchResults | null> =>
  hasHost() ? call(Commands.searchAll, { realmId, query }) : Promise.resolve(null);

/** MCP servers. Env values go to the keychain in Rust; the UI only learns which are set. */
export const mcp = {
  list: (): Promise<McpEntry[]> => (hasHost() ? call(Commands.mcpList) : Promise.resolve([])),
  save: (config: McpServerConfig, env: Record<string, string>): Promise<McpServerStatus> => call(Commands.mcpSave, { config, env }),
  remove: (name: string): Promise<boolean> => call(Commands.mcpRemove, { name }),
  reconnect: (name: string): Promise<McpServerStatus> => call(Commands.mcpReconnect, { name }),
  /** A remote connector's sign-in page (OAuth). */
  signIn: (name: string): Promise<string> => call(Commands.mcpOauthStart, { name }),
  catalog: (): Promise<{ entries: CatalogEntry[]; indirect: CatalogIndirect[] }> =>
    hasHost() ? call(Commands.connectorCatalog) : Promise.resolve({ entries: [], indirect: [] }),
  /** Add from the catalog: `signIn` is the page to open for sign-in connectors. */
  add: (id: string, key?: string): Promise<{ signIn?: string; status?: McpServerStatus }> =>
    call(Commands.connectorAdd, { id, key: key ?? null }),
};

/** Routines. Scheduling, claiming and running all happen in kestrel-core. */
export const routines = {
  list: (realmId?: string): Promise<Routine[]> =>
    hasHost() ? call(Commands.routineList, { realmId: realmId ?? null }) : Promise.resolve([]),
  save: (draft: RoutineDraft): Promise<Routine> => call(Commands.routineSave, { draft }),
  remove: (id: string): Promise<boolean> => call(Commands.routineDelete, { id }),
  runNow: (id: string): Promise<void> => call(Commands.routineRunNow, { id }),
};

/** Kestrel as a connector in Claude: the private address (rotate = a new one, the old stops). */
export const connector = {
  url: async (rotate = false): Promise<string> => {
    const token: string = await call(Commands.connectorToken, { rotate });
    return `${location.origin}/v1/mcp/${token}`;
  },
};

export interface ClaudeImportSummary {
  conversations: number;
  messages: number;
  projects: number;
  memories: number;
}

/** Bring in a Claude data export (the .zip from claude.ai → Settings → Privacy → Export data). */
export const claudeHistory = {
  import: (dataBase64: string): Promise<ClaudeImportSummary> => call(Commands.claudeImport, { dataBase64 }),
  /** Any size up to 200 MB: on the server, big files go up in 8 MB pieces. */
  importFile: async (file: File, onProgress?: (done: number) => void): Promise<ClaudeImportSummary> => {
    const PART = 8 * 1024 * 1024;
    if (!inServer() || file.size <= PART) return call(Commands.claudeImport, { dataBase64: await fileToBase64(file) });
    const uploadId = Array.from(crypto.getRandomValues(new Uint8Array(8)), (b) => b.toString(16).padStart(2, "0")).join("");
    let out: ClaudeImportSummary | null = null;
    for (let i = 0, at = 0; at < file.size; i++, at += PART) {
      const last = at + PART >= file.size;
      const piece = file.slice(at, at + PART);
      out = await call(Commands.claudeImportPart, { uploadId, index: i, dataBase64: await fileToBase64(piece), last });
      onProgress?.(Math.min(1, (at + PART) / file.size));
    }
    if (!out) throw new Error("That export was empty.");
    return out;
  },
};

/** The mailbox that email-triggered routines watch. */
/** Calendars by private iCal link. Null/empty without a host (never fake events). */
export const calendar = {
  list: (): Promise<CalendarFeed[]> => (hasHost() ? call(Commands.calendarList) : Promise.resolve([])),
  add: (name: string, url: string): Promise<CalendarFeed[]> => call(Commands.calendarAdd, { name, url }),
  remove: (name: string): Promise<CalendarFeed[]> => call(Commands.calendarRemove, { name }),
  events: (from: number, to: number): Promise<CalendarEvents | null> =>
    hasHost() ? call(Commands.calendarEvents, { from, to }) : Promise.resolve(null),
};

export const mail = {
  status: (): Promise<MailStatus | null> => (hasHost() ? call(Commands.mailStatus) : Promise.resolve(null)),
  connect: (email: string, password: string, host?: string): Promise<MailStatus> =>
    call(Commands.mailConnect, { email, password, host: host || null }),
  disconnect: (): Promise<void> => call(Commands.mailDisconnect),
};

/** The address agents send email from (SMTP; the app password stays in the vault). Null without a host. */
export const mailSend = {
  status: (): Promise<MailSendStatus | null> => (hasHost() ? call(Commands.mailSendStatus) : Promise.resolve(null)),
  connect: (address: string, password: string, host?: string, port?: number): Promise<MailSendStatus> =>
    call(Commands.mailSendConnect, { address, password, host: host || null, port: port ?? null }),
  disconnect: (): Promise<void> => call(Commands.mailSendDisconnect),
};

/** The Stripe key agents make payment links with (vault only; the UI sees hasKey + masked). Null without a host. */
export const stripe = {
  status: (): Promise<StripeStatus | null> => (hasHost() ? call(Commands.stripeStatus) : Promise.resolve(null)),
  connect: (key: string): Promise<StripeStatus> => call(Commands.stripeConnect, { key }),
  disconnect: (): Promise<void> => call(Commands.stripeDisconnect),
};

/** Kestrel working on its own (the initiative engine). Null when there's no host. */
export const initiative = {
  status: (): Promise<InitiativeStatus | null> => (hasHost() ? call(Commands.initiativeStatus) : Promise.resolve(null)),
  set: (enabled: boolean): Promise<void> => call(Commands.initiativeSet, { enabled }),
  runNow: (): Promise<void> => call(Commands.initiativeRunNow),
  resolve: (id: number, text: string): Promise<void> => call(Commands.initiativeResolve, { id, text }),
};

export interface ModelUsage {
  provider: string;
  model: string;
  calls: number;
  inputTokens: number;
  cachedTokens: number;
  outputTokens: number;
  costUsd: number | null;
  free: boolean;
}

export const usageMonth = (): Promise<ModelUsage[]> => (hasHost() ? call<ModelUsage[]>(Commands.usageMonth) : Promise.resolve([]));

/** "Sign in with OpenRouter" (server): the page to open. */
export const openrouterSignIn = (): Promise<string> => call<string>(Commands.openrouterSignin);

/** Tell the server this device's time zone (schedules and "daytime" follow it). */
export const sendTimezone = (): Promise<void> => {
  const tz = Intl.DateTimeFormat().resolvedOptions().timeZone;
  return inServer() && tz
    ? call<boolean>(Commands.setTimezone, { tz }).then(
        () => undefined,
        () => undefined,
      )
    : Promise.resolve();
};

/** Replies still being written on the server (to pick up after the page was closed). */
export interface LiveChat {
  requestId: string;
  realmId: string;
  text: string;
  /** Approvals this reply is still waiting on. */
  approvals?: ApprovalRequest[];
}

export const chatLive = (): Promise<LiveChat[]> => (inServer() ? call<LiveChat[]>(Commands.chatLive).catch(() => []) : Promise.resolve([]));

export async function onAppData(handler: () => void): Promise<UnlistenFn> {
  // The shell itself changed an app's data (e.g. "Mark shipped" on Home): same refresh.
  const local = () => handler();
  window.addEventListener("kestrel-app-data-local", local);
  const off = await on<unknown>(Events.appData, () => handler());
  return () => {
    window.removeEventListener("kestrel-app-data-local", local);
    off();
  };
}

/** Tell open apps and widgets that the shell changed app data. */
export function appDataChangedHere() {
  window.dispatchEvent(new Event("kestrel-app-data-local"));
}

export async function onInitiative(handler: (e: InitiativeEntry) => void): Promise<UnlistenFn> {
  return on<InitiativeEntry>(Events.initiative, handler);
}

export async function onRoutine(handler: (r: RoutineRun) => void): Promise<UnlistenFn> {
  return on<RoutineRun>(Events.routine, handler);
}

/** Software updates. URLs never come from the UI: Rust installs only what it fetched itself. */
export const updates = {
  check: (): Promise<UpdateInfo | null> => call(Commands.updateCheck),
  install: (): Promise<string> => call(Commands.updateInstall),
};

export async function onUpdate(handler: (u: UpdateInfo) => void): Promise<UnlistenFn> {
  return on<UpdateInfo>(Events.update, handler);
}

export async function onGhost(handler: (e: GhostEvent) => void): Promise<UnlistenFn> {
  return on<GhostEvent>(Events.ghost, handler);
}

export const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
/** Platform-correct modifier glyph for shortcut hints. */
export const MOD = isMac ? "⌘" : "Ctrl+";

/** Setup is per account on a server: done once, done on every device. */
export const onboarding = {
  state: (): Promise<boolean> =>
    inServer()
      ? call<{ done: boolean }>(Commands.onboardingState)
          .then((r) => r.done)
          .catch(() => false)
      : Promise.resolve(false),
  set: (done: boolean): Promise<void> => (inServer() ? call<void>(Commands.onboardingSet, { done }).catch(() => {}) : Promise.resolve()),
};

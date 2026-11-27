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
  chatStreamStart: "chat_stream_start",
  chatStreamCancel: "chat_stream_cancel",
  /** Sprint 2 — realms. */
  realmCreate: "realm_create",
  realmList: "realm_list",
  realmSwitch: "realm_switch",
  /** Sprint 3 — mutation engine. */
  mutationApplyWidget: "mutation_apply_widget",
  mutationRevertLast: "mutation_revert_last",
  /** Always-on safety. */
  killSwitchTrigger: "kill_switch_trigger",
} as const;

/** Tauri event names (Rust -> UI). */
export const Events = {
  token: "kestrel:token",
  roiUpdate: "kestrel:roi_update",
} as const;

export interface BootInfo {
  coreVersion: string;
  os: string;
  arch: string;
  family: string;
  bootedAtMs: number;
  uptimeMs: number;
}

export type ProviderId = "anthropic" | "openai" | "google" | "xai" | "ollama";

/** `vault_status` never returns raw keys — only presence + a masked preview. */
export interface VaultProviderStatus {
  provider: ProviderId;
  hasKey: boolean;
  masked?: string;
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
}

import { create } from "zustand";
import type { ProviderId, VaultProviderStatus } from "@kestrel/protocols";
import { hasHost, listModels, vaultDeleteKey, vaultSetKey, vaultStatus } from "../lib/host";

/**
 * UI mirror of the Rust vault. Holds ONLY what `vault_status` returns:
 * presence + masked previews. Raw keys never enter this store.
 */
interface ModelList {
  list?: string[];
  error?: string;
  loading?: boolean;
}

interface VaultState {
  status: VaultProviderStatus[] | null;
  error: string | null;
  models: Partial<Record<ProviderId, ModelList>>;
  refresh: () => Promise<void>;
  setKey: (p: ProviderId, key: string) => Promise<string>;
  remove: (p: ProviderId) => Promise<void>;
  loadModels: (p: ProviderId, force?: boolean) => Promise<void>;
  connected: (p: ProviderId) => boolean;
}

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

export const useVault = create<VaultState>()((set, get) => ({
  status: null,
  error: null,
  models: {},
  refresh: async () => {
    if (!hasHost()) return;
    try {
      set({ status: await vaultStatus(), error: null });
    } catch (e) {
      set({ error: msg(e) });
    }
  },
  setKey: async (p, key) => {
    const r = await vaultSetKey(p, key);
    await get().refresh();
    void get().loadModels(p, true);
    return r.masked;
  },
  remove: async (p) => {
    await vaultDeleteKey(p);
    set((s) => ({ models: { ...s.models, [p]: {} } }));
    await get().refresh();
  },
  loadModels: async (p, force = false) => {
    const cur = get().models[p];
    if (!force && (cur?.list || cur?.loading)) return;
    set((s) => ({ models: { ...s.models, [p]: { ...cur, loading: true, error: undefined } } }));
    try {
      const list = await listModels(p);
      set((s) => ({ models: { ...s.models, [p]: { list } } }));
    } catch (e) {
      set((s) => ({ models: { ...s.models, [p]: { error: msg(e) } } }));
    }
  },
  // Kilo's free models need no key, so Kilo always counts as connected.
  connected: (p) => p === "kilo" || !!get().status?.find((s) => s.provider === p)?.hasKey,
}));

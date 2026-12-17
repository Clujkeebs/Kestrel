import { create } from "zustand";
import { persist } from "zustand/middleware";
import { safeMerge } from "../lib/persistSafe";
import type { Realm } from "@kestrel/protocols";
import { hasHost, realmCreate, realmDelete, realmList, realmUpdate } from "../lib/host";

/**
 * UI mirror of kestrel-core's realms table (the source of truth in the desktop
 * app). The defaults below only render the browser preview and first paint.
 */
export const DEFAULT_REALMS: Realm[] = [
  {
    id: "realm_ebay",
    name: "eBay Resell",
    slug: "ebay-resell",
    systemRules:
      "You are a professional e-commerce inventory specialist. Price from sold comps, never asking prices. Flag anything with margin under 30%.",
    defaultBrainModel: "claude-sonnet-5-5",
    defaultHandsModel: "claude-haiku-5-5",
    accentColor: "#FF5500",
    autonomy: "ask_risky",
  },
  {
    id: "realm_saas",
    name: "SaaS Dev",
    slug: "saas-dev",
    systemRules:
      "You are a senior engineer on a Tauri + React + Rust codebase. Prefer small diffs, typed boundaries and tests that prove behaviour.",
    defaultBrainModel: "claude-opus-5-5",
    defaultHandsModel: "claude-haiku-5-5",
    accentColor: "#7FE7FF",
    autonomy: "ask_risky",
  },
  {
    id: "realm_personal",
    name: "Personal",
    slug: "personal",
    systemRules: "Be brief and warm. Never share anything from this realm with other realms.",
    defaultBrainModel: "claude-sonnet-5-5",
    defaultHandsModel: "local:ollama",
    accentColor: "#E9E4D8",
    autonomy: "ask_risky",
  },
];

/** A real Kestrel (desktop or server) starts with one blank realm: nothing is preset. */
const HOME: Realm[] = [
  {
    id: "realm_home",
    name: "Home",
    slug: "home",
    systemRules: "",
    defaultBrainModel: "auto",
    defaultHandsModel: "auto",
    accentColor: "#FF5500",
    autonomy: "ask_risky",
  },
];

/** First paint before kestrel-core answers: the browser preview shows demo realms, a real host never does. */
const FIRST: Realm[] = hasHost() ? HOME : DEFAULT_REALMS;

interface RealmState {
  realms: Realm[];
  activeSlug: string;
  /** True once realms come from kestrel-core's SQLite store (desktop app). */
  fromCore: boolean;
  error: string | null;
  setActive: (slug: string) => void;
  updateRealm: (slug: string, patch: Partial<Pick<Realm, "systemRules" | "name" | "accentColor" | "autonomy">>) => void;
  syncFromCore: () => Promise<void>;
  createRealm: (name: string, systemRules: string, accentColor: string) => Promise<Realm | null>;
  deleteRealm: (slug: string) => Promise<void>;
}

const saveTimers = new Map<string, number>();

export const useRealms = create<RealmState>()(
  persist(
    (set, get) => ({
      realms: FIRST,
      activeSlug: FIRST[0]!.slug,
      fromCore: false,
      error: null,
      setActive: (slug) => set((s) => (s.realms.some((r) => r.slug === slug) ? { activeSlug: slug } : s)),
      updateRealm: (slug, patch) => {
        set((s) => ({ realms: s.realms.map((r) => (r.slug === slug ? { ...r, ...patch } : r)) }));
        if (!hasHost()) return;
        // Debounced write-through to the realm database.
        const realm = get().realms.find((r) => r.slug === slug);
        if (!realm) return;
        window.clearTimeout(saveTimers.get(slug));
        saveTimers.set(
          slug,
          window.setTimeout(() => {
            const r = get().realms.find((x) => x.slug === slug);
            if (r)
              void realmUpdate(r.id, { name: r.name, systemRules: r.systemRules, accentColor: r.accentColor, autonomy: r.autonomy }).catch(
                (e) => set({ error: e instanceof Error ? e.message : String(e) }),
              );
          }, 450),
        );
      },
      syncFromCore: async () => {
        if (!hasHost()) return;
        try {
          const realms = await realmList();
          if (!realms.length) return;
          set((s) => ({
            realms,
            fromCore: true,
            error: null,
            activeSlug: realms.some((r) => r.slug === s.activeSlug) ? s.activeSlug : realms[0]!.slug,
          }));
        } catch (e) {
          set({ error: e instanceof Error ? e.message : String(e) });
        }
      },
      createRealm: async (name, systemRules, accentColor) => {
        if (!hasHost()) {
          set({ error: "Creating realms needs the desktop app — realms live in kestrel-core's database." });
          return null;
        }
        try {
          const realm = await realmCreate(name, systemRules, accentColor);
          set((s) => ({ realms: [...s.realms, realm], error: null }));
          return realm;
        } catch (e) {
          set({ error: e instanceof Error ? e.message : String(e) });
          return null;
        }
      },
      deleteRealm: async (slug) => {
        const realm = get().realms.find((r) => r.slug === slug);
        if (!realm || !hasHost()) return;
        try {
          await realmDelete(realm.id);
          set((s) => {
            const realms = s.realms.filter((r) => r.slug !== slug);
            return { realms, error: null, activeSlug: s.activeSlug === slug ? realms[0]!.slug : s.activeSlug };
          });
        } catch (e) {
          set({ error: e instanceof Error ? e.message : String(e) });
        }
      },
    }),
    {
      name: "kestrel.realms",
      version: 1,
      partialize: (s) => ({ realms: s.realms, activeSlug: s.activeSlug }),
      merge: (persisted, current) => {
        const m = safeMerge(persisted, current);
        const realms = m.realms
          .map((r) => ({ ...r, autonomy: r?.autonomy ?? "ask_risky" }))
          .filter((r) => r && typeof r.slug === "string" && typeof r.name === "string" && typeof r.systemRules === "string");
        const safe = realms.length ? realms : current.realms;
        return { ...m, realms: safe, activeSlug: safe.some((r) => r.slug === m.activeSlug) ? m.activeSlug : safe[0]!.slug };
      },
    },
  ),
);

export const useActiveRealm = () => useRealms((s) => s.realms.find((r) => r.slug === s.activeSlug) ?? s.realms[0]!);

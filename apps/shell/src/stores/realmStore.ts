import { create } from "zustand";
import { persist } from "zustand/middleware";
import { safeMerge } from "../lib/persistSafe";
import type { Realm } from "@kestrel/protocols";

/**
 * Sprint 0: realms are a client-side registry so the HUD can switch context.
 * Sprint 2 moves them into hard-walled SQLite DBs owned by kestrel-core
 * (`realm_create` / `realm_list` / `realm_switch`).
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
  },
  {
    id: "realm_personal",
    name: "Personal",
    slug: "personal",
    systemRules: "Be brief and warm. Never share anything from this realm with other realms.",
    defaultBrainModel: "claude-sonnet-5-5",
    defaultHandsModel: "local:ollama",
    accentColor: "#E9E4D8",
  },
];

interface RealmState {
  realms: Realm[];
  activeSlug: string;
  setActive: (slug: string) => void;
  updateRealm: (slug: string, patch: Partial<Pick<Realm, "systemRules" | "name" | "accentColor">>) => void;
}

export const useRealms = create<RealmState>()(
  persist(
    (set) => ({
      realms: DEFAULT_REALMS,
      activeSlug: DEFAULT_REALMS[0]!.slug,
      setActive: (slug) => set((s) => (s.realms.some((r) => r.slug === slug) ? { activeSlug: slug } : s)),
      updateRealm: (slug, patch) => set((s) => ({ realms: s.realms.map((r) => (r.slug === slug ? { ...r, ...patch } : r)) })),
    }),
    {
      name: "kestrel.realms",
      version: 1,
      merge: (persisted, current) => {
        const m = safeMerge(persisted, current);
        const realms = m.realms.filter(
          (r) => r && typeof r.slug === "string" && typeof r.name === "string" && typeof r.systemRules === "string",
        );
        const safe = realms.length ? realms : current.realms;
        return { ...m, realms: safe, activeSlug: safe.some((r) => r.slug === m.activeSlug) ? m.activeSlug : safe[0]!.slug };
      },
    },
  ),
);

export const useActiveRealm = () => useRealms((s) => s.realms.find((r) => r.slug === s.activeSlug) ?? s.realms[0]!);

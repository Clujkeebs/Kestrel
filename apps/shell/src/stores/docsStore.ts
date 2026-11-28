import { create } from "zustand";
import { persist } from "zustand/middleware";
import { safeMerge } from "../lib/persistSafe";
import { uid } from "../lib/time";
import { docsApi, hasHost, MOD } from "../lib/host";

export interface Doc {
  id: string;
  title: string;
  body: string;
  updatedAt: number;
}

const WELCOME = `# Welcome to Kestrel OS

A computer that does the work: real windows, files, a terminal and a browser — and agents that act for you inside limits you set.

## Fly it

- <kbd>${MOD}K</kbd> Spotlight — launch apps, switch realms, run actions
- <kbd>${MOD}J</kbd> AI Drawer — chat with your agent; it can use files, the shell, the web and your memory
- <kbd>F3</kbd> Mission Control — every window at once
- <kbd>${MOD}1</kbd> <kbd>${MOD}2</kbd> <kbd>${MOD}3</kbd> switch Realms — separate worlds with their own rules, memory and logins
- Drag a window to the **left or right edge** to snap it, or the **top** to maximize

## First five minutes

1. You start on Kilo's free models — no key needed. Add your own key any time in **Vault & Settings → Providers**.
2. Ask the drawer something real: *"what's in my Downloads folder?"*
3. Ask for a widget on your desktop, or describe a tool in **My Apps** and it gets built.
4. Teach a web routine once in **Ghost-Tab Studio → Record**, then put it on a schedule in **Routines**.
5. **Settings → Sync** keeps your other machines (and kestrel-runner on Metal) in step, end-to-end encrypted.

## The safety dial

Each realm has an autonomy setting: *ask always*, *ask for risky* (default) or *autopilot*. Reading and creating just happen; deleting, sending and anything irreversible asks first. The **Kill Switch** in the menu bar stops every agent, stream and routine at once.

> Stop renting apps. Ask for the one you need.
`;

const NOTES = `# Field notes

Write anything here. Docs are saved locally as you type.

Markdown works: **bold**, *italic*, \`code\`, [links](https://kestrel.sh), lists, quotes and fenced code.

\`\`\`rust
// Keys never leave Rust.
vault.set(Provider::Anthropic, key)?;
\`\`\`
`;

interface DocsState {
  docs: Doc[];
  activeId: string;
  /** Last save problem (shown in Docs), or null. */
  error: string | null;
  /** Load docs from kestrel-core; the first time, upload what this browser has. */
  syncFromCore: () => Promise<void>;
  create: () => string;
  update: (id: string, body: string) => void;
  remove: (id: string) => void;
  setActive: (id: string) => void;
}

const titleOf = (body: string) =>
  (
    body
      .split("\n")
      .find((l) => l.trim())
      ?.replace(/^#+\s*/, "")
      .trim() || "Untitled"
  ).slice(0, 60);

// A real Kestrel starts with only the guide; sample notes are for the browser preview.
const seed: Doc[] = [
  { id: "doc_welcome", title: titleOf(WELCOME), body: WELCOME, updatedAt: Date.now() },
  ...(hasHost() ? [] : [{ id: "doc_notes", title: titleOf(NOTES), body: NOTES, updatedAt: Date.now() - 1000 * 60 * 42 }]),
];

const saveTimers = new Map<string, number>();
const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * Docs are saved as you type: into kestrel-core when there is a host (desktop app or
 * Kestrel server, so they follow the account), and in this browser as a cache.
 */
export const useDocs = create<DocsState>()(
  persist(
    (set, get) => {
      const persistDoc = (id: string) => {
        if (!hasHost()) return;
        window.clearTimeout(saveTimers.get(id));
        saveTimers.set(
          id,
          window.setTimeout(() => {
            const d = get().docs.find((x) => x.id === id);
            if (d)
              void docsApi
                .save(d.id, d.body)
                .then(() => set({ error: null }))
                .catch((e) => set({ error: msg(e) }));
          }, 500),
        );
      };
      return {
        docs: seed,
        activeId: seed[0]!.id,
        error: null,
        syncFromCore: async () => {
          if (!hasHost()) return;
          try {
            const stored = await docsApi.list();
            if (stored.length === 0) {
              // First run on this account: keep what this browser has.
              for (const d of get().docs) await docsApi.save(d.id, d.body);
              set({ error: null });
              return;
            }
            const docs = stored.map((d) => ({ id: d.id, title: d.title, body: d.body, updatedAt: d.updatedAt }));
            set((s) => ({ docs, error: null, activeId: docs.some((d) => d.id === s.activeId) ? s.activeId : (docs[0]?.id ?? "") }));
          } catch (e) {
            set({ error: msg(e) });
          }
        },
        create: () => {
          const id = uid("doc_");
          const body = "# Untitled\n\n";
          set((s) => ({ docs: [{ id, title: "Untitled", body, updatedAt: Date.now() }, ...s.docs], activeId: id }));
          persistDoc(id);
          return id;
        },
        update: (id, body) => {
          set((s) => ({ docs: s.docs.map((d) => (d.id === id ? { ...d, body, title: titleOf(body), updatedAt: Date.now() } : d)) }));
          persistDoc(id);
        },
        remove: (id) => {
          const docs = get().docs.filter((d) => d.id !== id);
          set({ docs, activeId: get().activeId === id ? (docs[0]?.id ?? "") : get().activeId });
          window.clearTimeout(saveTimers.get(id));
          if (hasHost()) void docsApi.remove(id).catch((e) => set({ error: msg(e) }));
        },
        setActive: (activeId) => set({ activeId }),
      };
    },
    {
      name: "kestrel.docs",
      version: 1,
      partialize: (s) => ({ docs: s.docs, activeId: s.activeId }),
      merge: (persisted, current) => {
        const m = safeMerge(persisted, current);
        const docs = m.docs.filter((d) => d && typeof d.id === "string" && typeof d.body === "string" && typeof d.title === "string");
        return { ...m, docs, activeId: docs.some((d) => d.id === m.activeId) ? m.activeId : (docs[0]?.id ?? "") };
      },
    },
  ),
);

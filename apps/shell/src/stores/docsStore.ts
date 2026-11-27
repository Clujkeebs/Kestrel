import { create } from "zustand";
import { persist } from "zustand/middleware";
import { safeMerge } from "../lib/persistSafe";
import { uid } from "../lib/time";
import { MOD } from "../lib/host";

export interface Doc {
  id: string;
  title: string;
  body: string;
  updatedAt: number;
}

const WELCOME = `# Welcome to Kestrel OS

This is **Sprint 0** — the desktop itself. Everything you see is a real window manager running on Tauri v2, with a deterministic Rust core underneath.

## Fly it

- <kbd>${MOD}K</kbd> Spotlight — launch apps, switch realms, run actions
- <kbd>${MOD}J</kbd> AI Drawer — slides over the right edge, never cramps the desktop
- <kbd>F3</kbd> Mission Control — every window at once
- <kbd>${MOD}1</kbd> <kbd>${MOD}2</kbd> <kbd>${MOD}3</kbd> switch Realms
- Drag a window to the **left or right edge** to snap it, or the **top** to maximize
- Double-click a title bar to maximize · right-click the desktop for more

## What's next

- [x] Sprint 0 — obsidian desktop, window manager, dock, Spotlight
- [ ] Sprint 1 — Rust vault + multi-model streaming gateway
- [ ] Sprint 2 — Context Realms + 10x Context Engine v0
- [ ] Sprint 3 — Live Mutation Engine with 1-click git rollback

> Stop renting apps. Mutate your OS.
`;

const NOTES = `# Field notes

Write anything here. Docs are saved locally as you type.

Markdown works: **bold**, *italic*, \`code\`, [links](https://kestrel.sh), lists, quotes and fenced code.

\`\`\`rust
// Sprint 1 preview — keys never leave Rust.
vault.set_key(Provider::Anthropic, key)?;
\`\`\`
`;

interface DocsState {
  docs: Doc[];
  activeId: string;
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

const seed: Doc[] = [
  { id: "doc_welcome", title: titleOf(WELCOME), body: WELCOME, updatedAt: Date.now() },
  { id: "doc_notes", title: titleOf(NOTES), body: NOTES, updatedAt: Date.now() - 1000 * 60 * 42 },
];

/** Sprint 0: localStorage. Sprint 2: per-realm SQLite in kestrel-core. */
export const useDocs = create<DocsState>()(
  persist(
    (set, get) => ({
      docs: seed,
      activeId: seed[0]!.id,
      create: () => {
        const id = uid("doc_");
        const body = "# Untitled\n\n";
        set((s) => ({ docs: [{ id, title: "Untitled", body, updatedAt: Date.now() }, ...s.docs], activeId: id }));
        return id;
      },
      update: (id, body) =>
        set((s) => ({ docs: s.docs.map((d) => (d.id === id ? { ...d, body, title: titleOf(body), updatedAt: Date.now() } : d)) })),
      remove: (id) => {
        const docs = get().docs.filter((d) => d.id !== id);
        set({ docs, activeId: get().activeId === id ? (docs[0]?.id ?? "") : get().activeId });
      },
      setActive: (activeId) => set({ activeId }),
    }),
    {
      name: "kestrel.docs",
      version: 1,
      merge: (persisted, current) => {
        const m = safeMerge(persisted, current);
        const docs = m.docs.filter((d) => d && typeof d.id === "string" && typeof d.body === "string" && typeof d.title === "string");
        return { ...m, docs, activeId: docs.some((d) => d.id === m.activeId) ? m.activeId : (docs[0]?.id ?? "") };
      },
    },
  ),
);

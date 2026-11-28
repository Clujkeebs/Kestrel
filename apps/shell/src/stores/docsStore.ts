import { create } from "zustand";
import { persist } from "zustand/middleware";
import { safeMerge } from "../lib/persistSafe";
import { uid } from "../lib/time";
import { hasHost, MOD } from "../lib/host";

export interface Doc {
  id: string;
  title: string;
  body: string;
  updatedAt: number;
}

const WELCOME = `# Welcome to Kestrel OS

An AI-native desktop: real windows, real files, real terminals — and agents that work for you inside hard, deterministic limits.

## Fly it

- <kbd>${MOD}K</kbd> Spotlight — launch apps, switch realms, run actions
- <kbd>${MOD}J</kbd> AI Drawer — chat with your agent; it can use files, the shell, the web and your memory
- <kbd>F3</kbd> Mission Control — every window at once
- <kbd>${MOD}1</kbd> <kbd>${MOD}2</kbd> <kbd>${MOD}3</kbd> switch Realms — separate worlds with their own rules, memory and logins
- Drag a window to the **left or right edge** to snap it, or the **top** to maximize

## First five minutes

1. **Vault & Settings → Providers** — add a key (or point at Ollama for free, local models). Keys go straight to your OS keychain.
2. Ask the drawer something real: *"what's in my Downloads folder?"*
3. **/mutate** a widget onto your desktop, or describe a tool in **App Forge**.
4. Teach a web routine once in **Ghost-Tab Studio → Record**, then put it on a schedule in **Routines**.
5. **Settings → Sync** keeps your other machines (and kestrel-runner on Metal) in step, end-to-end encrypted.

## The safety dial

Each realm has an autonomy setting: *ask always*, *ask for risky* (default) or *autopilot*. Reading and creating just happen; deleting, sending and anything irreversible asks first. The **Kill Switch** in the menu bar stops every agent, stream and routine at once.

> Stop renting apps. Mutate your OS.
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

/** Docs are saved locally as you type. */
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

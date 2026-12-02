import { create } from "zustand";
import { useShell } from "./shellStore";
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

const WELCOME = `# Welcome to Kestrel

Kestrel is a computer that runs your day. Tell it what you need in plain words and it does the work: your to-do list, your files, apps you need, reminders, and jobs that repeat.

## Getting around

- **Home** (first in the dock) shows **Today**: your tasks, what's due and what's late.
- **Ask Kestrel** (the bar under your list, or the round button at the top right) — ask anything or tell it to do something. Tap the mic to talk instead of typing.
- **The dock** opens apps. On an iPad each one opens full screen; Home brings you back.
- **Spaces** (the pill in the top bar) keep parts of your life apart — a business, school, a side project — each with its own chats, memory and rules.
- With a keyboard: <kbd>${MOD}K</kbd> searches everything, <kbd>${MOD}J</kbd> opens the chat.

## Things to try

1. *"Remind me Friday to order hoodie samples"* — it lands on Today with the date.
2. *"Build me an app to track what I paid for cards and what they sold for"* — it opens a few seconds later.
3. *"Every morning at 8, plan my day"* — a routine that runs on its own.
4. *"When an email from Whatnot comes in, add a task to ship the order"* — connect your email once in Routines.
5. Tap the mic in **Meetings** and it writes down what's said, then turns it into notes and tasks.

## What it won't do without you

Adding tasks, notes, apps and reminders just happens, and all of it can be undone. Spending money, sending anything as you, deleting things or anything that can't be undone **asks first** — and that's enforced in code, not left to the AI. The square in the top-right corner stops everything at once.

You start on free AI models with no key. Add your own in **Settings → AI models** any time.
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
  /** A change is waiting to be saved or on its way. */
  saving: boolean;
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
        set({ saving: true });
        saveTimers.set(
          id,
          window.setTimeout(() => {
            const d = get().docs.find((x) => x.id === id);
            if (d)
              void docsApi
                .save(d.id, d.body)
                .then(() => set({ error: null, saving: false }))
                .catch((e) => set({ error: msg(e), saving: false }));
            else set({ saving: false });
          }, 500),
        );
      };
      return {
        docs: seed,
        activeId: seed[0]!.id,
        error: null,
        saving: false,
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
          // Empty: the first line they write becomes the title (no "# Untitled" to type over).
          const body = "";
          set((s) => ({ docs: [{ id, title: "Untitled", body, updatedAt: Date.now() }, ...s.docs], activeId: id }));
          persistDoc(id);
          return id;
        },
        update: (id, body) => {
          set((s) => ({ docs: s.docs.map((d) => (d.id === id ? { ...d, body, title: titleOf(body), updatedAt: Date.now() } : d)) }));
          persistDoc(id);
        },
        remove: (id) => {
          const gone = get().docs.find((d) => d.id === id);
          const docs = get().docs.filter((d) => d.id !== id);
          set({ docs, activeId: get().activeId === id ? (docs[0]?.id ?? "") : get().activeId });
          window.clearTimeout(saveTimers.get(id));
          if (!gone) return;
          // Deleted for real only after the Undo window closes.
          const timer = window.setTimeout(() => {
            if (hasHost()) void docsApi.remove(id).catch((e) => set({ error: msg(e) }));
          }, 10_500);
          useShell.getState().toast({
            title: `Deleted “${gone.title}”`,
            action: {
              label: "Undo",
              run: () => {
                window.clearTimeout(timer);
                set((s) => ({ docs: [gone, ...s.docs.filter((d) => d.id !== id)], activeId: id }));
              },
            },
          });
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

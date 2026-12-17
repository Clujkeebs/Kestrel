import { useEffect, useMemo, useRef, useState, type ComponentType } from "react";
import {
  Brain,
  CornerDownLeft,
  File,
  FilePlus2,
  Folder,
  Hammer,
  Layers,
  LayoutGrid,
  MessageSquare,
  Palette,
  PanelRight,
  Power,
  RotateCcw,
  Search,
  Shield,
  Sparkles,
  UsersRound,
  Wand2,
  ListTodo,
  AppWindow,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { APPS } from "../apps/registry";
import type { AppId } from "../apps/types";
import { lockDown, openApp, resetDesktop, switchRealm, triggerKillSwitch } from "../lib/actions";
import { ACCENT_PRESETS } from "../lib/color";
import { fuzzyScore } from "../lib/fuzzy";
import { appAllowed, serverMe } from "../lib/server";
import { hasHost, MOD, tasksApi } from "../lib/host";
import { useWindows } from "../stores/windowStore";
import { useDocs } from "../stores/docsStore";
import { dueLabel } from "./TodayPanel";
import { useAppearance } from "../stores/appearanceStore";
import { useRealms } from "../stores/realmStore";
import { useSettings } from "../stores/settingsStore";
import { useShell } from "../stores/shellStore";
import { useMutations } from "../stores/mutationStore";
import { openForged, useForge } from "../stores/forgeStore";
import { searchAll } from "../lib/host";
import { useActiveRealm } from "../stores/realmStore";
import type { SearchResults, Task } from "@kestrel/protocols";

interface Result {
  id: string;
  group: "Command" | "Apps" | "Spaces" | "Actions" | "Tasks" | "Docs" | "Files" | "Chats" | "Memory" | "In your apps";
  title: string;
  sub?: string;
  icon: LucideIcon | ComponentType<{ className?: string; strokeWidth?: number }>;
  hint?: string;
  keywords?: string;
  /** Full text searched for an exact phrase (a doc's body); a hit shows the line it's on. */
  body?: string;
  run: () => void;
}

/** "Time: 18:00" → "Time: 6:00 PM": times read the way the rest of Kestrel shows them. */
function twelveHour(text: string): string {
  return text.replace(/(time:?\s*)([01]?\d|2[0-3]):([0-5]\d)\b(?!\s*[ap]\.?m)/gi, (_m, pre: string, h: string, min: string) => {
    const hh = Number(h);
    return `${pre}${hh % 12 || 12}:${min} ${hh < 12 ? "AM" : "PM"}`;
  });
}

function buildResults(query: string, tasks: Task[] = []): Result[] {
  const q = query.trim();
  const out: Result[] = [];

  // Slash commands first.
  if (q.startsWith("/")) {
    const [cmd, ...rest] = q.slice(1).split(/\s+/);
    const arg = rest.join(" ");
    if ("mutate".startsWith(cmd ?? "")) {
      out.push({
        id: "cmd-mutate",
        group: "Command",
        title: arg ? `Build a widget: “${arg}”` : "Build a widget",
        sub: arg ? "Kestrel adds it to your desktop. One click undoes it." : "Say what it shows, e.g. /mutate a focus timer",
        icon: Wand2,
        run: () => {
          if (arg) useShell.getState().askDrawer(`/mutate ${arg}`, true);
          else useShell.getState().setSpotlight(true, "/mutate ");
        },
      });
    }
    return out;
  }

  const realms = useRealms.getState();
  const accent = useSettings.getState().accent;
  const pool: Result[] = [
    ...(Object.keys(APPS) as AppId[])
      .filter((id) => !APPS[id].hidden && appAllowed(id))
      .map(
        (id): Result => ({
          id: `app-${id}`,
          group: "Apps",
          title: APPS[id].name,
          sub: APPS[id].arrivesIn ? `${APPS[id].blurb} · arrives ${APPS[id].arrivesIn}` : APPS[id].blurb,
          icon: APPS[id].icon,
          keywords: APPS[id].keywords?.join(" "),
          run: () => openApp(id),
        }),
      ),
    ...useForge.getState().apps.map(
      (a): Result => ({
        id: `forged-${a.name}`,
        group: "Apps",
        title: a.title,
        sub: a.blurb ? `${a.blurb} · your app` : "Your app",
        icon: Hammer,
        keywords: `my app ${a.name} ${a.blurb}`,
        run: () => openForged(a.name),
      }),
    ),
    ...realms.realms.map(
      (r, i): Result => ({
        id: `realm-${r.slug}`,
        group: "Spaces",
        title: `Switch to ${r.name}`,
        sub: r.slug === realms.activeSlug ? "Current space" : "Space",
        icon: () => <span className="size-2 rounded-full" style={{ background: r.accentColor, boxShadow: `0 0 10px ${r.accentColor}` }} />,
        hint: `${MOD}${i + 1}`,
        keywords: `realm context workspace ${r.slug}`,
        run: () => switchRealm(r.slug),
      }),
    ),
    {
      id: "act-drawer",
      group: "Actions",
      title: "Ask Kestrel",
      sub: "Open the chat",
      icon: PanelRight,
      hint: `${MOD}J`,
      keywords: "chat assistant agent claude",
      run: () => useShell.getState().toggleDrawer(),
    },
    {
      id: "act-expose",
      group: "Actions",
      title: "All Windows",
      sub: "See every open window",
      icon: LayoutGrid,
      hint: "F3",
      keywords: "expose overview windows",
      run: () => useShell.getState().setExpose(true),
    },
    {
      id: "act-shortcuts",
      group: "Actions",
      title: "Keyboard shortcuts",
      sub: "Every shortcut on one sheet",
      icon: LayoutGrid,
      hint: "Ctrl /",
      keywords: "shortcuts keys keyboard hotkeys help",
      run: () => useShell.getState().setShortcuts(true),
    },
    {
      id: "act-newdoc",
      group: "Actions",
      title: "New Doc",
      icon: FilePlus2,
      keywords: "note write markdown create",
      run: () => {
        useDocs.getState().create();
        openApp("docs");
      },
    },
    {
      id: "act-team",
      group: "Actions",
      title: "Your Agent Team",
      sub: "Helpers with their own job and tools — or describe your work and Kestrel sets up a team",
      icon: UsersRound,
      keywords: "team agents specialists helpers crew staff assistants",
      run: () => openApp("vault", { section: "team" }),
    },
    {
      id: "act-rules",
      group: "Actions",
      title: "Rules & Limits",
      sub: "Your rule cards, drafts waiting for approval, and the spending limit",
      icon: Shield,
      keywords: "rules limits permissions spending allow block approve guard",
      run: () => openApp("vault", { section: "rules" }),
    },
    {
      id: "act-look",
      group: "Actions",
      title: "Change the Look",
      sub: "Palette, font, text size, corners, wallpaper, pinned chat — or describe it",
      icon: Palette,
      keywords: "appearance theme look style font colors layout customize",
      run: () => openApp("vault", { section: "appearance" }),
    },
    {
      id: "act-accent",
      group: "Actions",
      title: "Cycle Accent Color",
      sub: ACCENT_PRESETS.map((p) => p.name).join(" · "),
      icon: Palette,
      keywords: "theme color appearance",
      run: () => {
        const i = ACCENT_PRESETS.findIndex((p) => p.hex === accent.toUpperCase());
        const next = ACCENT_PRESETS[(i + 1) % ACCENT_PRESETS.length]!;
        if (hasHost()) void useAppearance.getState().change({ accent: next.hex }, `Accent: ${next.name}`);
        else useSettings.getState().setAccent(next.hex);
      },
    },
    {
      id: "act-mutate",
      group: "Actions",
      title: "Build a widget…",
      sub: "Describe a small tool for your desktop",
      icon: Sparkles,
      keywords: "mutate widget generate build",
      run: () => useShell.getState().setSpotlight(true, "/mutate "),
    },
    {
      id: "act-revert",
      group: "Actions",
      title: "Undo the last widget change",
      sub: "Undo the most recent widget change",
      icon: RotateCcw,
      keywords: "undo mutation widget rollback",
      run: () => void useMutations.getState().revertLast(),
    },
    {
      id: "act-widget-history",
      group: "Actions",
      title: "Widget history",
      sub: "Every change Kestrel made to your desktop — diff and undo any",
      icon: RotateCcw,
      keywords: "mutation history widgets changes diff undo",
      run: () => openApp("vault", { section: "widgets" }),
    },
    {
      id: "act-update",
      group: "Actions",
      title: "Check for updates",
      sub: "Verified downloads from Kestrel's GitHub releases",
      icon: RotateCcw,
      keywords: "update upgrade version release new",
      run: () => openApp("vault", { section: "about" }),
    },
    {
      id: "act-activity",
      group: "Actions",
      title: "What did my agents do?",
      sub: "Everything agents did in this space, in order",
      icon: Layers,
      keywords: "activity audit log history actions agent did",
      run: () => openApp("vault", { section: "activity" }),
    },
    {
      id: "act-mcp",
      group: "Actions",
      title: "Connect an MCP server",
      sub: "Give your agent new tools — GitHub, databases, calendars…",
      icon: Layers,
      keywords: "mcp server tools connect plugin integration github",
      run: () => openApp("vault", { section: "connections" }),
    },
    {
      id: "act-sync",
      group: "Actions",
      title: "Sync devices",
      sub: "End-to-end encrypted sync through a folder you already sync",
      icon: Layers,
      keywords: "sync devices encrypted backup icloud dropbox syncthing",
      run: () => openApp("vault", { section: "sync" }),
    },
    {
      id: "act-seeds",
      group: "Actions",
      title: "Export or import a .seed",
      sub: "Share your whole setup as one scrubbed file",
      icon: Layers,
      keywords: "seed export import share backup setup template",
      run: () => openApp("vault", { section: "seeds" }),
    },
    {
      id: "act-memory",
      group: "Actions",
      title: "What Kestrel knows",
      sub: "What Kestrel remembers in this space",
      icon: Brain,
      keywords: "memory remember facts preferences knowledge",
      run: () => openApp("vault", { section: "memory" }),
    },
    {
      id: "act-realms",
      group: "Actions",
      title: "Manage spaces…",
      keywords: "manage realms spaces workspaces budget",
      icon: Layers,
      run: () => openApp("vault", { section: "realms" }),
    },
    {
      id: "act-reset",
      group: "Actions",
      title: "Reset Desktop",
      sub: "Close every window",
      icon: RotateCcw,
      run: resetDesktop,
    },
    {
      id: "act-kill",
      group: "Actions",
      title: "Stop everything",
      sub: "Halt every agent, stream and background tab",
      icon: Power,
      keywords: "stop halt emergency abort",
      run: triggerKillSwitch,
    },
    // Signed in to a Kestrel server: one step for "I think someone got in".
    ...(serverMe()
      ? [
          {
            id: "act-lockdown",
            group: "Actions",
            title: "Lock down",
            sub: "Stop everything and sign out every other device",
            icon: Power,
            keywords: "hacked breach someone got in sign out devices security",
            run: () => void lockDown(),
          } satisfies Result,
        ]
      : []),
    ...useDocs.getState().docs.map(
      (d): Result => ({
        id: `doc-${d.id}`,
        group: "Docs",
        title: d.title,
        sub: "Docs",
        body: d.body,
        icon: APPS.docs.icon,
        run: () => {
          useDocs.getState().setActive(d.id);
          openApp("docs");
        },
      }),
    ),
    // Open to-dos, so "charizard" finds the task about it.
    ...tasks
      .filter((t) => !t.doneAt)
      .map(
        (t): Result => ({
          id: `task-${t.id}`,
          group: "Tasks",
          title: t.title,
          sub: t.due ? `To-do · ${dueText(t.due)}` : "To-do",
          icon: ListTodo,
          keywords: `task todo ${t.notes}`,
          run: () => useWindows.getState().showHome(),
        }),
      ),
  ];

  if (!q) return pool.filter((r) => r.group === "Apps" || r.id === "act-drawer" || r.id === "act-expose" || r.id === "act-mutate");

  const ql = q.trim().toLowerCase();
  const ranked = pool
    .map((r) => {
      // A description counts only when it holds the words as typed ("sam" isn't in "stream").
      const subHit = fuzzyScore(q, r.sub ?? "");
      const s = Math.max(fuzzyScore(q, r.title), fuzzyScore(q, r.keywords ?? "") - 60, subHit >= 600 ? subHit - 120 : -1);
      // Words inside a doc: found when typed as they're written, and the line shows why.
      if (s <= 0 && r.body && ql.length >= 3) {
        const line = r.body.split("\n").find((l) => l.toLowerCase().includes(ql));
        if (line) return { r: { ...r, sub: plainLine(line, ql) }, s: 1 };
      }
      return { r, s };
    })
    .filter((x) => x.s > 0)
    .sort((a, b) => b.s - a.s)
    .slice(0, 9)
    .map((x) => x.r);
  // Keep each group contiguous, groups ordered by their best hit.
  const order = [...new Set(ranked.map((r) => r.group))];
  return order.flatMap((g) => ranked.filter((r) => r.group === g));
}

/** A doc line as plain words around the match: "…order 40 sleeves before Friday…". */
function plainLine(line: string, ql: string): string {
  const t = line
    .replace(/^\s*(#{1,6}|[-*]|\d+[.)]|- \[[ x]\])\s+/i, "")
    .replace(/\*\*|__|`|<\/?kbd>/g, "")
    // *italic* and _italic_ marks around words
    .replace(/(^|[\s("“])[*_]+(?=\S)|(?<=\S)[*_]+(?=$|[\s).,;:!?"”])/g, "$1")
    .trim()
    .replace(/\s*[;,:]+$/, "");
  const at = t.toLowerCase().indexOf(ql);
  if (t.length <= 80 || at < 0) return t.length <= 80 ? t : t.slice(0, 79) + "…";
  const from = Math.max(0, at - 30);
  return (from > 0 ? "…" : "") + t.slice(from, from + 78) + (from + 78 < t.length ? "…" : "");
}

/** A chat snippet as plain words: no **bold**, # headings, list marks, links or line breaks. */
export function plainChat(s: string): string {
  return s
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/(^|\n)\s*(-{3,}|\*{3,}|_{3,})\s*(?=\n|$)/g, "$1")
    .replace(/(?:Kestrel\/)?Drafts\/([^\s)]+)/g, "$1")
    .replace(/(^|\n)\s*(#{1,6}|[-*•]|\d+[.)])\s+/g, "$1")
    .replace(/\*\*|__|`|~~/g, "")
    .replace(/(^|\s)[*_]([^*_\n]+)[*_](?=\s|$|[.,!?])/g, "$1$2")
    .replace(/\s*\n+\s*/g, " · ")
    .replace(/^ · | · $/g, "")
    .trim();
}

/** "2026-12-04" → "due Friday", "due tomorrow", "3 days late". */
function dueText(due: string): string {
  const { text, late } = dueLabel(due, new Date());
  if (!text) return "";
  if (late) return text === "Yesterday" ? "due yesterday" : text;
  return `due ${text === "Today" || text === "Tomorrow" ? text.toLowerCase() : text}`;
}

function remoteResults(r: SearchResults): Result[] {
  const out: Result[] = [];
  for (const f of r.files)
    out.push({
      id: `file-${f.path}`,
      group: "Files",
      title: f.name,
      sub: homeRelative(f.parent),
      icon: f.isDir ? Folder : File,
      run: () => openApp("files", f.isDir ? { dir: f.path } : { dir: f.parent, select: f.path }),
    });
  for (const rec of r.records ?? [])
    out.push({
      id: `rec-${rec.app}-${rec.label}-${rec.detail}`,
      group: "In your apps",
      title: rec.label,
      sub: [rec.appTitle, twelveHour(rec.detail ?? "")].filter(Boolean).join(" · "),
      icon: AppWindow,
      run: () => openForged(rec.app, rec.label),
    });
  for (const m of r.messages)
    out.push({
      id: `chat-${m.id}`,
      group: "Chats",
      title: plainChat(m.snippet),
      sub: `${m.role === "user" ? "You" : "Kestrel"} · ${new Date(m.at).toLocaleDateString([], { month: "short", day: "numeric" })}`,
      icon: MessageSquare,
      run: () => useShell.getState().setDrawer(true),
    });
  for (const m of r.memories)
    out.push({
      id: `mem-${m.id}`,
      group: "Memory",
      title: m.content,
      sub: `Memory · ${m.kind}`,
      icon: Brain,
      run: () => openApp("vault", { section: "memory" }),
    });
  return out;
}

/** "/data/users/acct_…/files/Kestrel/Drafts" → "Home/Kestrel/Drafts": never a server's own path. */
function homeRelative(p: string): string {
  const m = /^(?:.*?\/files|\/home\/[^/]+|\/Users\/[^/]+|[A-Za-z]:\\Users\\[^\\]+)(?=[\\/]|$)/.exec(p);
  return m ? `Home${p.slice(m[0].length).replace(/\\/g, "/")}` : p;
}

export function SpotlightPalette() {
  const open = useShell((s) => s.spotlightOpen);
  const seed = useShell((s) => s.spotlightSeed);
  // Mount fresh on every open so state is initialized synchronously — no
  // effect can race (and scramble) the user's first keystrokes.
  return open ? <SpotlightPanel key={seed} seed={seed} /> : null;
}

function SpotlightPanel({ seed }: { seed: string }) {
  const setSpotlight = useShell((s) => s.setSpotlight);
  const spotlightOpen = true;
  const [query, setQuery] = useState(seed);
  const [sel, setSel] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const realmId = useActiveRealm().id;
  const [remote, setRemote] = useState<{ q: string; items: Result[] }>({ q: "", items: [] });
  // Files, chats and memory come from kestrel-core — debounced, and stale answers are dropped.
  useEffect(() => {
    const q = query.trim();
    if (q.length < 2 || q.startsWith("/")) return;
    let live = true;
    const t = window.setTimeout(() => {
      void searchAll(realmId, q)
        .then((r) => live && r && setRemote({ q, items: remoteResults(r) }))
        .catch(() => {});
    }, 120);
    return () => {
      live = false;
      window.clearTimeout(t);
    };
  }, [query, realmId]);
  const [tasks, setTasks] = useState<Task[]>([]);
  useEffect(() => {
    let live = true;
    void tasksApi
      .list()
      .then((t) => live && setTasks(t))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);
  const results = useMemo(() => {
    const local = spotlightOpen ? buildResults(query, tasks) : [];
    if (remote.q !== query.trim()) return local;
    // A person or entry in their own apps is what they're most likely after.
    const recs = remote.items.filter((r) => r.group === "In your apps");
    return [...recs, ...local, ...remote.items.filter((r) => r.group !== "In your apps")];
  }, [query, spotlightOpen, remote, tasks]);

  useEffect(() => {
    listRef.current?.querySelector(`[data-idx="${sel}"]`)?.scrollIntoView({ block: "nearest" });
  }, [sel]);

  const run = (r: Result | undefined) => {
    if (!r) return;
    setSpotlight(false);
    r.run();
  };

  let lastGroup = "";
  return (
    <div
      className="fixed inset-0 z-[9800] animate-k-fade bg-black/30"
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) setSpotlight(false);
      }}
    >
      <div
        role="dialog"
        aria-label="Spotlight"
        className="k-glass-strong !bg-[var(--k-panel)] k-shadow-pop absolute top-[18vh] left-1/2 w-[620px] max-w-[calc(100vw-32px)] -translate-x-1/2 animate-k-pop overflow-hidden rounded-[16px]"
      >
        <div className="flex h-[54px] items-center gap-3 px-4">
          {query.startsWith("/") ? <Wand2 className="size-[18px] text-accent" /> : <Search className="size-[18px] text-mute" />}
          <input
            ref={inputRef}
            autoFocus
            onFocus={(e) => {
              const l = e.currentTarget.value.length;
              e.currentTarget.setSelectionRange(l, l);
            }}
            // An app's sandbox finishing its load can pull focus into its frame, where typing and
            // Escape would go to the app: while Spotlight is open, the search box keeps it.
            onBlur={(e) => {
              const el = e.currentTarget;
              window.setTimeout(() => {
                if (el.isConnected && document.activeElement?.tagName === "IFRAME") el.focus();
              }, 0);
            }}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setSel(0);
            }}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setSel((s) => Math.min(results.length - 1, s + 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setSel((s) => Math.max(0, s - 1));
              } else if (e.key === "Enter") {
                e.preventDefault();
                run(results[sel]);
              } else if (e.key === "Escape") {
                e.preventDefault();
                setSpotlight(false);
              }
            }}
            placeholder="Search apps, to-dos, docs, files and chats"
            spellCheck={false}
            aria-label="Spotlight query"
            className="h-full flex-1 bg-transparent text-[17px] font-[450] tracking-[-0.01em] text-ink outline-none placeholder:text-faint"
          />
          <span className="k-kbd">esc</span>
        </div>
        {results.length > 0 && (
          <div ref={listRef} className="max-h-[384px] overflow-y-auto border-t border-white/[0.06] p-1.5">
            {results.map((r, i) => {
              const header = r.group !== lastGroup ? r.group : null;
              lastGroup = r.group;
              const Icon = r.icon;
              const active = i === sel;
              return (
                <div key={r.id}>
                  {header && <div className="k-label px-2.5 pt-2.5 pb-1.5">{header}</div>}
                  <button
                    data-idx={i}
                    onMouseMove={() => setSel(i)}
                    onClick={() => run(r)}
                    className={`flex h-[42px] w-full items-center gap-3 rounded-[9px] px-2.5 text-left ${active ? "bg-white/[0.08]" : ""}`}
                  >
                    <span
                      className={`grid size-[28px] shrink-0 place-items-center rounded-[8px] ${
                        active ? "bg-accent text-accent-ink" : "bg-white/[0.05] text-ink/80 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]"
                      }`}
                    >
                      <Icon className="size-[15px]" strokeWidth={1.75} />
                    </span>
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-[13px] font-medium text-ink">{r.title}</span>
                      {r.sub && <span className="block truncate text-[11.5px] text-faint">{r.sub}</span>}
                    </span>
                    {r.hint && <span className="k-kbd shrink-0">{r.hint}</span>}
                    {active && <CornerDownLeft className="size-3.5 shrink-0 text-faint" />}
                  </button>
                </div>
              );
            })}
          </div>
        )}
        {results.length === 0 && (
          <div className="border-t border-white/[0.06] px-4 py-6 text-center text-[12.5px] text-faint">
            Nothing matches “{query}”.{" "}
            <button
              className="text-accent hover:underline"
              onClick={() =>
                run({ id: "ask", group: "Actions", title: "", icon: Search, run: () => useShell.getState().askDrawer(query, false) })
              }
            >
              Ask Kestrel
            </button>
          </div>
        )}
        <div className="flex h-8 items-center gap-4 border-t border-white/[0.06] bg-black/20 px-4 text-[11px] text-faint">
          <span className="flex items-center gap-1.5 [@media(pointer:coarse)]:hidden">
            <span className="k-kbd">↑↓</span> navigate
          </span>
          <span className="flex items-center gap-1.5 [@media(pointer:coarse)]:hidden">
            <span className="k-kbd">↵</span> open
          </span>
          <span className="ml-auto">Searches apps, to-dos, docs, files and chats</span>
        </div>
      </div>
    </div>
  );
}

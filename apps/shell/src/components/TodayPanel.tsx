import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ArrowUp, CalendarDays, Check, Plus, X } from "lucide-react";
import type { Task } from "@kestrel/protocols";
import { hasHost, onTasks, tasksApi } from "../lib/host";
import { useActiveRealm, useRealms } from "../stores/realmStore";
import { useShell } from "../stores/shellStore";
import { MicButton } from "./MicButton";
import { useMutations } from "../stores/mutationStore";
import { InitiativeCard } from "./InitiativeCard";
import { CalendarToday } from "./CalendarToday";
import { RecentStrip } from "./RecentStrip";
import { InlineWidgets } from "./WidgetLayer";
import { useForge } from "../stores/forgeStore";
import { HomeApps } from "./HomeApps";
import { PINNED_CHAT_W, useAppearance } from "../stores/appearanceStore";
import { findShippable, markShipped } from "../lib/shipped";
import { ConnectorHealth } from "./ConnectorHealth";
import { WaitingOnYou } from "./WaitingOnYou";
import { BudgetNotice } from "./BudgetNotice";
import { RulesWaiting } from "./RulesWaiting";
import { openApp } from "../lib/actions";
import { todayWidth } from "../lib/layout";

const pad = (n: number) => String(n).padStart(2, "0");
export const dayKey = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const addDays = (d: Date, n: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);

function greeting(h: number) {
  if (h < 5) return "Still up";
  if (h < 12) return "Good morning";
  if (h < 17) return "Good afternoon";
  return "Good evening";
}

/** "Today", "Tomorrow", "Fri", "Dec 12", "3 days late". */
export function dueLabel(due: string, now: Date): { text: string; late: boolean } {
  if (!due) return { text: "", late: false };
  const today = dayKey(now);
  if (due === today) return { text: "Today", late: false };
  if (due === dayKey(addDays(now, 1))) return { text: "Tomorrow", late: false };
  const [y, m, d] = due.split("-").map(Number);
  const date = new Date(y!, m! - 1, d!);
  const days = Math.round((date.getTime() - new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()) / 86_400_000);
  if (days < 0) return { text: days === -1 ? "Yesterday" : `${-days} days late`, late: true };
  if (days < 7) return { text: date.toLocaleDateString(undefined, { weekday: "short" }), late: false };
  const year = date.getFullYear() !== now.getFullYear() ? "numeric" : undefined;
  return { text: date.toLocaleDateString(undefined, { month: "short", day: "numeric", year }), late: false };
}

type Group = { key: string; label: string; items: Task[] };

export function groupTasks(tasks: Task[], now: Date): Group[] {
  const today = dayKey(now);
  const week = dayKey(addDays(now, 7));
  const g: Record<string, Task[]> = { late: [], today: [], soon: [], later: [], done: [] };
  for (const t of tasks) {
    if (t.doneAt) g.done!.push(t);
    else if (!t.due) g.later!.push(t);
    else if (t.due < today) g.late!.push(t);
    else if (t.due === today) g.today!.push(t);
    else if (t.due <= week) g.soon!.push(t);
    else g.later!.push(t);
  }
  const labels: [string, string][] = [
    ["late", "Overdue"],
    ["today", "Today"],
    ["soon", "Next 7 days"],
    ["later", "Later"],
    ["done", "Done"],
  ];
  return labels.map(([key, label]) => ({ key, label, items: g[key]! })).filter((x) => x.items.length);
}

function TaskRow({
  t,
  index = 0,
  now,
  showSpace,
  settling = false,
  onToggle,
  onDelete,
  onRename,
}: {
  t: Task;
  index?: number;
  now: Date;
  showSpace: boolean;
  /** Just ticked: shown checked in place for a moment before it moves to Done. */
  settling?: boolean;
  onToggle: () => void;
  onDelete: () => void;
  onRename: (title: string) => void;
}) {
  const [editing, setEditing] = useState(false);
  const found = useRealms((s) => s.realms.find((r) => r.id === t.realmId));
  const realm = showSpace ? found : undefined;
  const due = dueLabel(t.due, now);
  const done = !!t.doneAt || settling;
  // A task made with a draft ("Send reminder to Mrs. Ortiz", notes "Kestrel/Drafts/…") opens it.
  // A draft's name can have spaces ("Kestrel/Drafts/Maple Street receipts.md"): up to its extension.
  const text = `${t.title} ${t.notes ?? ""}`;
  const draft =
    text.match(/Kestrel\/Drafts\/[^"”'\n]+?\.(?:md|txt|eml)\b/)?.[0] ??
    text.match(/Kestrel\/Drafts\/[^\s"”')]+/)?.[0]?.replace(/[.,;:]+$/, "");
  return (
    <li
      className="group/task flex animate-k-step-in items-start gap-3 rounded-[10px] px-2 py-2 transition-colors hover:bg-white/[0.035]"
      style={{ animationDelay: `${Math.min(index, 12) * 35}ms` }}
    >
      <button
        onClick={onToggle}
        aria-label={done ? `Mark “${t.title}” not done` : `Done: ${t.title}`}
        className={`relative mt-[1px] grid size-[20px] shrink-0 place-items-center rounded-full transition-[background,box-shadow,transform] before:absolute before:-inset-3 before:content-[''] active:scale-90 [@media(pointer:coarse)]:size-[24px] ${
          done
            ? "bg-accent text-accent-ink"
            : "shadow-[inset_0_0_0_1.5px_rgb(var(--k-hi)/0.28)] hover:shadow-[inset_0_0_0_1.5px_var(--k-accent)]"
        }`}
      >
        {done && <Check className="size-3 animate-k-check" strokeWidth={3} />}
      </button>
      <div className="min-w-0 flex-1">
        {editing ? (
          // Mounted fresh each time, so the first keystrokes are never lost.
          <input
            autoFocus
            defaultValue={t.title}
            aria-label="Task title"
            className="-my-0.5 w-full rounded-[6px] bg-white/[0.05] px-1.5 py-0.5 text-[14px] leading-snug text-ink outline-none shadow-[inset_0_0_0_1px_var(--k-accent)]"
            onFocus={(e) => e.currentTarget.select()}
            onKeyDown={(e) => {
              if (e.key === "Enter") e.currentTarget.blur();
              if (e.key === "Escape") {
                e.currentTarget.value = t.title;
                e.currentTarget.blur();
              }
            }}
            onBlur={(e) => {
              const v = e.currentTarget.value.trim();
              setEditing(false);
              if (v && v !== t.title) onRename(v);
            }}
          />
        ) : (
          <div
            className={`text-[14px] leading-snug ${done ? "text-faint line-through decoration-white/25" : "cursor-text text-ink"}`}
            onClick={() => !done && setEditing(true)}
            title={done ? undefined : "Click to edit"}
          >
            {t.title}
          </div>
        )}
        {(due.text || realm || draft || t.source === "agent") && !done && (
          <div className="mt-0.5 flex flex-wrap items-center gap-x-2 text-[11.5px] text-faint">
            {due.text && <span className={due.late ? "font-medium text-accent" : "text-mute"}>{due.text}</span>}
            {realm && (
              <span className="inline-flex items-center gap-1">
                <span className="size-[6px] rounded-full" style={{ background: realm.accentColor }} />
                {realm.name}
              </span>
            )}
            {draft && (
              <button
                className="relative font-medium text-accent hover:underline before:absolute before:-inset-x-2 before:-inset-y-3 before:content-['']"
                onClick={() => {
                  const at = draft.lastIndexOf("/");
                  openApp("files", { dir: draft.slice(0, at), select: draft.slice(at + 1) });
                }}
              >
                Open draft
              </button>
            )}
            {t.source === "agent" && <span>added by Kestrel</span>}
          </div>
        )}
      </div>
      <button
        onClick={onDelete}
        aria-label={`Delete “${t.title}”`}
        className="-my-2 -mr-1 grid size-6 shrink-0 place-items-center rounded-[6px] text-faint opacity-0 [@media(pointer:coarse)]:size-11 transition-opacity group-hover/task:opacity-100 hover:bg-white/[0.06] hover:text-ink focus-visible:opacity-100 [@media(hover:none)]:opacity-60"
      >
        <X className="size-3.5" />
      </button>
    </li>
  );
}

/**
 * The home screen: today's date, your tasks (yours and the ones Kestrel added from chats,
 * meetings and your files) and one place to ask. Lives on the desktop, under windows.
 */
export function TodayPanel() {
  const realm = useActiveRealm();
  const [tasks, setTasks] = useState<Task[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [now, setNow] = useState(() => new Date());
  const [title, setTitle] = useState("");
  const [due, setDue] = useState("");
  const [error, setError] = useState<string | null>(null);
  const dateRef = useRef<HTMLInputElement>(null);
  const host = hasHost();
  // With no widgets beside it, Today can use the room (iPad portrait was half empty).
  const hasWidgets = useMutations((s) => s.widgets.length > 0);
  const [vw, setVw] = useState(() => window.innerWidth);
  useEffect(() => {
    const on = () => setVw(window.innerWidth);
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);
  const hasApps = useForge((s) => s.apps.length > 0);

  // Deletes still showing their Undo (see `remove`): hidden from every reload meanwhile.
  const pending = useRef(new Map<string, number>());
  const load = useCallback(async () => {
    try {
      const all = await tasksApi.list();
      setTasks(all.filter((t) => !pending.current.has(t.id)));
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoaded(true);
    }
  }, []);

  useEffect(() => {
    void load();
    let off: (() => void) | undefined;
    void onTasks(() => void load()).then((u) => (off = u));
    // On the minute, so the time here matches the menu bar's (live check: 8:48 under 8:49).
    let tick = 0;
    const next = () => {
      tick = window.setTimeout(
        () => {
          setNow(new Date());
          next();
        },
        60_000 - (Date.now() % 60_000) + 20,
      );
    };
    next();
    const focus = () => void load();
    window.addEventListener("focus", focus);
    return () => {
      off?.();
      window.clearTimeout(tick);
      window.removeEventListener("focus", focus);
    };
  }, [load]);

  const groups = useMemo(() => groupTasks(tasks, now), [tasks, now]);
  const open = tasks.filter((t) => !t.doneAt).length;
  // Name the space on each task only when the list spans more than one.
  const showSpace = new Set(tasks.map((t) => t.realmId)).size > 1;

  const add = async () => {
    const t = title.trim();
    if (!t) return;
    setTitle("");
    setDue("");
    try {
      const made = await tasksApi.add(realm.id, t, due);
      setTasks((l) => [made, ...l]);
      void load();
    } catch (e) {
      setTitle(t);
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  const [settling, setSettling] = useState<Set<string>>(() => new Set());
  const toggle = async (t: Task, undoing = false) => {
    const done = !t.doneAt;
    const apply = () => setTasks((l) => l.map((x) => (x.id === t.id ? { ...x, doneAt: done ? Date.now() : null } : x)));
    if (done) {
      // The tick shows where it was tapped (check + strike-through), then the row moves on.
      setSettling((s) => new Set(s).add(t.id));
      window.setTimeout(() => {
        apply();
        setSettling((s) => {
          const n = new Set(s);
          n.delete(t.id);
          return n;
        });
      }, 650);
      if (!undoing) {
        useShell.getState().toast({
          title: `Done: ${t.title}`,
          action: { label: "Undo", run: () => void toggle({ ...t, doneAt: Date.now() }, true) },
        });
        // "Ship Mew ex" ticked: offer to mark that order Shipped where it's kept (one tap, undoable).
        void findShippable(t.title)
          .then((found) => {
            if (!found.length) return;
            const where = [...new Set(found.map((f) => f.title))].join(" and ");
            useShell.getState().toast({
              title: `Mark ${found[0]!.name} Shipped in ${where}?`,
              action: {
                label: "Mark shipped",
                run: () =>
                  void markShipped(found).then((undo) =>
                    useShell.getState().toast({
                      title: `${found[0]!.name} is Shipped in ${where}`,
                      action: { label: "Undo", run: () => void undo() },
                    }),
                  ),
              },
            });
          })
          .catch(() => {});
      }
    } else apply();
    try {
      await tasksApi.done(t.id, done);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      void load();
    }
  };

  // A delete waits while its Undo is on screen, so Undo brings back the very same task
  // (notes, draft link and all). Leaving the page finishes any that are waiting.
  const commitRemove = useCallback(
    async (id: string) => {
      window.clearTimeout(pending.current.get(id));
      pending.current.delete(id);
      try {
        await tasksApi.remove(id);
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
        void load();
      }
    },
    [load],
  );
  useEffect(() => {
    const flush = () => pending.current.forEach((_, id) => void commitRemove(id));
    window.addEventListener("pagehide", flush);
    return () => {
      window.removeEventListener("pagehide", flush);
      flush();
    };
  }, [commitRemove]);
  const remove = (t: Task) => {
    setTasks((l) => l.filter((x) => x.id !== t.id));
    pending.current.set(
      t.id,
      window.setTimeout(() => void commitRemove(t.id), 10_000),
    );
    useShell.getState().toast({
      title: `Deleted: ${t.title}`,
      action: {
        label: "Undo",
        run: () => {
          window.clearTimeout(pending.current.get(t.id));
          pending.current.delete(t.id);
          setTasks((l) => (l.some((x) => x.id === t.id) ? l : [t, ...l]));
        },
      },
    });
  };

  const rename = async (t: Task, title: string) => {
    setTasks((l) => l.map((x) => (x.id === t.id ? { ...x, title } : x)));
    try {
      await tasksApi.edit(t.id, { title });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      void load();
    }
  };

  // One tap clears everything Kestrel put on the list that they haven't done.
  const fromKestrel = tasks.filter((t) => t.source === "agent" && !t.doneAt);
  const [confirmClear, setConfirmClear] = useState(false);
  const clearKestrels = async () => {
    const ids = new Set(fromKestrel.map((t) => t.id));
    setTasks((l) => l.filter((x) => !ids.has(x.id)));
    try {
      for (const id of ids) await tasksApi.remove(id);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      void load();
    }
  };

  const ask = (text = "") => useShell.getState().askDrawer(text, !!text);
  // With the chat open its own box is the one to type in; Today keeps the room for what they track.
  const chatOpen = useShell((st) => st.drawerOpen);

  const dateText = now.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });
  const time = now.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

  // Room for two columns (no widgets beside Today, the chat not taking the right side): the
  // list on the left, their apps and what's on today on the right.
  const chatPinned = useAppearance((s) => s.appearance.chat === "pinned");
  const inset = (chatOpen || chatPinned) && vw >= 1100 ? PINNED_CHAT_W : 0;
  const wide = !hasWidgets && vw - inset >= 1000;
  // The how-to hint is for a first look only: gone once they have an app or a task.
  const fresh = loaded && host && tasks.length === 0 && !hasApps;

  const askBox = !chatOpen && (
    <div className="shrink-0 pb-3">
      <div className="k-glass-strong flex items-center gap-2 rounded-[16px] p-2 pl-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.09),0_8px_30px_-12px_rgb(0_0_0/0.6)] transition-shadow focus-within:shadow-[inset_0_0_0_1px_var(--k-accent)] hover:shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.16),0_8px_30px_-12px_rgb(0_0_0/0.6)]">
        <button
          className="min-w-0 flex-1 truncate py-2 text-left text-[15px] text-faint [@media(pointer:coarse)]:h-11"
          onClick={() => ask()}
          aria-label="Ask Kestrel"
        >
          Ask Kestrel anything…
        </button>
        <MicButton size={36} onText={() => {}} onDone={(t) => ask(t)} />
        <button
          className="k-btn k-btn-accent !h-9 !w-9 !rounded-[11px] !px-0 [@media(pointer:coarse)]:!size-11"
          aria-label="Open chat"
          onClick={() => ask()}
        >
          <ArrowUp className="size-4" />
        </button>
      </div>
      {host && (
        <div
          className="mt-2.5 flex gap-1.5 overflow-x-auto [scrollbar-width:none] max-sm:pr-6 max-sm:[mask-image:linear-gradient(to_right,#000_82%,transparent)]"
          aria-label="Quick asks"
        >
          {QUICK_ASKS.map((q) => (
            <button
              key={q.label}
              className="shrink-0 rounded-full bg-white/[0.045] px-3 py-1.5 text-[12.5px] text-mute shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.06)] transition-colors hover:bg-white/[0.08] hover:text-ink [@media(pointer:coarse)]:py-2.5"
              onClick={() => useShell.getState().askDrawer(q.text, q.send)}
            >
              {q.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );

  const taskList = (
    <div className="k-glass-strong flex min-h-0 flex-col overflow-hidden rounded-[18px] shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)]">
      <form
        className="flex shrink-0 items-center gap-2 px-3 py-2.5"
        onSubmit={(e) => {
          e.preventDefault();
          void add();
        }}
      >
        <Plus className="size-4 shrink-0 text-faint" />
        <input
          className="min-w-0 flex-1 bg-transparent py-1 text-[14px] text-ink outline-none placeholder:text-faint [@media(pointer:coarse)]:h-11"
          placeholder="Add a task"
          aria-label="New task"
          value={title}
          disabled={!host}
          onChange={(e) => setTitle(e.target.value)}
        />
        <label
          className={`relative inline-flex h-7 min-w-7 shrink-0 cursor-pointer items-center justify-center gap-1 rounded-[7px] px-2 text-[11.5px] [@media(pointer:coarse)]:h-11 [@media(pointer:coarse)]:min-w-11 transition-colors ${
            due ? "bg-accent/15 text-ink" : "text-faint hover:bg-white/[0.05] hover:text-mute"
          }`}
          title="Due date"
        >
          <CalendarDays className="size-3.5" />
          {due ? dueLabel(due, now).text : <span className="sr-only">Due date</span>}
          <input
            ref={dateRef}
            type="date"
            aria-label="Due date"
            className="absolute inset-0 cursor-pointer opacity-0"
            value={due}
            onChange={(e) => setDue(e.target.value)}
          />
        </label>
        <button
          type="submit"
          className="k-btn k-btn-accent !h-7 !px-2.5 !text-[12px] [@media(pointer:coarse)]:!h-11 [@media(pointer:coarse)]:!px-4"
          disabled={!title.trim()}
        >
          Add
        </button>
      </form>

      {error && (
        <div className="mx-3 mt-2 rounded-[8px] bg-danger/12 px-3 py-2 text-[12px] text-ink" role="alert">
          {error}
        </div>
      )}

      {/* The list fades out at the bottom instead of cutting a row in half. */}
      <div className="min-h-0 overflow-y-auto border-t border-line px-2 pt-2 pb-4 max-sm:pb-16 [mask-image:linear-gradient(to_bottom,#000_calc(100%-16px),transparent)]">
        <WaitingOnYou />
        <BudgetNotice />
        <RulesWaiting />
        {!wide && <CalendarToday />}
        {/* An iPad beside the chat: widgets (who owes, what's next) first, in sight. */}
        <InlineWidgets place="top" listEmpty={loaded && tasks.length === 0} />
        {!wide && loaded && host && tasks.length === 0 && (
          <div className="pt-1 pb-2">
            <HomeApps columns={2} />
          </div>
        )}
        {fresh && (
          // The header already says the list is empty (review 140 read it twice): only the hint.
          // Phones skip it, so their widgets show without scrolling.
          <p className="px-3 py-5 text-[13px] leading-relaxed text-mute max-sm:hidden">
            Add something above, or tell Kestrel “remind me to call the bank Friday” and it lands here. Meeting notes and files you share
            become tasks too.
          </p>
        )}
        {wide && loaded && host && hasApps && tasks.length === 0 && (
          <p className="px-2 py-4 text-[13px] text-faint">
            To-dos you add, or that Kestrel finds in your chats and meetings, show up here.
          </p>
        )}
        {groups.map((g) => (
          <div key={g.key} className="mb-2">
            <h2
              className={`px-2 pt-2 pb-1 text-[11px] font-semibold tracking-[0.06em] uppercase ${g.key === "late" ? "text-accent" : "text-faint"}`}
            >
              {g.label}
              <span className="ml-1.5 font-normal text-faint">{g.items.length}</span>
            </h2>
            <ul>
              {g.items.map((t, n) => (
                <TaskRow
                  key={t.id}
                  t={t}
                  index={n}
                  now={now}
                  showSpace={showSpace}
                  settling={settling.has(t.id)}
                  onToggle={() => void toggle(t)}
                  onDelete={() => remove(t)}
                  onRename={(title) => void rename(t, title)}
                />
              ))}
            </ul>
          </div>
        ))}
        {/* Their apps stay one tap away under the list, not only while it's empty. */}
        {!wide && loaded && host && tasks.length > 0 && (
          <div className="pt-2 pb-2">
            <HomeApps columns={2} />
          </div>
        )}
        {/* On a phone their widgets follow the list: wrapped to the screen, under their tasks. */}
        <InlineWidgets place="bottom" listEmpty={loaded && tasks.length === 0} />
        {/* Their list comes first on a small screen; what agents did sits below it. */}
        {!wide && <RecentStrip />}
        {!wide && <ConnectorHealth />}
        {!wide && <InitiativeCard />}
      </div>
    </div>
  );

  return (
    <section
      aria-label="Today"
      data-testid="today"
      className={`pointer-events-auto absolute top-[44px] bottom-[104px] max-[499px]:bottom-[116px] left-4 flex animate-k-fade flex-col sm:left-6 ${
        wide
          ? "w-[min(1040px,calc(100vw-48px))] sm:left-[max(24px,calc(50vw-520px))]"
          : hasWidgets
            ? ""
            : "w-[min(680px,calc(100vw-32px))] sm:left-[max(24px,calc(50vw-340px))]"
      }`}
      style={hasWidgets ? { width: todayWidth(vw) } : undefined}
    >
      <header className="shrink-0 px-1 pt-[clamp(12px,6vh,64px)] pb-5 max-sm:pt-1 max-sm:pb-3">
        <p className="text-[13px] font-medium text-mute">
          {dateText} · {time}
        </p>
        <h1 className="mt-1.5 text-[34px] leading-[1.1] max-sm:mt-1 max-sm:text-[26px] font-semibold tracking-[-0.02em] text-ink">
          {greeting(now.getHours())}.
        </h1>
        <p className="mt-1 text-[14px] text-mute">
          {!host
            ? "This preview has no Kestrel behind it, so there's nothing to show."
            : !loaded
              ? " "
              : open === 0
                ? tasks.length === 0
                  ? "Nothing on your to-do list."
                  : "Everything on your list is done."
                : `${open} thing${open === 1 ? "" : "s"} on your list${groups[0]?.key === "late" ? `, ${groups[0].items.length} overdue` : ""}.`}
          {fromKestrel.length >= 2 && " "}
          {fromKestrel.length >= 2 &&
            (confirmClear ? (
              <span className="ml-2 text-[12.5px] text-mute" role="group" aria-label="Confirm clearing">
                Remove the {fromKestrel.length} tasks Kestrel added?{" "}
                <button
                  className="ml-1 font-medium text-danger hover:underline"
                  onClick={() => {
                    setConfirmClear(false);
                    void clearKestrels();
                  }}
                  data-testid="clear-kestrel-confirm"
                >
                  Remove
                </button>
                <button className="ml-2 text-faint hover:text-ink hover:underline" onClick={() => setConfirmClear(false)}>
                  Keep
                </button>
              </span>
            ) : (
              <button
                className="relative ml-2 text-[12.5px] text-faint underline-offset-2 hover:text-ink hover:underline before:absolute before:-inset-x-2 before:-inset-y-3 before:content-['']"
                onClick={() => setConfirmClear(true)}
                data-testid="clear-kestrel-tasks"
              >
                Clear {fromKestrel.length} added by Kestrel
              </button>
            ))}
        </p>
      </header>

      {wide ? (
        <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)_minmax(300px,360px)] gap-6">
          {/* Asking comes first: the one box that does anything, then the list it feeds. */}
          <div className="flex min-h-0 flex-col">
            {askBox}
            {taskList}
            <RecentStrip />
          </div>
          <aside
            aria-label="Apps and today"
            className="min-h-0 space-y-5 overflow-y-auto pb-6 [scrollbar-width:none] [mask-image:linear-gradient(to_bottom,#000_calc(100%-20px),transparent)]"
          >
            {loaded && host && <HomeApps showEmpty />}
            <CalendarToday card />
            <ConnectorHealth />
            <InitiativeCard feed />
          </aside>
        </div>
      ) : (
        <>
          {askBox}
          {taskList}
        </>
      )}
    </section>
  );
}

/** One tap to the asks people make most; "make an app" waits for them to finish the sentence. */
const QUICK_ASKS = [
  { label: "Plan my day", text: "Plan my day from my tasks and calendar.", send: true },
  { label: "What needs me?", text: "What needs me today? Keep it short.", send: true },
  { label: "Make an app", text: "Make me an app that ", send: false },
  { label: "Catch me up", text: "Catch me up on what happened since I was last here.", send: true },
];

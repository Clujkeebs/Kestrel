import { plainText, withoutDoneNote } from "../lib/plainText";
import { useCallback, useEffect, useState } from "react";
import { Check, ChevronDown, CircleDot, Play } from "lucide-react";
import type { InitiativeEntry, InitiativeStatus } from "@kestrel/protocols";
import { hasHost, initiative, onInitiative, onTasks } from "../lib/host";
import { relativeTime } from "../lib/time";
import { useShell } from "../stores/shellStore";
import { openApp } from "../lib/actions";

const clock = (ms: number) => new Date(ms).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

/** "**Card Inventory app** — built and open…" → headline + the rest, markdown marks gone. */
function split(item: string): [string, string] {
  const t = item
    .replace(/\*\*/g, "")
    .replace(/`/g, "")
    // "the UpcomingWeddings widget" → "the Upcoming Weddings widget": code names read as words.
    .replace(/\b((?:[A-Z][a-z]+){2,})(?= (?:(?:desktop|home|home screen|Today) )?(?:widgets?|apps?|routines?|box)\b)/g, (m) =>
      m.replace(/([a-z])([A-Z])/g, "$1 $2"),
    );
  const i = t.search(/ — | - |: /);
  return i > 0 && i < 90 ? [t.slice(0, i), t.slice(i).replace(/^ ?[—:-] ?/, "")] : [t, ""];
}

/** A file it mentions ("Kestrel/Drafts/launch.md"), to open from Today. */
const FILE = /\b((?:Kestrel|Context)\/[^\s,;:)`"']+\.[A-Za-z0-9]{1,6})/;

function Item({ text, needs, onHandled }: { text: string; needs?: boolean; onHandled?: () => void }) {
  const [head, rest] = split(text);
  const file = FILE.exec(text.replace(/`/g, ""))?.[1];
  const [open, setOpen] = useState(false);
  const Icon = needs ? CircleDot : Check;
  return (
    <div className="group/item flex items-start gap-1" data-testid={needs ? "initiative-needs" : undefined}>
      <button
        className="flex min-w-0 flex-1 gap-2 rounded-[6px] py-1 text-left text-[13px] leading-snug hover:bg-white/[0.03]"
        onClick={() => setOpen(!open)}
      >
        <Icon className={`mt-[3px] size-3.5 shrink-0 ${needs ? "text-mute" : "text-accent"}`} />
        <span className="min-w-0">
          {needs && <span className="text-mute">Needs you · </span>}
          <span className="text-ink">{head}</span>
          {rest && <span className={`text-[12px] text-mute ${open ? "block" : "line-clamp-1"}`}>{rest}</span>}
        </span>
      </button>
      {file && (
        <button
          className="mt-0.5 h-6 shrink-0 rounded-[6px] px-2 text-[11.5px] text-mute hover:bg-white/[0.06] hover:text-ink"
          onClick={() => {
            const at = file.lastIndexOf("/");
            openApp("files", { dir: file.slice(0, at), select: file.slice(at + 1) });
          }}
          title={file}
        >
          Open
        </button>
      )}
      {needs && (
        <button
          className="mt-0.5 h-6 shrink-0 rounded-[6px] bg-white/[0.06] px-2 text-[11.5px] text-ink hover:bg-white/[0.1]"
          onClick={() => {
            useShell
              .getState()
              .askDrawer(
                `You raised this while working on your own: "${text}". Let's handle it now — do every part you can, and ask me only for what truly needs me.`,
                true,
              );
            // It's in the chat now: Today stops asking.
            onHandled?.();
          }}
        >
          {/\?|^(confirm|decide|choose|tell me|which)\b/i.test(text.trim()) ? "Answer" : "Do it"}
        </button>
      )}
      {needs && onHandled && (
        <button
          className="mt-0.5 h-6 shrink-0 rounded-[6px] px-2 text-[11.5px] text-mute hover:bg-white/[0.06] hover:text-ink"
          onClick={onHandled}
          title="You already handled this: it leaves Today"
        >
          Done
        </button>
      )}
    </div>
  );
}

function Entry({ e, first, newest }: { e: InitiativeEntry; first: boolean; newest: boolean }) {
  const [open, setOpen] = useState(first);
  const [all, setAll] = useState(false);
  const [handled, setHandled] = useState<string[]>([]);
  const needs = e.needs.filter((n) => !handled.includes(n));
  const resolve = (n: string) => {
    setHandled((h) => [...h, n]);
    void initiative.resolve(e.id, n).catch(() => setHandled((h) => h.filter((x) => x !== n)));
  };
  const count = `${e.done.length} done${newest && needs.length ? ` · ${needs.length} need you` : ""}`;
  return (
    <div className="px-2 py-1.5" data-testid="initiative-entry">
      <button className="flex w-full items-center gap-1.5 text-left text-[11.5px] text-faint" onClick={() => setOpen(!open)}>
        <ChevronDown className={`size-3 transition-transform ${open ? "" : "-rotate-90"}`} />
        <span>{relativeTime(e.at)}</span>
        <span className="text-faint/70">·</span>
        <span className={e.status === "error" ? "text-danger" : ""}>{e.status === "error" ? "didn't finish" : count}</span>
      </button>
      {open && (
        <div className="mt-1 pl-[18px]">
          {e.status === "error" ? (
            <p className="text-[12.5px] leading-snug text-mute">{e.report.slice(0, 240)}</p>
          ) : (
            <>
              {/* Older runs' asks were usually handled since: only the newest run asks, first. */}
              {newest && needs.map((d) => <Item key={`n${d}`} text={d} needs onHandled={() => resolve(d)} />)}
              {(all ? e.done : e.done.slice(0, 4)).map((d, i) => (
                <Item key={`d${i}`} text={d} />
              ))}
              {e.done.length > 4 && (
                <button className="py-0.5 pl-[22px] text-[11.5px] text-faint hover:text-mute" onClick={() => setAll(!all)}>
                  {all ? "Fewer" : `${e.done.length - 4} more done`}
                </button>
              )}
              {e.done.length === 0 && needs.length === 0 && <p className="text-[12.5px] text-mute">{e.report.slice(0, 240)}</p>}
            </>
          )}
        </div>
      )}
    </div>
  );
}

/**
 * Kestrel's own work on Today: what it did for you while you were away (the initiative
 * engine runs every few hours in the daytime), what needs you, and the switch.
 */
export function InitiativeCard({ feed = false }: { feed?: boolean }) {
  const [st, setSt] = useState<InitiativeStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const load = useCallback(() => {
    void initiative
      .status()
      .then((s) => setSt(s))
      .catch(() => setSt(null));
  }, []);

  useEffect(() => {
    if (!hasHost()) return;
    load();
    let off1: (() => void) | undefined;
    let off2: (() => void) | undefined;
    void onInitiative(() => load()).then((u) => (off1 = u));
    void onTasks(() => load()).then((u) => (off2 = u));
    const t = window.setInterval(load, 60_000);
    return () => {
      off1?.();
      off2?.();
      window.clearInterval(t);
    };
  }, [load]);

  if (!st) return null;
  const act = async (fn: () => Promise<void>) => {
    setError(null);
    try {
      await fn();
      load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  const status = !st.enabled
    ? "Off. Turn it on and Kestrel works on your goals by itself every few hours, on the free model, so it costs nothing."
    : st.running
      ? "Working on your goals now…"
      : st.nextAt
        ? `Works on your goals every few hours on the free model · next at ${clock(st.nextAt)}`
        : "Works on your goals every few hours on the free model.";
  const shown = more ? st.entries : st.entries.slice(0, 2);

  return (
    <div
      className={`rounded-[14px] bg-white/[0.035] py-1.5 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/${feed ? "0.07" : "0.06"})] ${feed ? "" : "mb-2"}`}
      data-testid="initiative"
    >
      <div className="flex items-center gap-2 px-3 pt-1">
        <h3 className="flex-1 text-[11px] font-semibold tracking-[0.06em] text-faint uppercase">On its own</h3>
        {st.enabled && !st.running && (
          <button
            className="inline-flex h-6 items-center gap-1 rounded-[6px] px-1.5 text-[11.5px] text-mute hover:bg-white/[0.06] hover:text-ink [@media(pointer:coarse)]:h-11 [@media(pointer:coarse)]:px-3"
            onClick={() => void act(initiative.runNow)}
            title="Work on my goals now"
          >
            <Play className="size-3" /> Now
          </button>
        )}
        <button
          role="switch"
          aria-checked={st.enabled}
          aria-label="Kestrel works on its own"
          onClick={() => void act(() => initiative.set(!st.enabled))}
          className={`relative h-[24px] w-[42px] shrink-0 rounded-full transition-colors before:absolute before:-inset-2.5 before:content-[''] ${st.enabled ? "bg-accent" : "bg-white/15"}`}
        >
          <span
            className={`absolute top-[2px] size-[20px] rounded-full bg-[#fff] shadow-[0_1px_3px_rgb(0_0_0/0.4)] transition-[left] ${st.enabled ? "left-[20px]" : "left-[2px]"}`}
          />
        </button>
      </div>
      <p className={`px-3 pt-0.5 pb-1 text-[12px] ${st.running ? "text-ink" : "text-mute"}`} data-testid="initiative-status">
        {status}
      </p>
      {st.enabled && !st.running && st.entries.length === 0 && !st.hasContext && (
        <p className="px-3 pb-1.5 text-[12px] leading-snug text-faint">
          It starts once it has something to work from: a task, something it remembers about you, or a file in Context.
        </p>
      )}
      {shown.map((e, i) => (
        // Your list matters most: runs start folded (with their counts), one tap opens them.
        // Beside the list (a wide Home) the newest run reads open, as a feed.
        <Entry key={e.id} e={e} first={feed && i === 0} newest={i === 0} />
      ))}
      {(st.routineRuns ?? []).length > 0 && (
        <div className="mt-1 border-t border-line px-3 pt-2 pb-1" data-testid="routine-runs">
          <div className="pb-1 text-[11px] font-semibold tracking-[0.06em] text-faint uppercase">From your routines</div>
          {/* One line per routine: its newest run (an older result is out of date), and the
              result itself, not the run's notes. */}
          {st.routineRuns
            .filter((r, i, all) => all.findIndex((x) => x.name === r.name) === i)
            .slice(0, 3)
            .map((r) => (
              <button
                key={r.id}
                className="block w-full rounded-[6px] py-1 text-left hover:bg-white/[0.03]"
                onClick={() => openApp("routines", { show: r.name, showAt: Date.now() })}
              >
                <span className="text-[13px] text-ink">{r.name}</span>
                <span className="ml-1.5 text-[11.5px] text-faint">
                  {relativeTime(r.at)} · {clock(r.at)}
                  {r.status === "needs_you" ? " · needs you" : r.status === "error" ? " · didn't finish" : ""}
                </span>
                <span className="line-clamp-2 text-[12px] leading-snug text-mute">
                  {plainText(
                    (
                      withoutDoneNote(r.summary)
                        .split("\n\n")
                        .filter((p) => p.trim())
                        .pop() ?? ""
                    )
                      // A list reads as "a · b · c" on one line, not run together.
                      .replace(/:?\s*\n\s*(?:[-*•]|\d+[.)])\s+/g, (m) => (m.trimStart().startsWith(":") ? ": " : " · "))
                      .replace(/^\s*(?:[-*•]|\d+[.)])\s+/, "")
                      // A list already flattened onto one line ("…: - Maya — $120 - Ethan…").
                      .replace(/:\s+[-*•]\s+/g, ": ")
                      .replace(/\s+[-*•]\s+(?=\S)/g, " · "),
                  )}
                </span>
              </button>
            ))}
        </div>
      )}
      {st.entries.length > 2 && (
        <button className="px-3 pb-1 text-[11.5px] text-faint hover:text-mute" onClick={() => setMore(!more)}>
          {more ? "Show less" : `Earlier (${st.entries.length - 2})`}
        </button>
      )}
      {error && <p className="px-3 pb-1 text-[12px] text-danger">{error}</p>}
    </div>
  );
}

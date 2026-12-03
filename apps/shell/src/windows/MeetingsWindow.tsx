import { useCallback, useEffect, useRef, useState } from "react";
import { Circle, FileText, ListChecks, Mic, Square } from "lucide-react";
import type { FileEntry } from "@kestrel/protocols";
import { files, hasHost } from "../lib/host";
import { canListen, record } from "../lib/voice";
import { relativeTime } from "../lib/time";
import { Markdown } from "../lib/markdown";
import { useShell } from "../stores/shellStore";

const FOLDER = "Meetings";
const err = (e: unknown) => (e instanceof Error ? e.message : String(e));

interface Line {
  at: number;
  text: string;
}

/** UTF-8 text → base64 for {@link files.upload}. */
export function textToBase64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let bin = "";
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(bin);
}

const clock = (ms: number) => {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const mm = String(Math.floor((s % 3600) / 60)).padStart(2, "0");
  const ss = String(s % 60).padStart(2, "0");
  return h ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
};

/** The saved file: a heading, when it was, and the transcript with times from the start. */
export function meetingMarkdown(title: string, startedAt: Date, lines: Line[]): string {
  const when = startedAt.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
  const body = lines.map((l) => `[${clock(l.at)}] ${l.text}`).join("\n\n");
  return `# ${title}\n\n${when} · recorded with Kestrel Meetings (this device's dictation)\n\n## Transcript\n\n${body}\n`;
}

export function notesPrompt(path: string): string {
  return (
    `I just recorded a meeting. Read the transcript at ${path}. ` +
    'Write me: a three-line summary, the decisions, and every task with who owns it and when it\'s due (say "no date" if nobody said). ' +
    'Save that as a new file next to the transcript, ending in " — notes.md", and add each of my tasks to my task list (with the due date if one was said). ' +
    "Dictation gets names and numbers wrong sometimes, so flag anything that looks misheard instead of guessing. " +
    "Don't send anything to anyone — draft follow-up messages and ask me first."
  );
}

const fileName = (title: string, d: Date) => {
  const pad = (n: number) => String(n).padStart(2, "0");
  const stamp = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}.${pad(d.getMinutes())}`;
  const safe = title
    .replace(/[\\/:*?"<>|]/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 60);
  return `${stamp} ${safe || "Meeting"}.md`;
};

/**
 * Meetings: a notetaker that runs on this device. It turns what the mic hears into a live
 * transcript (the device's own dictation — no audio leaves it), saves it to ~/Meetings and
 * hands it to the agent for a summary, decisions and tasks.
 */
export function MeetingsWindow() {
  const [title, setTitle] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [live, setLive] = useState("");
  const [on, setOn] = useState(false);
  const [now, setNow] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const [past, setPast] = useState<FileEntry[]>([]);
  const [open, setOpen] = useState<{ path: string; text: string } | null>(null);
  const start = useRef<Date | null>(null);
  const stop = useRef<(() => void) | null>(null);
  const linesRef = useRef<Line[]>([]);
  const scroller = useRef<HTMLDivElement>(null);
  const supported = canListen();

  const load = useCallback(async () => {
    if (!hasHost()) return;
    try {
      // Ask the home folder first: listing a folder that isn't there yet is an error.
      const home = await files.list("");
      if (!home.entries.some((e) => e.isDir && e.name === FOLDER)) return setPast([]);
      const l = await files.list(FOLDER);
      setPast(l.entries.filter((e) => !e.isDir && !e.hidden && e.name.endsWith(".md")).sort((a, b) => b.modifiedMs - a.modifiedMs));
    } catch {
      setPast([]); // no Meetings folder until the first save
    }
  }, []);

  useEffect(() => {
    void load();
    return () => stop.current?.();
  }, [load]);

  useEffect(() => {
    if (!on) return;
    const t = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(t);
  }, [on]);

  useEffect(() => {
    scroller.current?.scrollTo({ top: scroller.current.scrollHeight });
  }, [lines.length, live]);

  const save = async (all: Line[]) => {
    if (!all.length || !start.current) return;
    const name = title.trim() || "Meeting";
    try {
      const path = await files.upload(fileName(name, start.current), textToBase64(meetingMarkdown(name, start.current, all)), FOLDER);
      setSaved(path);
      void load();
    } catch (e) {
      setError(`Couldn't save the transcript: ${err(e)}`);
    }
  };

  const begin = () => {
    setError(null);
    setSaved(null);
    setOpen(null);
    linesRef.current = [];
    setLines([]);
    start.current = new Date();
    setNow(Date.now());
    setOn(true);
    stop.current = record(
      (text) => {
        const line = { at: Date.now() - (start.current?.getTime() ?? Date.now()), text };
        linesRef.current = [...linesRef.current, line];
        setLines(linesRef.current);
      },
      setLive,
      (e) => {
        setOn(false);
        setLive("");
        stop.current = null;
        if (e) setError(e);
        void save(linesRef.current);
      },
    );
  };

  const end = () => stop.current?.();

  const makeNotes = (path: string) => useShell.getState().askDrawer(notesPrompt(path), true);

  const view = async (e: FileEntry) => {
    setError(null);
    try {
      const p = await files.preview(e.path);
      setOpen({ path: e.path, text: p.text ?? p.reason ?? "" });
    } catch (x) {
      setError(err(x));
    }
  };

  const elapsed = on && start.current ? now - start.current.getTime() : 0;

  return (
    <div className="flex h-full min-h-0" data-testid="meetings">
      <aside className="hidden w-[220px] shrink-0 flex-col border-r border-line sm:flex">
        <div className="px-3 pt-3 pb-2 text-[11px] font-medium tracking-wide text-faint uppercase">Past meetings</div>
        <div className="min-h-0 flex-1 overflow-y-auto px-1.5 pb-2">
          {!past.length && <p className="px-2 text-[12px] text-faint">Nothing recorded yet.</p>}
          {past.map((e) => (
            <button
              key={e.path}
              onClick={() => void view(e)}
              className={`flex w-full items-start gap-2 rounded-[8px] px-2 py-1.5 text-left text-[12px] hover:bg-white/[0.05] ${open?.path === e.path ? "bg-white/[0.07] text-ink" : "text-mute"}`}
            >
              <FileText className="mt-0.5 size-3.5 shrink-0" />
              <span className="min-w-0">
                <span className="block truncate">{e.name.replace(/\.md$/, "")}</span>
                <span className="text-[10.5px] text-faint">{relativeTime(e.modifiedMs)}</span>
              </span>
            </button>
          ))}
        </div>
      </aside>

      <div className="flex min-w-0 flex-1 flex-col">
        <div className="flex shrink-0 items-center gap-2 border-b border-line px-4 py-3">
          <input
            className="k-input min-w-0 flex-1"
            aria-label="Meeting name"
            placeholder="Meeting name (e.g. Weekly with Jordan)"
            value={title}
            disabled={on}
            onChange={(e) => setTitle(e.target.value)}
          />
          {on ? (
            <button className="k-btn !bg-danger !text-[#fff]" onClick={end} aria-label="Stop recording">
              <Square className="size-3" fill="currentColor" /> Stop · {clock(elapsed)}
            </button>
          ) : (
            <button
              className="k-btn k-btn-accent"
              onClick={begin}
              disabled={!supported}
              aria-label="Record"
              title={supported ? "Start taking notes" : "This browser can't turn speech into text"}
            >
              <Mic className="size-3.5" /> Record
            </button>
          )}
        </div>

        {error && <div className="mx-4 mt-3 rounded-[8px] bg-danger/15 px-3 py-2 text-[12px] text-ink">{error}</div>}

        {open && !on ? (
          <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
            <div className="mb-3 flex items-center gap-2">
              <button className="k-btn" onClick={() => setOpen(null)}>
                Back
              </button>
              {!open.path.endsWith("notes.md") && (
                <button className="k-btn k-btn-accent" onClick={() => makeNotes(open.path)}>
                  <ListChecks className="size-3.5" /> Make notes and tasks
                </button>
              )}
            </div>
            <div className="text-[13px] leading-relaxed text-ink [&_h1]:text-[17px] [&_h2]:mt-4 [&_h2]:text-[13px] [&_p]:my-1.5">
              <Markdown source={open.text} />
            </div>
          </div>
        ) : (
          <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto px-5 py-4" aria-live="polite" data-testid="transcript">
            {!lines.length && !live && !on && !saved && (
              <div className="mx-auto mt-6 max-w-[440px] space-y-3 text-[13px] leading-relaxed text-mute">
                <p className="text-ink">Tap Record and Kestrel writes down what's said, as it's said.</p>
                <p>
                  When you stop, the transcript is saved to <span className="font-mono text-[12px]">~/Meetings</span> and Kestrel turns it
                  into a summary, decisions and tasks.
                </p>
                <p>
                  It uses this device's own dictation, so no audio leaves it. It hears what this mic hears: for a call, put it on speaker.
                  Tell people you're taking notes.
                </p>
                {!supported && <p className="text-ink">This browser can't turn speech into text. Safari on iPad/iPhone and Chrome can.</p>}
                {!hasHost() && <p className="text-ink">This preview has no Kestrel behind it, so transcripts can't be saved.</p>}
                {past.length > 0 && (
                  <div className="space-y-1 pt-2 sm:hidden">
                    <p className="text-[11px] font-medium tracking-wide text-faint uppercase">Past meetings</p>
                    {past.slice(0, 8).map((e) => (
                      <button key={e.path} className="block w-full truncate text-left text-ink" onClick={() => void view(e)}>
                        {e.name.replace(/\.md$/, "")}
                      </button>
                    ))}
                  </div>
                )}
              </div>
            )}
            {on && !lines.length && !live && (
              <p className="flex items-center gap-2 text-[13px] text-mute">
                <Circle className="size-2.5 animate-k-pulse text-danger" fill="currentColor" /> Listening…
              </p>
            )}
            <div className="space-y-2.5">
              {lines.map((l, i) => (
                <p key={i} className="text-[13.5px] leading-relaxed text-ink">
                  <span className="mr-2 font-mono text-[11px] text-faint">{clock(l.at)}</span>
                  {l.text}
                </p>
              ))}
              {live && <p className="text-[13.5px] leading-relaxed text-mute">{live}</p>}
            </div>
            {saved && !on && (
              <div className="mt-5 flex flex-wrap items-center gap-2 rounded-[10px] bg-white/[0.04] px-3 py-2.5 text-[12px] text-mute">
                <span className="min-w-0 flex-1">
                  Saved to <span className="font-mono text-ink">{saved.split(/[\\/]/).slice(-2).join("/")}</span>
                </span>
                <button className="k-btn k-btn-accent" onClick={() => makeNotes(saved)}>
                  <ListChecks className="size-3.5" /> Make notes and tasks
                </button>
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

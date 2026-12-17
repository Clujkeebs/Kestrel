import { useEffect, useRef, useState } from "react";
import { builtSteps, planGap, setupFinished, setupProgress, waitsOnAccount } from "../lib/planGap";
import { ArrowUp, Check, FileUp, LoaderCircle, Paperclip } from "lucide-react";
import { Markdown } from "../lib/markdown";
import {
  planForDisplay,
  withoutAskSuggestions,
  withoutContextNote,
  withoutCutNote,
  withoutDoneNote,
  withoutFalseNotBuilt,
  withoutIdleAsk,
} from "../lib/plainText";
import { SETUP_AGENT_ID } from "@kestrel/protocols";
import { fileToBase64, files, hasHost, inServer, onboarding } from "../lib/host";
import { serverMe } from "../lib/server";
import { useChat } from "../stores/chatStore";
import { useActiveRealm } from "../stores/realmStore";
import { useSettings } from "../stores/settingsStore";
import { useWindows } from "../stores/windowStore";
import { ApprovalCard, AssistantBubble } from "./AiDrawer";
import { KestrelGlyph } from "./KestrelGlyph";
import { MicButton } from "./MicButton";

/** Onboarding is per account on a server (several people share one), per device otherwise. */
function doneKey(): string {
  // By account id: an account recreated under the same name gets the setup again.
  const me = inServer() ? serverMe() : null;
  const who = me ? (me.id ?? me.username) : null;
  return who ? `kestrel.onboarded:${who}` : "kestrel.onboarded";
}

export function onboardingDone(): boolean {
  try {
    return localStorage.getItem(doneKey()) === "1";
  } catch {
    return true;
  }
}

export function markOnboardingDone() {
  void onboarding.set(true);
  try {
    localStorage.setItem(doneKey(), "1");
  } catch {
    /* storage blocked: onboarding shows again next time, which is harmless */
  }
}

/** Show the setup guide again (Settings → Account → Run setup again). */
export async function restartOnboarding() {
  await onboarding.set(false);
  try {
    localStorage.removeItem(doneKey());
  } catch {
    /* storage blocked */
  }
  window.location.reload();
}

const OPENING =
  "Hi — I'm Kestrel. I'll set this computer up around you, then build it.\n\n**What do you do, and what do you want off your plate?** Work, school, a business, a side hustle — say it however it comes out. Add files (notes, a resume, a price list, a syllabus) and I'll read them.";

const STARTERS = [
  "I run a small business and I'm behind on everything",
  "I'm a student juggling classes and a job",
  "I make videos and posts and want to post more",
  "I freelance and lose track of clients and invoices",
];

interface Uploaded {
  name: string;
  status: "uploading" | "done" | "error";
  error?: string;
}

/**
 * First run: a full-screen conversation with the setup guide (a built-in agent in
 * kestrel-core). It runs on Kilo's free models — nothing to sign up for — asks a few
 * questions, reads any files you add, proposes your setup and builds it: the look,
 * widgets, apps, routines, a team and rule cards. Then it steps aside for the desktop;
 * the same conversation continues in the side chat.
 */
export function Onboarding({ onDone }: { onDone: () => void }) {
  const realm = useActiveRealm();
  const { aiProvider, aiModels } = useSettings();
  const model = aiModels[aiProvider] || (aiProvider === "kilo" ? "kilo-auto/free" : "");
  const messages = useChat((s) => s.byRealm[realm.slug]) ?? [];
  const approvals = useChat((s) => s.approvals);
  const streaming = useChat((s) => Object.values(s.streams).some((r) => r.realm === realm.slug));
  const [startIndex] = useState(() => (useChat.getState().byRealm[realm.slug] ?? []).length);
  const [draft, setDraft] = useState("");
  const [uploads, setUploads] = useState<Uploaded[]>([]);
  const [mentioned, setMentioned] = useState(0);
  const pick = useRef<HTMLInputElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const mine = messages.slice(startIndex);
  // "Ready" means something was really built: an app, a widget, a space, a routine, the look
  // or a specialist — not a saved memory or a to-do.
  const BUILDS = ["create_app", "create_widget", "create_realm", "schedule_routine", "set_appearance", "create_agent"];
  // The look alone isn't a setup: something they'll use (an app, a widget, a routine…) is.
  const built = mine.some((m) => m.tools?.some((t) => t.status === "done" && BUILDS.includes(t.name) && t.name !== "set_appearance"));
  // Built something but still asking ("confirm before I build the rest?"): not ready yet.
  const last = mine.at(-1);
  // Asking anywhere in its last paragraph ("what should I call you? It signs your drafts.").
  const asking =
    last?.role === "assistant" &&
    /\?/.test(
      withoutAskSuggestions(withoutIdleAsk(withoutDoneNote(last.content ?? "")))
        .trim()
        .split(/\n\s*\n/)
        .at(-1)
        // A link's query string ("authorize?client_id=…") isn't a question.
        ?.replace(/https?:\/\/\S+/g, "") ?? "",
    );

  // The build hit the step limit partway (review 113: "Paused after 30 tool steps", then
  // "Your setup is ready" with no widgets built): offer to keep going, not "ready".
  // A busy model cutting the build off is just as unfinished (review 145: "reply was cut off",
  // then "Your setup is ready" with 1 of 6 steps built).
  const gap = planGap(mine);
  // Step by step, for the progress card: "3 of 4 done — Zapier needs you to sign in".
  const progress = setupProgress(mine);
  // Every planned step built, then the model's closing words were cut off (live check: "3 of 3
  // done" next to "The free models are busy. Trying again in 52s" and "Build the rest").
  // The step-by-step match decides; the rough widget/routine count only counts when there's no
  // plan to match against (live check: "4 of 4 done", then the busy note and "Build the rest").
  const allBuilt = setupFinished(progress);
  const cut = !allBuilt && last?.role === "assistant" && /Paused after \d+ tool steps|reply was cut off/.test(last.content ?? "");
  // Cut off because the shared free models were busy: the card tries again by itself, waiting
  // longer each time, so a new person isn't left to come back and press a button.
  const freeBusy = cut && /free models are busy/i.test(last?.content ?? "");
  const busyTries = mine.filter((m) => m.role === "assistant" && /free models are busy/i.test(m.content ?? "")).length;
  // The free models were busy before anything got going (live check: "Build it." then only the
  // red busy note, twice): send the same message again by itself, waiting longer each time.
  const busyFail = last?.role === "assistant" && last.status === "error" && /free models are busy/i.test(last.error ?? last.content ?? "");
  const failedAsk = busyFail ? mine.at(-2) : undefined;
  const busyRetries = useRef(0);
  // Widgets or routines from the plan not built yet: still partway (review 164): see gap above.
  // A service still waiting on their sign-in isn't "ready" either: the card says what's left.
  // Any plan step not built yet counts too (review 176: "6 of 8 done", then a reload marked
  // setup finished and the "Build the rest" button was gone for good).
  const signInSteps = progress.signIn !== null ? 1 : 0;
  const stepsLeft = progress.left.length > signInSteps;
  // Every plan step matched to a build: the rough widget/routine count doesn't overrule it (live
  // check: "4 of 4 done" with "Build the rest" under it).
  const rough = !allBuilt && (gap.widgets > 0 || gap.routines > 0);
  const paused = cut || (built && (rough || stepsLeft || progress.signIn !== null));
  // Everything built but a sign-in only they can do: setup still counts as done (a reload goes
  // to the desktop), and the card says what's left.
  const onlySignIn = paused && !cut && !rough && !stepsLeft;

  useEffect(() => {
    scroller.current?.scrollTo({ top: scroller.current.scrollHeight, behavior: "smooth" });
  }, [mine.length, mine[mine.length - 1]?.content, mine[mine.length - 1]?.tools?.length, approvals.length, built]);

  // Content that grows after a render (the "Your setup is ready" card, a reply reflowing) keeps the
  // bottom in view when they were already at it (live check: the ready card cut off under the chip).
  useEffect(() => {
    const el = scroller.current;
    const inner = el?.firstElementChild;
    if (!el || !inner || typeof ResizeObserver === "undefined") return;
    let lastHeight = inner.getBoundingClientRect().height;
    const ro = new ResizeObserver(() => {
      const h = inner.getBoundingClientRect().height;
      const grew = h > lastHeight;
      const wasAtBottom = el.scrollHeight - (h - lastHeight) - el.scrollTop - el.clientHeight < 140;
      lastHeight = h;
      if (grew && wasAtBottom) el.scrollTo({ top: el.scrollHeight });
    });
    ro.observe(inner);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const el = input.current;
    if (!el) return;
    el.style.height = "0px";
    el.style.height = Math.min(180, el.scrollHeight) + "px";
  }, [draft]);

  // Files already in Context (e.g. a profile prepared for this account) count as added.
  useEffect(() => {
    if (!hasHost()) return;
    void files
      .list("Context")
      .then((l) => {
        const found = l.entries.filter((e) => !e.isDir && !e.hidden).map((e) => ({ name: e.name, status: "done" as const }));
        if (found.length) setUploads((u) => [...found.filter((f) => !u.some((x) => x.name === f.name)), ...u]);
      })
      .catch(() => {
        /* no Context folder yet */
      });
  }, []);

  const upload = async (list: FileList | null) => {
    if (!list?.length) return;
    for (const f of Array.from(list)) {
      setUploads((u) => [...u, { name: f.name, status: "uploading" }]);
      const mark = (patch: Partial<Uploaded>) =>
        setUploads((u) => u.map((x) => (x.name === f.name && x.status === "uploading" ? { ...x, ...patch } : x)));
      try {
        if (f.size > 25 * 1024 * 1024) throw new Error("Files can be up to 25 MB.");
        const saved = await files.upload(f.name, await fileToBase64(f));
        mark({ status: "done", name: saved.split(/[\\/]/).pop() ?? f.name });
      } catch (e) {
        mark({ status: "error", error: e instanceof Error ? e.message : String(e) });
      }
    }
    if (pick.current) pick.current.value = "";
  };

  // Sent while a reply is still coming: it waits and goes out when that reply ends.
  const [queued, setQueued] = useState<string | null>(null);
  // A file still uploading when they press Send (live check: the note about it went out with the
  // next message, so the guide asked what the file already said): the message waits for it.
  const uploading = uploads.some((u) => u.status === "uploading");
  useEffect(() => {
    if (!streaming && !uploading && queued) {
      const q = queued;
      setQueued(null);
      send(q);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [streaming, uploading, queued]);
  const send = (text?: string) => {
    const t = (text ?? draft).trim();
    if (!t || !model) return;
    if (streaming || uploading) {
      setQueued((q) => (q ? `${q}\n${t}` : t));
      setDraft("");
      return;
    }
    const fresh = uploads.filter((u) => u.status === "done").slice(mentioned);
    const note = fresh.length
      ? `\n\n(${fresh.length === 1 ? "A file" : "Files"} about me in Context: ${fresh.map((u) => u.name).join(", ")})`
      : "";
    setMentioned((n) => n + fresh.length);
    setDraft("");
    void useChat.getState().send(realm.slug, t + note, { provider: aiProvider, model, realmId: realm.id, agentId: SETUP_AGENT_ID });
  };

  const finish = () => {
    markOnboardingDone();
    // Land on Home (Today), not inside whatever app the guide just opened.
    useWindows.getState().showHome();
    // Home shows everything the guide built, even if an update event went missing.
    window.dispatchEvent(new Event("kestrel:resync"));
    onDone();
  };

  // Once the guide has built something, setup counts as done: a reload goes to the desktop.
  useEffect(() => {
    if (built && !streaming && !asking && (!paused || onlySignIn)) markOnboardingDone();
  }, [built, streaming, asking, paused, onlySignIn]);

  // "Open AI models" (adding a key when the free models are busy) opens Settings: step
  // aside while it's open, instead of covering it (review 112: the link seemed to do nothing).
  const settingsOpen = useWindows((s) => Object.values(s.windows).some((w) => w.appId === "vault" && !w.closing && !w.minimized));
  if (settingsOpen) {
    return (
      <button
        className="k-btn k-shadow-pop fixed bottom-6 left-1/2 z-[9500] -translate-x-1/2 !h-10 !px-5"
        data-testid="onboarding-back"
        onClick={() => {
          const st = useWindows.getState();
          for (const w of Object.values(st.windows)) if (w.appId === "vault") st.close(w.id);
        }}
      >
        Back to setup
      </button>
    );
  }

  return (
    <div className="fixed inset-0 z-[9500] flex flex-col bg-canvas" data-testid="onboarding" role="dialog" aria-label="Set up Kestrel">
      <div className="flex shrink-0 items-center gap-3 px-5 pt-4 pb-2 sm:px-8">
        <KestrelGlyph size={22} className="text-accent" />
        <span className="text-[13px] font-medium text-ink">Setting up your Kestrel</span>
        <span className="hidden font-mono text-[11px] text-faint sm:inline">
          {aiProvider === "kilo" ? "free model · no key needed" : model}
        </span>
        {/* One way out at a time: once the setup is ready, the card below has the button. */}
        {!(built && !streaming && !asking && !paused) && (
          <button className="k-btn ml-auto !h-8" onClick={finish} data-testid="onboarding-done">
            Skip for now
          </button>
        )}
      </div>

      <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto px-5 sm:px-8">
        <div className="mx-auto max-w-[680px] space-y-5 py-6">
          <div className="animate-k-fade text-[15px] leading-relaxed text-ink [&_p]:my-2">
            <Markdown source={OPENING} />
          </div>
          {mine.length === 0 && (
            <div className="flex flex-wrap gap-2 pt-1" aria-label="Starting points">
              {STARTERS.map((t) => (
                <button
                  key={t}
                  className="rounded-full bg-white/[0.05] px-3.5 py-2 text-[13px] text-ink/85 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.07)] transition-colors hover:bg-white/[0.09] hover:text-ink"
                  onClick={() => {
                    setDraft(t);
                    input.current?.focus();
                  }}
                >
                  {t}
                </button>
              ))}
            </div>
          )}
          {mine.map((m) =>
            m.role === "user" ? (
              <div key={m.id} className="flex justify-end">
                <div className="max-w-[85%] rounded-[14px] bg-white/[0.07] px-3.5 py-2.5 text-[13.5px] whitespace-pre-wrap text-ink">
                  {withoutContextNote(m.content ?? "")}
                </div>
              </div>
            ) : m.role === "assistant" ? (
              <AssistantBubble
                key={m.id}
                m={{
                  ...m,
                  tools: builtSteps(m.tools),
                  content: planForDisplay(
                    withoutFalseNotBuilt(
                      // The card below says it stopped and what's left: the note isn't said twice.
                      m === last && paused && !streaming ? withoutCutNote(m.content ?? "") : (m.content ?? ""),
                      m.tools,
                    ),
                  ),
                }}
                quietMemory
              />
            ) : null,
          )}
          {busyFail && failedAsk?.role === "user" && !streaming && busyRetries.current < MAX_BUSY_TRIES && (
            <BusyRetry
              key={`${mine.length}-${busyRetries.current}`}
              seconds={(RETRY_SECONDS * (busyRetries.current + 1)) / 2}
              onRetry={() => {
                busyRetries.current += 1;
                send(failedAsk.content);
              }}
            />
          )}
          {approvals.map((a) => (
            <ApprovalCard key={a.approvalId} a={a} />
          ))}
          {paused && !streaming && (
            <SetupProgressCard
              progress={progress}
              onContinue={(t) => send(t)}
              retryIn={freeBusy && busyTries <= MAX_BUSY_TRIES ? RETRY_SECONDS * busyTries : null}
            />
          )}
          {built && !streaming && !asking && !paused && (
            <div
              className="flex animate-k-fade flex-wrap items-center gap-3 rounded-[14px] bg-accent/[0.08] px-4 py-3 shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--k-accent)_30%,transparent)]"
              data-testid="onboarding-ready"
            >
              <div className="min-w-0 flex-1">
                <div className="text-[14px] font-medium text-ink">Your setup is ready.</div>
                <div className="text-[12.5px] text-mute">
                  It's on your Home screen now, and Kestrel keeps working on it every few hours. Ask here for any change first.
                </div>
              </div>
              <button className="k-btn k-btn-accent !h-9" onClick={finish} data-testid="onboarding-home">
                Go to Home
              </button>
            </div>
          )}
        </div>
      </div>

      <div className="shrink-0 px-5 pb-5 sm:px-8">
        <div className="mx-auto max-w-[680px]">
          {uploads.length > 0 && (
            <div className="mb-2 flex flex-wrap gap-1.5" aria-label="Your files">
              {uploads.map((u, i) => (
                <span
                  key={i}
                  title={u.error}
                  className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[11.5px] ${u.status === "error" ? "bg-danger/15 text-ink" : "bg-white/[0.06] text-mute"}`}
                >
                  {u.status === "uploading" ? <LoaderCircle className="size-3 animate-spin" /> : <FileUp className="size-3" />}
                  {u.name}
                  {u.status === "error" && <span className="text-danger">· {u.error}</span>}
                </span>
              ))}
            </div>
          )}
          {/* The guide asked "Build it?": one tap instead of typing it. */}
          {!streaming && (!built || asking) && mine.at(-1)?.role === "assistant" && /build it\?/i.test(mine.at(-1)?.content ?? "") && (
            <div className="mb-2 flex gap-2">
              <button className="k-btn k-btn-accent" onClick={() => send("Yes, build it.")} data-testid="build-it">
                Build it
              </button>
              <span className="self-center text-[12px] text-faint">or tell it what to change first</span>
            </div>
          )}
          {queued && (
            <p className="mb-1.5 truncate px-1 text-[11.5px] text-faint" data-testid="queued">
              Sends when this reply finishes: “{queued}”
            </p>
          )}
          <div className="k-glass-strong flex items-end gap-2 rounded-[16px] p-2 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.08)]">
            <input
              ref={pick}
              type="file"
              multiple
              className="hidden"
              onChange={(e) => void upload(e.target.files)}
              aria-label="Add files"
            />
            <button
              className="k-btn !h-9 !w-9 shrink-0 !px-0"
              aria-label="Add files"
              disabled={!hasHost()}
              title={hasHost() ? "Add files for Kestrel to read" : "Files need Kestrel behind this page"}
              onClick={() => pick.current?.click()}
            >
              <Paperclip className="size-4" />
            </button>
            <textarea
              ref={input}
              rows={1}
              autoFocus
              className="max-h-[180px] min-h-9 flex-1 resize-none bg-transparent px-1 py-2 text-[14px] text-ink outline-none placeholder:text-faint"
              placeholder={
                built && !streaming && !asking
                  ? "Ask for a change"
                  : mine.length
                    ? "Answer, or say “build it”"
                    : "Tell me what you do and what eats your week…"
              }
              aria-label="Message"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                  e.preventDefault();
                  send();
                }
              }}
            />
            {!streaming && <MicButton size={36} onText={(t) => setDraft(t)} onDone={(t) => send(t)} />}
            <button
              className="k-btn k-btn-accent !h-9 !w-9 shrink-0 !px-0"
              aria-label="Send"
              disabled={!draft.trim() || streaming || !model}
              onClick={() => send()}
            >
              {streaming ? <LoaderCircle className="size-4 animate-spin" /> : <ArrowUp className="size-4" />}
            </button>
          </div>
          <p className="mt-2 text-center text-[11px] text-faint">
            Everything it builds can be undone. Add your own model key any time in Settings → AI models.
            {!hasHost() && " This preview has no Kestrel behind it, so nothing will be built."}
          </p>
        </div>
      </div>
    </div>
  );
}

const RETRY_SECONDS = 60;
const MAX_BUSY_TRIES = 4;

/** The free models were busy: a countdown, then the same message goes again by itself. */
function BusyRetry({ seconds, onRetry }: { seconds: number; onRetry: () => void }) {
  const [left, setLeft] = useState(seconds);
  useEffect(() => {
    const started = Date.now();
    const t = window.setInterval(() => {
      const rest = seconds - Math.floor((Date.now() - started) / 1000);
      setLeft(rest);
      if (rest <= 0) {
        window.clearInterval(t);
        onRetry();
      }
    }, 1000);
    return () => window.clearInterval(t);
    // Once per failure: the next failure mounts a new countdown.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div className="animate-k-fade text-[12.5px] text-mute" data-testid="onboarding-busy-retry" role="status">
      Trying again by itself in {left}s.
    </div>
  );
}

/** A setup that isn't finished yet, as progress: how much is built, what's left, and the one
 *  thing that waits on them (a sign-in), never "stopped partway". */
export function SetupProgressCard({
  progress: p,
  onContinue,
  retryIn,
}: {
  progress: ReturnType<typeof setupProgress>;
  onContinue: (text: string) => void;
  /** Seconds until it tries again by itself (the free models were busy), or null. */
  retryIn: number | null;
}) {
  const [left, setLeft] = useState(retryIn);
  useEffect(() => {
    if (retryIn === null) return;
    const started = Date.now();
    const t = window.setInterval(() => {
      const rest = retryIn - Math.floor((Date.now() - started) / 1000);
      setLeft(rest);
      if (rest <= 0) {
        window.clearInterval(t);
        onContinue("Continue building the rest of the plan.");
      }
    }, 1000);
    return () => window.clearInterval(t);
    // Once per card: a new card (after the next reply) starts its own countdown.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const counted = p.total > 0;
  const head = counted
    ? `${p.done} of ${p.total} done${p.signIn ? ` — ${p.signIn.name} needs you to sign in` : ""}`
    : p.signIn
      ? `${p.signIn.name} needs you to sign in`
      : "Your setup is partly built";
  // Steps other than the sign-in that Kestrel can still build by itself.
  const buildable = p.left.filter((l) => !(p.signIn && new RegExp(`\\b(connect|sign in|${p.signIn.name})\\b`, "i").test(l)));
  const account = !p.signIn && waitsOnAccount(p.left);
  const sub = p.signIn
    ? buildable.length
      ? "Sign in, then Kestrel builds the rest."
      : "Everything else is built and on your Home screen."
    : retryIn !== null && left !== null && left > 0
      ? `The free models are busy. Trying again in ${left < 60 ? `${left}s` : `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`}.`
      : account
        ? "This one needs your own account, so it waits for you. Everything else is built."
        : "Kestrel can build the rest now.";
  return (
    <div
      className="animate-k-fade rounded-[14px] bg-white/[0.04] p-4 shadow-[inset_0_0_0_1px_rgb(var(--k-hi)/0.08)]"
      data-testid="onboarding-paused"
      role="status"
    >
      <div className="text-[14px] font-medium text-ink">{head}</div>
      <div className="mt-0.5 text-[12.5px] text-mute">{sub}</div>
      {retryIn !== null && !p.signIn && (
        <div className="mt-0.5 text-[12px] text-faint">Your own free key from kilo.ai (Settings → AI models) skips the wait.</div>
      )}
      {counted && (
        <div
          className="mt-3 h-1 overflow-hidden rounded-full bg-white/[0.08]"
          role="progressbar"
          aria-label="Setup progress"
          aria-valuemin={0}
          aria-valuemax={p.total}
          aria-valuenow={p.done}
        >
          <div
            className="h-full rounded-full bg-accent transition-[width] duration-500"
            style={{ width: `${(p.done / p.total) * 100}%` }}
          />
        </div>
      )}
      {p.left.length > 0 && (
        <ul className="mt-3 space-y-1.5" aria-label="Still to do">
          {p.left.map((l) => (
            <li key={l} className="flex items-start gap-2.5 text-[13px] leading-snug text-ink/85">
              <span className="mt-[3px] size-[13px] shrink-0 rounded-full shadow-[inset_0_0_0_1.5px_rgb(var(--k-hi)/0.25)]" aria-hidden />
              <span className="min-w-0">{l}</span>
            </li>
          ))}
        </ul>
      )}
      {counted && p.done > 0 && !(p.signIn && !buildable.length) && (
        <p className="mt-2 flex items-center gap-1.5 text-[12px] text-faint">
          <Check className="size-3 text-accent" strokeWidth={3} />
          {p.done} built and on your Home screen
        </p>
      )}
      <div className="mt-3.5 flex flex-wrap gap-2">
        {p.signIn && (
          <a
            href={p.signIn.url}
            target="_blank"
            rel="noreferrer noopener"
            className="k-btn k-btn-accent !h-9 no-underline"
            data-testid="onboarding-sign-in"
          >
            Sign in to {p.signIn.name}
          </a>
        )}
        <button
          className={`k-btn !h-9 ${p.signIn ? "" : "k-btn-accent"}`}
          onClick={() =>
            onContinue(
              p.signIn
                ? `I've signed in to ${p.signIn.name}. Finish connecting it, then build the rest of the plan.`
                : account
                  ? `Help me connect this now: ${p.left[0]}. Tell me exactly what to sign in to.`
                  : "Continue building the rest of the plan.",
            )
          }
          data-testid="onboarding-continue"
        >
          {p.signIn ? "I've signed in" : account ? "Connect it" : "Build the rest"}
        </button>
      </div>
    </div>
  );
}

import { useEffect, useMemo, useState } from "react";
import { Search, ShieldCheck } from "lucide-react";
import changelog from "../data/changelog.json";
import { APP, REPO } from "../lib/links";

type Day = { date: string; changes: { kind: "new" | "fix"; area: string; text: string }[] };
const DAYS = changelog as Day[];

// By hand, not toLocaleDateString: the server and the browser must print the same text.
const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const fmt = (d: string) => {
  const t = new Date(`${d}T12:00:00Z`);
  return `${WEEKDAYS[t.getUTCDay()]}, ${MONTHS[t.getUTCMonth()]} ${t.getUTCDate()}, ${t.getUTCFullYear()}`;
};

export function Changelog() {
  const [q, setQ] = useState("");
  const [area, setArea] = useState("All");
  const [shown, setShown] = useState(4);
  const areas = useMemo(() => ["All", ...new Set(DAYS.flatMap((d) => d.changes.map((c) => c.area)))], []);
  const days = useMemo(() => {
    const words = q.toLowerCase().split(/\s+/).filter(Boolean);
    return DAYS.map((d) => ({
      ...d,
      changes: d.changes.filter(
        (c) => (area === "All" || c.area === area) && words.every((w) => c.text.toLowerCase().includes(w)),
      ),
    })).filter((d) => d.changes.length);
  }, [q, area]);
  const total = days.reduce((n, d) => n + d.changes.length, 0);

  return (
    <section aria-label="Changes by day" className="pb-24 sm:pb-32">
      <div className="k-container max-w-[920px]">
        <div className="k-reveal flex flex-col gap-3 sm:flex-row sm:items-center">
          <label className="relative flex-1">
            <span className="sr-only">Search changes</span>
            <Search size={15} className="pointer-events-none absolute top-1/2 left-3.5 -translate-y-1/2 text-faint" aria-hidden="true" />
            <input
              value={q}
              onChange={(e) => {
                setQ(e.target.value);
                setShown(40);
              }}
              placeholder="Search: widgets, routines, sync…"
              className="k-field h-11 w-full rounded-xl bg-white/[0.04] pr-3 pl-10 text-[14.5px] text-ink ring-1 ring-white/[0.1] ring-inset placeholder:text-faint"
            />
          </label>
          <div className="flex gap-1.5 overflow-x-auto" role="group" aria-label="Area">
            {areas.map((a) => (
              <button
                key={a}
                type="button"
                aria-pressed={a === area}
                onClick={() => setArea(a)}
                className={`h-9 shrink-0 rounded-full px-3.5 text-[13px] ring-1 ring-inset transition-colors ${
                  a === area ? "bg-white/[0.1] text-ink ring-white/20" : "text-mute ring-white/[0.08] hover:text-ink"
                }`}
              >
                {a}
              </button>
            ))}
          </div>
        </div>
        <p className="mt-4 font-mono text-[12px] text-faint" aria-live="polite">
          {`${total} change${total === 1 ? "" : "s"} over ${days.length} day${days.length === 1 ? "" : "s"}, straight from the commit history`}
        </p>

        <ol className="relative mt-10 border-l border-white/[0.08] pl-7 sm:pl-9">
          {days.slice(0, shown).map((d) => (
            <li key={d.date} className="k-step relative pb-12 last:pb-0">
              <span className="absolute top-1.5 -left-[33px] size-2.5 rounded-full bg-accent ring-4 ring-wall sm:-left-[41px]" aria-hidden="true" />
              <h2 className="font-mono text-[12.5px] tracking-[0.06em] text-mute uppercase">
                <time dateTime={d.date}>{fmt(d.date)}</time>
              </h2>
              <ul className="mt-4 space-y-2.5">
                {d.changes.map((c, i) => (
                  <li key={i} className="flex gap-3 text-[15px] leading-[1.55] text-ink/90">
                    <span
                      className={`mt-[3px] h-5 shrink-0 rounded-md px-1.5 font-mono text-[10.5px] leading-5 tracking-[0.04em] uppercase ${
                        c.kind === "fix" ? "bg-white/[0.05] text-mute" : "bg-accent/[0.1] text-accent"
                      }`}
                    >
                      {c.kind === "fix" ? "Fix" : "New"}
                    </span>
                    <span>
                      {c.text}
                      <span className="ml-2 text-[12.5px] text-faint">{c.area}</span>
                    </span>
                  </li>
                ))}
              </ul>
            </li>
          ))}
        </ol>
        {shown < days.length && (
          <button type="button" onClick={() => setShown((n) => n + 6)} className="k-btn mt-10">
            Show earlier days
          </button>
        )}
      </div>
    </section>
  );
}

const GUIDE = [
  {
    id: "start",
    title: "Make your account",
    body: [
      "Open Kestrel and sign up with an email and a password. You get a recovery code once: keep it somewhere safe, it's the only way back in if you forget your password.",
      "Free AI models are ready straight away. They're shared, so at busy times a reply can wait; add your own key in Settings → AI models for steady speed.",
    ],
  },
  {
    id: "setup",
    title: "Tell it what you do",
    body: [
      "The setup guide asks about your work in plain words: what you sell or teach, how people pay you, what you keep forgetting. Answer like you'd tell a friend, with your real numbers.",
      "It shows a plan first and builds after you say yes: apps for your records, widgets for your Home screen, routines for the repeat jobs. Drop files in ~/Context first and it reads them.",
    ],
  },
  {
    id: "daily",
    title: "Log things as they happen",
    body: [
      "Say \"Ben paid $450\" or \"Chloe had a lesson, she'll pay Friday\" in the chat. The right rows change and a to-do appears for anything you need to collect.",
      "Ask questions in the same place: who owes me, what did I take in this week, how many lessons does Ava have left. The figures are worked out in code from your rows, not guessed.",
    ],
  },
  {
    id: "change",
    title: "Change anything by asking",
    body: [
      "\"Make the Owed widget show this month\" or \"add a phone field to Clients\" changes only that part. Every change is saved with its history; one tap puts it back.",
      "Look and feel too: colours, fonts, where the chat sits. Settings → Appearance has the same controls by hand.",
    ],
  },
  {
    id: "routines",
    title: "Routines and agents",
    body: [
      "A routine runs on a schedule (\"every Sunday at 6 PM\") or when something happens (an email arrives, a webhook fires). It shows in plain words in the Routines app with its next run.",
      "Agents work inside the limits you set per space: safe, reversible steps just happen; spending money, sending as you, deleting and anything irreversible always wait for your yes. Runs nobody is watching skip anything that would ask.",
    ],
  },
  {
    id: "devices",
    title: "Every device",
    body: [
      "Your Kestrel lives on the server, so the same desktop opens on an iPad, a phone or any computer. Add it to your home screen for a full-screen app with notifications.",
      "Export your whole setup as one .seed file (secrets taken out) from Settings → Export & import, or delete your account and everything in it from Settings → Account.",
    ],
  },
] as const;

export function Guide() {
  const [active, setActive] = useState<string>(GUIDE[0].id);
  useEffect(() => {
    const io = new IntersectionObserver(
      (es) => {
        const vis = es.filter((e) => e.isIntersecting).sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top)[0];
        if (vis) setActive(vis.target.id);
      },
      { rootMargin: "-20% 0px -65% 0px" },
    );
    GUIDE.forEach((g) => {
      const el = document.getElementById(g.id);
      if (el) io.observe(el);
    });
    return () => io.disconnect();
  }, []);
  return (
    <section aria-label="Guide" className="pb-24 sm:pb-32">
      <div className="k-container grid gap-12 lg:grid-cols-[220px_1fr]">
        <nav aria-label="On this page" className="hidden lg:block">
          <ol className="sticky top-28 space-y-1 border-l border-white/[0.08]">
            {GUIDE.map((g, i) => (
              <li key={g.id}>
                <a
                  href={`#${g.id}`}
                  aria-current={active === g.id ? "true" : undefined}
                  className={`-ml-px block border-l py-1.5 pl-4 text-[14px] transition-colors ${
                    active === g.id ? "border-accent text-ink" : "border-transparent text-mute hover:text-ink"
                  }`}
                >
                  <span className="mr-2 font-mono text-[11.5px] text-faint">{String(i + 1).padStart(2, "0")}</span>
                  {g.title}
                </a>
              </li>
            ))}
          </ol>
        </nav>
        <div className="max-w-[720px] space-y-16">
          {GUIDE.map((g, i) => (
            <article key={g.id} id={g.id} className="k-reveal scroll-mt-28">
              <p className="font-mono text-[12px] tracking-[0.1em] text-accent">{String(i + 1).padStart(2, "0")}</p>
              <h2 className="mt-2 text-[clamp(1.5rem,2.6vw,1.9rem)] font-semibold tracking-[-0.025em] text-ink">{g.title}</h2>
              {g.body.map((p) => (
                <p key={p} className="mt-4 text-[16px] leading-[1.7] text-mute">
                  {p}
                </p>
              ))}
            </article>
          ))}
          <div className="k-reveal rounded-[20px] bg-white/[0.03] p-8 ring-1 ring-white/[0.08] ring-inset">
            <h2 className="text-[18px] font-semibold text-ink">Ready?</h2>
            <p className="mt-2 text-[15px] text-mute">It takes about a minute to sign up and a few more to talk it through.</p>
            <a href={APP} className="k-btn k-btn-accent mt-5 h-11 px-5">
              Start free
            </a>
          </div>
        </div>
      </div>
    </section>
  );
}

const PROMISES = [
  ["Your keys stay in the vault", "API keys are encrypted at rest and never reach the page, logs or an AI model. The interface only ever sees whether a key is set and its last few characters."],
  ["Limits are code, not a prompt", "A deterministic risk engine checks every agent action before it runs. Spending money, sending as you, deleting and anything irreversible wait for your yes, whatever a model says."],
  ["Built things run in a sandbox", "Widgets and apps Kestrel builds run in locked iframes on their own origin. A static checker reads their code first; they can't reach your files, keys or other apps."],
  ["The web is treated as untrusted", "Pages, emails and webhooks an agent reads are marked untrusted. Content like that can't approve an action, and a run that read it stays on the careful side."],
  ["Passwords and cards stay masked", "Saved logins and cards are encrypted and shown masked to you and to agents. Kestrel types a login only on its own site, and a card only after you say yes."],
  ["Encrypted sync, your folder", "Sync encrypts each device's snapshot with age before it touches the folder you chose. Keys and browser logins never go in a snapshot."],
  ["Your data leaves with you", "Export your setup as one .seed file with secrets removed. Deleting your account deletes everything in it."],
  ["Open source", "Every line is public under Apache-2.0, so you or anyone else can check these claims against the code and its tests."],
] as const;

export function SecurityPage() {
  return (
    <section aria-label="Security" className="pb-24 sm:pb-32">
      <div className="k-container">
        <ul className="grid gap-4 sm:grid-cols-2">
          {PROMISES.map(([t, b], i) => (
            <li
              key={t}
              className={`k-reveal rounded-[18px] bg-white/[0.03] p-7 ring-1 ring-white/[0.08] ring-inset transition-colors hover:bg-white/[0.045] ${i % 2 ? "[--k-delay:70ms]" : ""}`}
            >
              <ShieldCheck size={20} className="text-accent" aria-hidden="true" />
              <h2 className="mt-4 text-[17px] font-semibold tracking-[-0.015em] text-ink">{t}</h2>
              <p className="mt-2 text-[15px] leading-[1.6] text-mute">{b}</p>
            </li>
          ))}
        </ul>
        <div className="k-reveal mt-10 rounded-[20px] bg-canvas p-8 ring-1 ring-white/[0.08] ring-inset">
          <h2 className="text-[18px] font-semibold text-ink">Report a vulnerability</h2>
          <p className="mt-2 max-w-[720px] text-[15px] leading-[1.65] text-mute">
            Please don't open a public issue. Use GitHub's private advisory form (Security → Report a vulnerability on{" "}
            <a href={REPO} className="text-ink underline decoration-white/30 underline-offset-4 hover:decoration-accent">
              the repository
            </a>
            ) or the <a href="/contact/" className="text-ink underline decoration-white/30 underline-offset-4 hover:decoration-accent">contact form</a>{" "}
            with "A security issue". The full list of guarantees and the tests behind each one is in{" "}
            <a href={`${REPO}/blob/main/SECURITY.md`} className="text-ink underline decoration-white/30 underline-offset-4 hover:decoration-accent">
              SECURITY.md
            </a>
            .
          </p>
        </div>
      </div>
    </section>
  );
}

import type { LucideIcon } from "lucide-react";
import { BookOpenCheck, Calculator, Compass, PenLine, Search, Store } from "lucide-react";
import { SectionHeader } from "../components/ui";

type Agent = { icon: LucideIcon; name: string; job: string; when: string; tools: string[] };

const AGENTS: Agent[] = [
  {
    icon: Compass,
    name: "Manager",
    job: "Knows what's due, what's late and what matters, and hands work to the right specialist.",
    when: "Morning brief at 7:00 · review on Sunday",
    tools: ["Tasks", "Email", "Apps"],
  },
  {
    icon: Store,
    name: "Seller",
    job: "Prices from sold listings with sources, writes listings for each site, flags anything sold but not shipped.",
    when: "Ship-by check daily · price check twice a week",
    tools: ["Web", "Inventory"],
  },
  {
    icon: PenLine,
    name: "Writer",
    job: "Replies, pitches, product pages and video scripts in your voice, saved as drafts for you to send.",
    when: "When you ask, or each weekday afternoon",
    tools: ["Web", "Files"],
  },
  {
    icon: Calculator,
    name: "Bookkeeper",
    job: "Money in and out for every business from your real numbers, and what to invoice or chase.",
    when: "Every Sunday",
    tools: ["Money app", "Stripe"],
  },
  {
    icon: BookOpenCheck,
    name: "Client manager",
    job: "Proposals, follow-ups and late-invoice reminders, with the right amount and due date from your apps.",
    when: "Tuesday and Friday",
    tools: ["Invoices", "Email"],
  },
  {
    icon: Search,
    name: "Researcher",
    job: "Sold prices, competitors, suppliers and markets, read properly and written up with every source.",
    when: "When you ask, or weekly on a topic",
    tools: ["Web", "Sold prices"],
  },
];

const STEPS = [
  { n: "1", title: "Say what you run", body: "A shop, clients, a team, school. Drop in your notes and files." },
  {
    n: "2",
    title: "It builds your team",
    body: "Specialists with only the tools their job needs, the apps they keep, and the schedule they work on.",
  },
  {
    n: "3",
    title: "They work, you decide",
    body: "Drafts land in your files with a task to open them. Anything that spends, sends as you or deletes waits for your OK.",
  },
];

export function Team({ header = true, teaser = false }: { header?: boolean; teaser?: boolean }) {
  return (
    <section id="team" aria-labelledby={header ? "team-title" : undefined} className={`relative ${header ? "py-16 sm:py-28 lg:py-36" : "pb-16 sm:pb-28 lg:pb-36"}`}>
      <div className="k-container">
        {header && (
        <SectionHeader
          id="team-title"
          eyebrow="Your team"
          title={
            <>
              A team that works
              <br className="hidden sm:block" /> while you don't.
            </>
          }
          lede="Tell Kestrel what you run and it puts together the specialists you need. Each one has a job, its own tools and a schedule, and every step it takes is in a log you can read."
        />
        )}

        <ol className={`k-reveal grid gap-4 md:grid-cols-3 ${header ? "mt-14" : ""}`}>
          {STEPS.map((s) => (
            <li key={s.n} className="k-card flex gap-4 p-6">
              <span className="grid size-8 shrink-0 place-items-center rounded-full bg-accent/15 font-mono text-[13px] font-semibold text-accent">
                {s.n}
              </span>
              <div>
                <h3 className="text-[16px] font-semibold tracking-[-0.015em] text-ink">{s.title}</h3>
                <p className="mt-1.5 text-[14.5px] leading-[1.6] text-mute">{s.body}</p>
              </div>
            </li>
          ))}
        </ol>

        {teaser ? (
          <a href="/agents/" className="k-reveal k-btn mt-6 h-11 px-5 text-[15px]">
            Meet the team and how it stays safe →
          </a>
        ) : (
          <>
        {/* Phones swipe through the team instead of scrolling past six tall cards. */}
        <ul className="k-reveal -mx-5 mt-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-5 pb-2 [scrollbar-width:none] sm:mx-0 sm:grid sm:grid-cols-2 sm:gap-4 sm:overflow-visible sm:px-0 sm:pb-0 lg:grid-cols-3">
          {AGENTS.map((a) => (
            <li key={a.name} className="k-card flex w-[82%] shrink-0 snap-start flex-col p-6 sm:w-auto">
              <div className="flex items-center gap-3">
                <span className="grid size-9 place-items-center rounded-[10px] bg-white/[0.05] text-ink ring-1 ring-white/[0.08] ring-inset">
                  <a.icon size={17} strokeWidth={1.75} aria-hidden="true" />
                </span>
                <h3 className="text-[16px] font-semibold tracking-[-0.015em] text-ink">{a.name}</h3>
              </div>
              <p className="mt-3 flex-1 text-[14.5px] leading-[1.6] text-mute">{a.job}</p>
              <p className="mt-4 font-mono text-[11.5px] tracking-[0.01em] text-faint">{a.when}</p>
              <div className="mt-3 flex flex-wrap gap-1.5">
                {a.tools.map((t) => (
                  <span key={t} className="rounded-full bg-white/[0.05] px-2.5 py-0.5 text-[11.5px] text-mute ring-1 ring-white/[0.07] ring-inset">
                    {t}
                  </span>
                ))}
              </div>
            </li>
          ))}
        </ul>
        <p className="k-reveal mt-6 text-[13.5px] text-faint">
          Examples, not a fixed list: your team is built from what you tell it. Runs on the free model; connect Claude, GPT or
          Gemini and Auto uses the best one for each step.
        </p>
          </>
        )}
      </div>
    </section>
  );
}

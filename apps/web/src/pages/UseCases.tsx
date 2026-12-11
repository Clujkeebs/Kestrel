import { useState } from "react";
import { ArrowRight, Check } from "lucide-react";
import { SectionHeader } from "../components/ui";
import { APP } from "../lib/links";

/** What Kestrel sets up for each kind of work. These are the setups we test it on every week. */
const CASES = [
  {
    id: "lessons",
    who: "Teachers and tutors",
    say: "I teach piano to 9 students. Some buy a pack of 10 lessons for $450, some pay $50 a lesson. Remind me every Sunday at 6pm to send the week's schedule.",
    builds: [
      "A Students app: each student, their pack, lessons used and lessons left",
      "Who owes you, worked out from the lessons and payments you logged",
      "A Home widget with this week's money in, read live from the app",
      "A Sunday 6:00 PM routine that drafts the week's schedule for you to send",
    ],
    then: "Tell it \"Ava had a lesson, Chloe paid $50\" and both rows update. Ask \"how many lessons does Ava have left?\" and the count comes from her rows, not a guess.",
  },
  {
    id: "sellers",
    who: "Resellers and shops",
    say: "I flip trading cards on eBay and TCGplayer. Track what I paid, what I listed at and what sold, and tell me my profit each month.",
    builds: [
      "An Inventory app with cost, price, where it's listed and its status",
      "Profit for the month: sold price minus cost minus the fees you name",
      "A to-do for every sale before its ship-by date",
      "Price checks from sold listings in the Browser, with the sources shown",
    ],
    then: "Import last year's spreadsheet as a CSV and every row lands in the app. Each widget reads the same rows, so the numbers match everywhere.",
  },
  {
    id: "services",
    who: "Groomers, cleaners and repair shops",
    say: "I run a mobile dog grooming van. Bookings are $65–$120, some pay a deposit. Show me who still owes and what I took in this week.",
    builds: [
      "A Bookings app with the client, the pet, the date, the price and any deposit",
      "Owed and taken in, counted on the day the money came in",
      "Today's jobs on your Home screen, in order",
      "A to-do to collect from anyone who said they'd pay later",
    ],
    then: "Costs go in a Costs app, and Profit takes them off for the same week or month. Ask for a change and only that part changes; any change is one tap to undo.",
  },
  {
    id: "freelance",
    who: "Freelancers and studios",
    say: "I'm a freelance designer. Track my invoices, flag the late ones and draft a polite reminder every Monday.",
    builds: [
      "An Invoices app with the client, amount, sent date and due date",
      "Late invoices flagged by their due date, on your Home screen",
      "Monday reminder drafts with the real amount and date. Kestrel asks before sending as you",
      "Meeting notes turned into tasks with due dates",
    ],
    then: "Agents draft; they never send email as you, spend money or delete anything without a yes. That limit lives in code, not in the prompt.",
  },
  {
    id: "creators",
    who: "Creators and students",
    say: "I post two videos a week and I'm in four classes. Keep my content calendar and my assignments in one place.",
    builds: [
      "A content calendar app with ideas, scripts and posting dates",
      "Assignments with due dates on Today, next to your other to-dos",
      "Lecture and meeting transcripts saved to ~/Meetings with notes",
      "Research with sources from web search, never made up",
    ],
    then: "Your work lives in separate spaces (school, channel, job), each with its own history, memory and logins.",
  },
] as const;

// Classes, not style attributes: the site's CSP blocks inline styles in the prerendered HTML.
const DELAY = ["[animation-delay:120ms]", "[animation-delay:230ms]", "[animation-delay:340ms]", "[animation-delay:450ms]"];

export function UseCases() {
  const [at, setAt] = useState(0);
  const c = CASES[at] ?? CASES[0];
  return (
    <section aria-labelledby="cases-title" className="relative pb-24 sm:pb-32">
      <div className="k-container">
        <h2 id="cases-title" className="sr-only">
          Setups by kind of work
        </h2>
        <div role="tablist" aria-label="Kind of work" className="k-reveal -mx-1 flex gap-2 overflow-x-auto px-1 pb-2">
          {CASES.map((x, i) => (
            <button
              key={x.id}
              id={`tab-${x.id}`}
              role="tab"
              type="button"
              aria-selected={i === at}
              aria-controls={`panel-${x.id}`}
              onClick={() => setAt(i)}
              onKeyDown={(e) => {
                if (e.key === "ArrowRight") setAt((at + 1) % CASES.length);
                if (e.key === "ArrowLeft") setAt((at + CASES.length - 1) % CASES.length);
              }}
              className={`shrink-0 rounded-full px-4 py-2 text-[14px] ring-1 transition-colors ring-inset ${
                i === at ? "bg-accent text-accent-ink ring-accent" : "bg-white/[0.03] text-mute ring-white/[0.09] hover:text-ink"
              }`}
            >
              {x.who}
            </button>
          ))}
        </div>

        <div
          key={c.id}
          id={`panel-${c.id}`}
          role="tabpanel"
          aria-labelledby={`tab-${c.id}`}
          className="k-swap mt-8 grid gap-6 lg:grid-cols-[1fr_1.15fr]"
        >
          <div className="rounded-[20px] bg-white/[0.03] p-7 ring-1 ring-white/[0.08] ring-inset sm:p-9">
            <p className="font-mono text-[11.5px] tracking-[0.12em] text-mute uppercase">You say</p>
            <p className="mt-4 text-[clamp(1.125rem,2vw,1.4rem)] leading-[1.5] text-ink">“{c.say}”</p>
            <p className="mt-8 font-mono text-[11.5px] tracking-[0.12em] text-mute uppercase">After that</p>
            <p className="mt-3 text-[15px] leading-[1.65] text-mute">{c.then}</p>
          </div>
          <div className="rounded-[20px] bg-canvas p-7 ring-1 ring-white/[0.08] ring-inset sm:p-9">
            <p className="font-mono text-[11.5px] tracking-[0.12em] text-accent uppercase">Kestrel sets up</p>
            <ul className="mt-5 space-y-4">
              {c.builds.map((b, i) => (
                <li key={b} className={`k-step flex gap-3 text-[15.5px] leading-[1.55] text-ink ${DELAY[i] ?? ""}`}>
                  <span className="mt-0.5 inline-flex size-6 shrink-0 items-center justify-center rounded-full bg-accent/[0.12] text-accent">
                    <Check size={14} strokeWidth={2.4} aria-hidden="true" />
                  </span>
                  {b}
                </li>
              ))}
            </ul>
            <a href={APP} className="k-btn k-btn-accent mt-8 h-11 px-5">
              Set this up for me
              <ArrowRight size={16} strokeWidth={2.2} aria-hidden="true" />
            </a>
          </div>
        </div>
      </div>
    </section>
  );
}

export function NotThis() {
  return (
    <section className="border-t border-white/[0.06] bg-canvas py-20 sm:py-28">
      <div className="k-container">
        <SectionHeader
          eyebrow="Fair warning"
          title="What it isn't, yet."
          lede="Kestrel is early. It doesn't do payroll or taxes, it doesn't take card payments for you, and the free models can be busy at peak times (add your own key for steady speed). It says so when it can't do something, and it never makes numbers up to fill a gap."
        />
      </div>
    </section>
  );
}

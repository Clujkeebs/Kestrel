import type { LucideIcon } from "lucide-react";
import { FileClock, Hand, OctagonX, Scale, ShieldCheck, Wrench } from "lucide-react";
import { SectionHeader } from "../components/ui";

const GUARDS: { icon: LucideIcon; title: string; body: string }[] = [
  {
    icon: Hand,
    title: "It asks before it matters",
    body: "Spending money, sending as you, deleting and anything that can't be undone wait for your OK, in the chat or on Home. Safe, undoable steps just happen.",
  },
  {
    icon: Wrench,
    title: "Only the tools its job needs",
    body: "A writer can't touch your money app; a bookkeeper can't browse the web. Each agent's tools are fixed when you make it.",
  },
  {
    icon: Scale,
    title: "Your rules, in plain words",
    body: "“Never spend more than $50 a day.” “Ask before messaging anyone.” Rule cards are checked by Kestrel's own code before every action, not left to the AI.",
  },
  {
    icon: ShieldCheck,
    title: "A safety setting per space",
    body: "Keep a shop space on “ask first” and a research space freer. Routines that run alone decline anything that needs your OK and list it under Needs you.",
  },
  {
    icon: FileClock,
    title: "Every step in a log",
    body: "What each agent did or tried, which rule decided and how it ended. Entries are sealed to each other, so the log can't be quietly edited.",
  },
  {
    icon: OctagonX,
    title: "Stop everything",
    body: "Hold the dot in the menu bar to stop every agent, reply, browser tab and routine at once.",
  },
];

export function Safety() {
  return (
    <section id="safety" aria-labelledby="safety-title" className="relative border-y border-white/[0.06] bg-canvas py-16 sm:py-28 lg:py-36">
      <div className="k-container">
        <SectionHeader
          id="safety-title"
          eyebrow="Safety"
          title="Agents that do things, and still ask."
          lede="The limits live in Kestrel's code, not in a prompt an AI could talk its way around."
        />
        <ul className="k-reveal mt-14 grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {GUARDS.map((g) => (
            <li key={g.title} className="k-card p-6">
              <g.icon size={18} strokeWidth={1.75} className="text-accent" aria-hidden="true" />
              <h3 className="mt-4 text-[16px] font-semibold tracking-[-0.015em] text-ink">{g.title}</h3>
              <p className="mt-2 text-[14.5px] leading-[1.6] text-mute">{g.body}</p>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

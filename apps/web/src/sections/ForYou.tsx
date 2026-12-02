import { ArrowRight, Check } from "lucide-react";
import { SectionHeader } from "../components/ui";
import { APP } from "../lib/links";

const PEOPLE = [
  {
    who: "Sellers",
    where: "eBay · TCGplayer · Whatnot · Vinted · Etsy",
    day: [
      "An Inventory app with cost, price and profit for every item",
      "Price checks from sold listings, with sources",
      "A task for every order before its ship-by date",
      "Listing drafts written for each site's rules",
    ],
  },
  {
    who: "Freelancers",
    where: "Designers · developers · trades · studios",
    day: [
      "An Invoices app that flags late ones by itself",
      "Friendly, firm reminder drafts every Monday",
      "Client follow-ups with the real amount and date",
      "A plan for your week from your actual list",
    ],
  },
  {
    who: "Creators and students",
    where: "Channels · newsletters · classes",
    day: [
      "A content calendar and scripts in your voice",
      "Assignments with due dates on your Home screen",
      "Meeting and lecture notes turned into tasks",
      "Research with sources, not guesses",
    ],
  },
];

export function ForYou() {
  return (
    <section id="for-you" aria-labelledby="foryou-title" className="relative border-y border-white/[0.06] bg-canvas py-16 sm:py-28 lg:py-36">
      <div className="k-container">
        <SectionHeader
          id="foryou-title"
          eyebrow="Made for"
          title="For people who run things."
          lede="Tell it what you do in a few sentences. Here's what it sets up on day one."
        />
        <ul className="k-reveal mt-14 grid gap-4 lg:grid-cols-3">
          {PEOPLE.map((p) => (
            <li key={p.who} className="k-card flex flex-col p-7">
              <h3 className="text-[20px] font-semibold tracking-[-0.02em] text-ink">{p.who}</h3>
              <p className="mt-1 font-mono text-[11.5px] tracking-[0.01em] text-faint">{p.where}</p>
              <ul className="mt-5 flex-1 space-y-2.5">
                {p.day.map((d) => (
                  <li key={d} className="flex gap-2.5 text-[14.5px] leading-[1.55] text-mute">
                    <Check size={16} strokeWidth={2.25} className="mt-[3px] shrink-0 text-accent" aria-hidden="true" />
                    {d}
                  </li>
                ))}
              </ul>
              <a href={APP} className="k-btn mt-7 h-10 self-start px-4 text-[14px]">
                Start free <ArrowRight size={15} aria-hidden="true" />
              </a>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

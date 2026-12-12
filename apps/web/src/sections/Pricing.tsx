import { Check } from "lucide-react";
import { SectionHeader } from "../components/ui";
import { APP } from "../lib/links";

// Matches the plans in the app (crates/kestrel-runner/src/billing.rs).
const PLANS = [
  {
    name: "Free",
    price: "$0",
    lines: ["Your whole Kestrel in any browser", "The free model, no key needed", "10 routine runs a day", "1 GB for files"],
  },
  {
    name: "Pro",
    price: "$20",
    lines: ["Routines run 24/7 without a daily cap", "50 GB for files", "Pays for Kestrel's development"],
  },
  {
    name: "Max",
    price: "$60",
    lines: ["Everything in Pro", "250 GB for files", "First to get new agents and devices"],
  },
];

export function Pricing({ header = true, more = false }: { header?: boolean; more?: boolean }) {
  return (
    <section id="pricing" aria-labelledby="pricing-title" className={`relative ${header ? "py-16 sm:py-24 lg:py-32" : "pb-16 sm:pb-24 lg:pb-32"}`}>
      <div className="k-container">
        {header && <SectionHeader
          id="pricing-title"
          eyebrow="Pricing"
          title="Free to start. Pay for the always-on part."
          lede="Plans pay for the server that keeps your agents and routines running while your iPad sleeps. Paid plans aren't open yet: until they are, everything is free. Models on your own keys are billed by those providers, not by Kestrel."
        />}
        <ul className={`k-reveal grid gap-4 md:grid-cols-3 ${header ? "mt-14" : ""}`}>
          {PLANS.map((p) => (
            <li key={p.name} className="k-card flex flex-col p-7">
              <h3 className="text-[16px] font-semibold tracking-[-0.015em] text-ink">{p.name}</h3>
              <p className="mt-3 text-[2.25rem] leading-none font-semibold tracking-[-0.04em] text-ink">
                {p.price}
                {p.price !== "$0" && <span className="text-[15px] font-normal tracking-normal text-mute"> / month</span>}
                {p.price !== "$0" && (
                  <span className="ml-2 inline-block rounded-full bg-white/[0.06] px-2 py-0.5 align-middle text-[11.5px] font-medium tracking-normal text-mute">
                    Not open yet: free until launch
                  </span>
                )}
              </p>
              <ul className="mt-6 space-y-2.5">
                {p.lines.map((l) => (
                  <li key={l} className="flex gap-2.5 text-[15px] leading-[1.5] text-mute">
                    <Check size={16} className="mt-[3px] shrink-0 text-accent" aria-hidden="true" />
                    {l}
                  </li>
                ))}
              </ul>
            </li>
          ))}
        </ul>
        <div className="mt-8">
          <a href={APP} className="k-btn k-btn-accent">
            Start free
          </a>
          {more && (
            <a href="/pricing/" className="k-btn ml-3">
              Compare plans
            </a>
          )}
        </div>
      </div>
    </section>
  );
}

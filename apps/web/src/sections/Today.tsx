import { useState } from "react";
import { SectionHeader } from "../components/ui";

const SHIPPED: { title: string; keys?: string[]; body: string }[] = [
  { title: "A setup guide that builds it", body: "Say what you do, add your notes. It makes your spaces, apps, routines and rules, then steps aside." },
  { title: "Talk to it", body: "Tap the mic and speak; it can read replies aloud. Uses your device's own dictation, so no audio leaves it." },
  { title: "Meetings", body: "A live transcript of any meeting, saved to your files, then a summary, decisions and tasks in one tap." },
  { title: "Agents that do things", body: "Files, the web and the services you connect, behind a safety setting in each space." },
  { title: "My Apps", body: "Describe a tool and get a real windowed app with saved data, in a locked sandbox." },
  { title: "Passwords & cards", body: "Encrypted. Agents only see masked entries; logins fill on their own site, cards only after you say yes." },
  { title: "Routines + Telegram", body: "Work on a schedule, a morning brief, and text it from your phone when you're away." },
  { title: "Stop everything", body: "Hold the dot in the menu bar to stop every agent, reply, browser tab and routine at once." },
];

const SHOTS = [
  {
    key: "team",
    label: "Agents",
    src: "/shot-seller.webp",
    phone: "/shot-seller-phone.webp",
    alt: "The Seller agent in Kestrel's side chat: it read the Inventory app, searched for sold prices, saved an eBay listing draft and asked before listing.",
  },
  {
    key: "apps",
    label: "My Apps",
    src: "/shot-apps.webp",
    phone: "/shot-apps-phone.webp",
    alt: "An Inventory app in its own Kestrel window: cards with cost, list price, sold price, fees, profit and ship-by dates.",
  },
  {
    key: "routines",
    label: "Routines",
    src: "/shot-routines.webp",
    phone: "/shot-routines-phone.webp",
    alt: "The Routines app with a morning brief, a ship-by check, a price check and a money update, each on its own schedule.",
  },
  {
    key: "mission",
    label: "All windows",
    src: "/shot-mission-control.webp",
    phone: "/shot-home-phone.webp",
    alt: "Mission Control in Kestrel OS: open windows laid out side by side for quick switching.",
  },
] as const;

export function Today() {
  const [active, setActive] = useState<(typeof SHOTS)[number]["key"]>("team");

  return (
    <section aria-labelledby="today-title" className="relative border-y border-white/[0.06] bg-canvas py-16 sm:py-28 lg:py-36">
      <div className="k-container">
        <div className="flex flex-col gap-8 lg:flex-row lg:items-end lg:justify-between">
          <SectionHeader
            id="today-title"
            eyebrow="Live today"
            title="It's real. Use it today."
            lede="A working computer, not a concept video. Open it in your browser, start on a free model, and say what you need."
          />
          <div
            role="tablist"
            aria-label="Screenshots"
            className="k-reveal inline-flex self-start rounded-[10px] bg-white/[0.04] p-1 ring-1 ring-white/[0.07] ring-inset lg:self-end"
          >
            {SHOTS.map((s) => (
              <button
                key={s.key}
                id={`shot-tab-${s.key}`}
                type="button"
                role="tab"
                aria-selected={active === s.key}
                aria-controls={`shot-panel-${s.key}`}
                onClick={() => setActive(s.key)}
                className={`h-8 rounded-[7px] px-3.5 text-[13px] font-medium transition-colors ${
                  active === s.key ? "bg-white/[0.09] text-ink shadow-[inset_0_0_0_1px_rgb(255_255_255/0.08)]" : "text-mute hover:text-ink"
                }`}
              >
                {s.label}
              </button>
            ))}
          </div>
        </div>

        <div className="mt-12 grid gap-12 lg:grid-cols-[minmax(0,8fr)_minmax(0,4fr)] lg:gap-14">
          <div className="k-reveal min-w-0">
            <div className="relative rounded-[14px] bg-gradient-to-b from-white/[0.1] to-white/[0.02] p-[5px] shadow-[0_0_0_1px_rgb(0_0_0/0.6),0_24px_70px_-12px_rgb(0_0_0/0.85)]">
              {/* Phones get phone screenshots (readable at 390 px); wider screens the desktop. */}
              <div className="relative aspect-[3/4] overflow-hidden rounded-[10px] bg-wall ring-1 ring-black sm:aspect-[16/10]">
                {SHOTS.map((s) => (
                  <picture key={s.key} hidden={active !== s.key}>
                    <source media="(max-width: 639px)" srcSet={s.phone} width={780} height={1040} />
                    <img
                      id={`shot-panel-${s.key}`}
                      role="tabpanel"
                      aria-labelledby={`shot-tab-${s.key}`}
                      src={s.src}
                      width={2160}
                      height={1350}
                      alt={s.alt}
                      loading="lazy"
                      decoding="async"
                      className="absolute inset-0 block size-full object-cover object-top"
                    />
                  </picture>
                ))}
              </div>
            </div>
          </div>

          <ul className="k-reveal grid content-start gap-x-8 gap-y-6 sm:grid-cols-2 lg:grid-cols-1 lg:gap-y-5">
            {SHIPPED.map((s) => (
              <li key={s.title} className="relative pl-5">
                <span className="absolute top-[9px] left-0 size-1.5 rounded-full bg-ok" aria-hidden="true" />
                <p className="flex flex-wrap items-center gap-2 text-[15px] font-medium tracking-[-0.01em] text-ink">
                  {s.title}
                  {s.keys && (
                    <span className="inline-flex gap-1">
                      {s.keys.map((k) => (
                        <kbd key={k} className="k-kbd">
                          {k}
                        </kbd>
                      ))}
                    </span>
                  )}
                </p>
                <p className="mt-1 text-[14px] leading-[1.55] text-mute">{s.body}</p>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </section>
  );
}

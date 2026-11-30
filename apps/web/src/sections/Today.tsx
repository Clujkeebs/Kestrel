import { useState } from "react";
import { SectionHeader } from "../components/ui";

const SHIPPED: { title: string; keys?: string[]; body: string }[] = [
  { title: "A setup guide that builds it", body: "Say what you do, add your notes. It makes your spaces, apps, routines and rules, then steps aside." },
  { title: "Talk to it", body: "Tap the mic and speak; it can read replies aloud. Uses your device's own dictation, so no audio leaves it." },
  { title: "Meetings", body: "A live transcript of any meeting, saved to your files, then a summary, decisions and tasks in one tap." },
  { title: "Agents that do things", keys: ["⌘", "J"], body: "Files, the web and the services you connect, behind a safety setting in each space." },
  { title: "My Apps", body: "Describe a tool and get a real windowed app with saved data, in a locked sandbox." },
  { title: "Passwords & cards", body: "Encrypted. Agents only see masked entries; logins fill on their own site, cards only after you say yes." },
  { title: "Routines + Telegram", body: "Work on a schedule, a morning brief, and text it from your phone when you're away." },
  { title: "Kill Switch", body: "Hold the dot in the menu bar to stop every agent, stream, tab and routine at once." },
];

const SHOTS = [
  {
    key: "forge",
    label: "My Apps",
    src: "/shot-app-forge.webp",
    alt: "A Tally app running in its own Kestrel window, with its saved count of 41 loaded from the realm database.",
  },
  {
    key: "routines",
    label: "Routines",
    src: "/shot-routines.webp",
    alt: "The Routines app showing an Inbox digest routine that runs daily on Metal, with its last result marked ok.",
  },
  {
    key: "mission",
    label: "Mission Control",
    src: "/shot-mission-control.webp",
    alt: "Mission Control in Kestrel OS: the Docs and Terminal windows laid out side by side for quick switching.",
  },
  {
    key: "accent",
    label: "Accent theming",
    src: "/shot-accent.webp",
    alt: "Kestrel's Vault & Settings window with the Appearance pane open and the accent switched to Acid Lime, recoloring the whole OS.",
  },
] as const;

export function Today() {
  const [active, setActive] = useState<(typeof SHOTS)[number]["key"]>("forge");

  return (
    <section aria-labelledby="today-title" className="relative border-y border-white/[0.06] bg-canvas py-28 sm:py-36">
      <div className="k-container">
        <div className="flex flex-col gap-8 lg:flex-row lg:items-end lg:justify-between">
          <SectionHeader
            id="today-title"
            eyebrow="Shipped · developer preview"
            title="It is real. Fly it today."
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
              <div className="relative aspect-[16/10] overflow-hidden rounded-[10px] bg-wall ring-1 ring-black">
                {SHOTS.map((s) => (
                  <img
                    key={s.key}
                    id={`shot-panel-${s.key}`}
                    role="tabpanel"
                    aria-labelledby={`shot-tab-${s.key}`}
                    hidden={active !== s.key}
                    src={s.src}
                    width={1600}
                    height={1000}
                    alt={s.alt}
                    loading="lazy"
                    decoding="async"
                    className="absolute inset-0 block size-full object-cover"
                  />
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

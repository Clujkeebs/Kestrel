import { ArrowRight, Globe, Monitor, Smartphone } from "lucide-react";
import { APP } from "../lib/links";

const WAYS = [
  {
    icon: Globe,
    title: "In your browser, now",
    body: "Make an account and your Kestrel opens: a desktop, a browser, a terminal and agents that set themselves up around you. Free models included, no key needed.",
    cta: { href: APP, label: "Start free" },
  },
  {
    icon: Smartphone,
    title: "On your iPad or phone",
    body: "Open Kestrel in Safari or Chrome, then Share → Add to Home Screen. It runs full screen with notifications, and your setup follows you everywhere.",
    cta: { href: APP, label: "Open on this device" },
  },
  {
    icon: Monitor,
    title: "Desktop app",
    body: "Mac, Windows and Linux apps that run on your own computer, signed in to the same account. They ship with the first public release; until then the browser version is the same Kestrel.",
    cta: null,
  },
] as const;

export function Download() {
  return (
    <section
      id="download"
      aria-labelledby="download-title"
      className="relative isolate overflow-hidden border-t border-white/[0.06] py-16 sm:py-28 lg:py-36"
    >
      <div
        className="pointer-events-none absolute inset-x-0 top-[34%] -z-10 mx-auto h-[56%] max-w-[1100px] bg-[radial-gradient(closest-side,rgb(255_85_0/0.13),transparent)]"
        aria-hidden="true"
      />
      <div className="k-container">
        <header className="k-reveal mx-auto max-w-[720px] text-center">
          <p className="k-eyebrow">Start</p>
          <h2 id="download-title" className="k-h2 k-ink-fade mt-5 pb-1">
            Your Kestrel, in a minute.
          </h2>
          <p className="k-lede mt-5">Nothing to install. Tell it what you do; it builds your setup. Change anything by asking.</p>
        </header>

        <ul className="k-reveal mx-auto mt-14 grid max-w-[1040px] gap-4 md:grid-cols-3">
          {WAYS.map(({ icon: Icon, title, body, cta }) => (
            <li key={title} className="flex flex-col rounded-[18px] bg-white/[0.03] p-7 ring-1 ring-white/[0.08] ring-inset">
              <Icon size={22} className="text-accent" aria-hidden="true" />
              <h3 className="mt-5 text-[17px] font-semibold tracking-[-0.015em] text-ink">{title}</h3>
              <p className="mt-2 flex-1 text-[15px] leading-[1.6] text-mute">{body}</p>
              {cta ? (
                <a href={cta.href} className="k-btn k-btn-accent mt-6 h-11 self-start px-5">
                  {cta.label}
                  <ArrowRight size={16} strokeWidth={2.2} aria-hidden="true" />
                </a>
              ) : (
                <span className="mt-6 font-mono text-[12px] tracking-[0.02em] text-faint">Coming with the first public release</span>
              )}
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

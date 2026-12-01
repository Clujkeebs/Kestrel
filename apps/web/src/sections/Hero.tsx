import { ArrowRight } from "lucide-react";
import { Contours } from "../components/Contours";
import { APP } from "../lib/links";

export function Hero() {
  return (
    <section id="top" aria-labelledby="hero-title" className="relative isolate overflow-hidden pt-32 pb-24 sm:pt-40 sm:pb-32">
      {/* Backdrop: slate depth, topographic contours, horizon glow. */}
      <div className="absolute inset-0 -z-10" aria-hidden="true">
        <div className="absolute inset-0 bg-[radial-gradient(1200px_760px_at_15%_-10%,rgb(64_68_88/0.28),transparent_62%),radial-gradient(900px_600px_at_100%_0%,rgb(40_42_56/0.22),transparent_60%)]" />
        <Contours
          fields={[
            { cx: 1180, cy: 300, rings: 24, step: 42, seed: 0.7 },
            { cx: 220, cy: 860, rings: 10, step: 38, seed: 2.1 },
          ]}
          focus={{ x: "62%", y: "30%" }}
        />
        <div className="absolute inset-x-0 bottom-0 h-[55%] bg-gradient-to-b from-transparent to-wall" />
      </div>

      <div className="k-container">
        <div className="mx-auto flex max-w-[980px] flex-col items-center text-center">
          <a
            href="/agents/"
            className="k-reveal group inline-flex items-center gap-2.5 rounded-full bg-white/[0.04] py-1.5 pr-3 pl-2 text-[13px] text-mute ring-1 ring-white/[0.09] ring-inset transition-colors hover:bg-white/[0.07] hover:text-ink"
          >
            <span className="inline-flex items-center gap-1.5 rounded-full bg-accent/[0.12] px-2 py-0.5 font-mono text-[11px] font-medium tracking-[0.04em] text-accent">
              <span className="relative inline-flex size-1.5" aria-hidden="true">
                <span className="absolute inset-0 animate-k-ping rounded-full bg-accent" />
                <span className="relative size-full rounded-full bg-accent" />
              </span>
              NEW
            </span>
            It works on your goals while you’re away · see how
            <ArrowRight size={14} className="transition-transform group-hover:translate-x-0.5" aria-hidden="true" />
          </a>

          <h1 id="hero-title" className="k-display k-reveal mt-8 text-[clamp(2.75rem,8.4vw,6.5rem)] [--k-delay:80ms] sm:mt-10">
            <span className="k-ink-fade block pb-[0.06em]">Tell it what you do.</span>
            <span className="k-ink-fade block pb-[0.08em]">
              It builds the rest<span className="text-accent">.</span>
            </span>
          </h1>

          <p className="k-lede k-reveal mt-7 max-w-[640px] text-[clamp(1.0625rem,1.6vw,1.25rem)] [--k-delay:160ms]">
            Kestrel is a computer that runs your day: your to-dos, your meetings, the apps your work needs and the jobs that repeat.
            Talk to it and it does the work — and asks before it spends money or speaks for you.
          </p>

          <div className="k-reveal mt-10 flex w-full flex-col items-stretch justify-center gap-3 [--k-delay:240ms] sm:w-auto sm:flex-row sm:items-center">
            <a href={APP} className="k-btn k-btn-accent h-12 px-6 text-[15px]">
              Start free in your browser
              <ArrowRight size={16} strokeWidth={2.2} aria-hidden="true" />
            </a>
            <a href="/features/" className="k-btn h-12 px-6 text-[15px]">
              See what it does
              <ArrowRight size={16} strokeWidth={2.2} aria-hidden="true" />
            </a>
          </div>
          <p className="k-reveal mt-6 font-mono text-[12px] tracking-[0.02em] text-faint [--k-delay:300ms]">
            Free to start · no key needed · iPad, phone and any browser
          </p>
        </div>

        <HeroShot />
      </div>
    </section>
  );
}

function HeroShot() {
  return (
    <figure className="k-reveal relative mx-auto mt-16 max-w-[1120px] [--k-delay:360ms] sm:mt-20">
      {/* Accent horizon glow behind the frame. */}
      <div
        className="pointer-events-none absolute inset-x-[6%] top-[18%] bottom-[-6%] -z-10 rounded-[50%] bg-accent/25 blur-[90px] sm:blur-[120px]"
        aria-hidden="true"
      />
      <div
        className="pointer-events-none absolute inset-x-[-10%] top-[40%] bottom-[-18%] -z-10 rounded-[50%] bg-[radial-gradient(closest-side,rgb(255_85_0/0.18),transparent)]"
        aria-hidden="true"
      />

      {/* Bezel */}
      <div className="relative rounded-[14px] bg-gradient-to-b from-white/[0.12] to-white/[0.03] p-[5px] shadow-[0_0_0_1px_rgb(0_0_0/0.6),0_30px_80px_-10px_rgb(0_0_0/0.8),0_60px_160px_-40px_rgb(255_85_0/0.25)] sm:rounded-[20px] sm:p-[7px]">
        <div
          className="pointer-events-none absolute inset-x-[14%] top-0 h-px bg-gradient-to-r from-transparent via-accent/70 to-transparent"
          aria-hidden="true"
        />
        <div className="overflow-hidden rounded-[10px] bg-wall ring-1 ring-black sm:rounded-[14px]">
          <picture>
            {/* Phones get the readable part: the answer, not a shrunken desktop. */}
            <source media="(max-width: 640px)" srcSet="/shot-home-phone.webp" width={778} height={1036} />
            <img
              src="/shot-home.webp"
              width={2160}
              height={1350}
              alt="Kestrel on a card seller's morning: today's tasks on Home, an Inventory app with cost, price and profit for each card, and the side chat answering what to focus on today from the real list."
              className="block h-auto w-full"
              fetchPriority="high"
              decoding="async"
            />
          </picture>
        </div>
      </div>
      <figcaption className="mt-5 text-center font-mono text-[12px] tracking-[0.02em] text-balance text-mute">
        The real thing, not a mockup: a card seller asks what to focus on, and it answers from her own list on the free model.
      </figcaption>
    </figure>
  );
}

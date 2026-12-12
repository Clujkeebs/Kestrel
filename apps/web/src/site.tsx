import type { ReactNode } from "react";
import { useReveal } from "./components/ui";
import { Footer } from "./sections/Footer";
import { Nav } from "./sections/Nav";

export type PageName =
  | "home"
  | "features"
  | "agents"
  | "pricing"
  | "about"
  | "use-cases"
  | "download"
  | "guide"
  | "changelog"
  | "security"
  | "status"
  | "contact";

/** The frame every page shares: skip link, menu, footer and grain. */
export function Site({ page, children }: { page: PageName; children: ReactNode }) {
  useReveal();
  return (
    <>
      <a
        href="#main"
        className="sr-only z-[70] rounded-lg bg-accent px-4 py-2 font-medium text-accent-ink focus:not-sr-only focus:fixed focus:top-3 focus:left-3"
      >
        Skip to content
      </a>
      <Nav current={page} />
      <main id="main">{children}</main>
      <Footer />
      <div className="k-grain" aria-hidden="true" />
    </>
  );
}

/** The top of every page but home: one h1 and a short promise. */
export function PageIntro({ eyebrow, title, lede }: { eyebrow: string; title: ReactNode; lede: ReactNode }) {
  return (
    <section id="top" className="relative isolate overflow-hidden pt-36 pb-16 sm:pt-44 sm:pb-20">
      <div
        className="absolute inset-0 -z-10 bg-[radial-gradient(1000px_560px_at_20%_-10%,rgb(64_68_88/0.26),transparent_62%),radial-gradient(700px_420px_at_95%_0%,rgb(255_85_0/0.08),transparent_60%)]"
        aria-hidden="true"
      />
      <div className="k-container">
        <p className="k-eyebrow k-reveal">{eyebrow}</p>
        <h1 className="k-display k-ink-fade k-reveal mt-6 max-w-[900px] pb-1 text-[clamp(2.5rem,6.4vw,4.75rem)] [--k-delay:60ms]">
          {title}
        </h1>
        <p className="k-lede k-reveal mt-6 max-w-[660px] text-[clamp(1.0625rem,1.5vw,1.2rem)] [--k-delay:120ms]">{lede}</p>
      </div>
    </section>
  );
}

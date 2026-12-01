import { KestrelGlyph, Wordmark } from "../components/marks";
import { APP, LICENSE } from "../lib/links";

const COLS = [
  {
    title: "Product",
    links: [
      { href: "/#team", label: "Agents" },
      { href: "/#for-you", label: "Who it's for" },
      { href: "/#features", label: "Features" },
      { href: "/#everywhere", label: "Everywhere" },
      { href: "/#roadmap", label: "Roadmap" },
      { href: "/#pricing", label: "Pricing" },
      { href: "/#download", label: "Start" },
    ],
  },
  {
    title: "Project",
    links: [
      { href: APP, label: "Sign in" },
      { href: "/#data", label: "Your data" },
      { href: "/privacy.html", label: "Privacy" },
      { href: "/terms.html", label: "Terms" },
      { href: LICENSE, label: "License" },
    ],
  },
];

export function Footer() {
  return (
    <footer className="relative border-t border-white/[0.06] bg-canvas">
      <div className="k-container py-16 sm:py-20">
        <div className="flex flex-col gap-12 md:flex-row md:justify-between">
          <div className="max-w-[340px]">
            <Wordmark />
            <p className="mt-4 text-[15px] leading-[1.6] text-mute">Stop renting apps. Ask for the one you need.</p>
            <a href={APP} className="k-btn k-btn-accent k-btn-sm mt-6">
              Start free
            </a>
          </div>
          <nav aria-label="Footer" className="grid grid-cols-2 gap-10 sm:gap-20">
            {COLS.map((c) => (
              <div key={c.title}>
                <h2 className="font-mono text-[11.5px] tracking-[0.12em] text-mute uppercase">{c.title}</h2>
                <ul className="mt-4 space-y-2.5">
                  {c.links.map((l) => (
                    <li key={l.label}>
                      <a
                        href={l.href}
                        className="text-[14.5px] text-ink/80 transition-colors hover:text-ink"
                        {...(l.href.startsWith("http") ? { rel: "noopener" } : {})}
                      >
                        {l.label}
                      </a>
                    </li>
                  ))}
                </ul>
              </div>
            ))}
          </nav>
        </div>

        <div className="k-hairline mt-16" />
        <div className="mt-6 flex flex-col gap-3 text-[13px] text-mute sm:flex-row sm:items-center sm:justify-between">
          <p>© 2026 Kestrel contributors · Apache-2.0 · Set in Kestrel Sans &amp; Kestrel Mono (SIL OFL)</p>
          <p className="inline-flex items-center gap-2">
            <KestrelGlyph size={13} className="text-accent" />
            Made with Kestrel
          </p>
        </div>
      </div>
    </footer>
  );
}

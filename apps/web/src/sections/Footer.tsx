import { KestrelGlyph, Wordmark } from "../components/marks";
import { APP, LICENSE } from "../lib/links";
import { UpdatesSignup } from "../pages/Live";

const COLS = [
  {
    title: "Product",
    links: [
      { href: "/", label: "Home" },
      { href: "/features/", label: "What it does" },
      { href: "/use-cases/", label: "Use cases" },
      { href: "/agents/", label: "Agents" },
      { href: "/pricing/", label: "Pricing" },
      { href: "/download/", label: "Get Kestrel" },
    ],
  },
  {
    title: "Learn",
    links: [
      { href: "/guide/", label: "Guide" },
      { href: "/changelog/", label: "Changelog" },
      { href: "/features/#roadmap", label: "Roadmap" },
      { href: "/security/", label: "Security" },
      { href: "/status/", label: "Status" },
    ],
  },
  {
    title: "Company",
    links: [
      { href: "/about/", label: "About" },
      { href: "/contact/", label: "Contact" },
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
          <div className="max-w-[380px]">
            <Wordmark />
            <p className="mt-4 text-[15px] leading-[1.6] text-mute">Stop renting apps. Ask for the one you need.</p>
            <a href={APP} className="k-btn k-btn-accent k-btn-sm mt-6">
              Start free
            </a>
            <p className="mt-8 mb-3 text-[13.5px] text-mute">Release news, one email per release:</p>
            <UpdatesSignup compact />
          </div>
          <nav aria-label="Footer" className="grid grid-cols-2 gap-10 sm:grid-cols-3 sm:gap-16">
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
          <p>© 2026 Kestrel contributors · Apache-2.0</p>
          <p className="inline-flex items-center gap-2">
            <KestrelGlyph size={13} className="text-accent" />
            Made with Kestrel
          </p>
        </div>
      </div>
    </footer>
  );
}

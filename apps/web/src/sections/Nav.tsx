import { useEffect, useState } from "react";
import { Menu, X } from "lucide-react";
import { GitHubMark, Wordmark } from "../components/marks";
import { REPO } from "../lib/links";

const LINKS = [
  { href: "#features", label: "Features" },
  { href: "#roadmap", label: "Roadmap" },
  { href: "#open-source", label: "Open source" },
  { href: "#download", label: "Download" },
];

export function Nav() {
  const [scrolled, setScrolled] = useState(false);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 8);
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, []);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    const onResize = () => window.innerWidth >= 768 && setOpen(false);
    window.addEventListener("keydown", onKey);
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("resize", onResize);
    };
  }, [open]);

  const solid = scrolled || open;

  return (
    <header
      className={`fixed inset-x-0 top-0 z-50 transition-[background-color,box-shadow,backdrop-filter] duration-300 ${
        solid ? "k-glass shadow-[inset_0_-1px_0_rgb(255_255_255/0.07)]" : "bg-transparent"
      }`}
    >
      <nav aria-label="Primary" className="k-container flex h-16 items-center justify-between gap-4">
        <a href="#top" className="-m-1.5 rounded-lg p-1.5" aria-label="Kestrel OS home">
          <Wordmark />
        </a>

        <ul className="hidden items-center gap-1 md:flex">
          {LINKS.map((l) => (
            <li key={l.href}>
              <a href={l.href} className="rounded-lg px-3 py-2 text-[14px] text-mute transition-colors hover:text-ink">
                {l.label}
              </a>
            </li>
          ))}
        </ul>

        <div className="flex items-center gap-2">
          <a href={REPO} className="k-btn k-btn-sm" rel="noopener">
            <GitHubMark size={15} />
            <span className="hidden sm:inline">GitHub</span>
            <span className="sr-only sm:hidden">Kestrel on GitHub</span>
          </a>
          <button
            type="button"
            className="k-btn k-btn-sm w-[34px] px-0 md:hidden"
            aria-expanded={open}
            aria-controls="mobile-menu"
            aria-label={open ? "Close menu" : "Open menu"}
            onClick={() => setOpen((v) => !v)}
          >
            {open ? <X size={17} aria-hidden="true" /> : <Menu size={17} aria-hidden="true" />}
          </button>
        </div>
      </nav>

      <div id="mobile-menu" hidden={!open} className="border-t border-white/[0.06] md:hidden">
        <ul className="k-container flex flex-col py-3">
          {LINKS.map((l) => (
            <li key={l.href}>
              <a
                href={l.href}
                onClick={() => setOpen(false)}
                className="flex h-12 items-center border-b border-white/[0.04] text-[16px] text-ink last:border-0"
              >
                {l.label}
              </a>
            </li>
          ))}
        </ul>
      </div>
    </header>
  );
}

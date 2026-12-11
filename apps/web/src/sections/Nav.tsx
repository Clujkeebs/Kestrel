import { useEffect, useState } from "react";
import { Menu, X } from "lucide-react";
import { Wordmark } from "../components/marks";
import { APP } from "../lib/links";
import type { PageName } from "../site";

const LINKS: { href: string; label: string; page: PageName }[] = [
  { href: "/features/", label: "What it does", page: "features" },
  { href: "/use-cases/", label: "Use cases", page: "use-cases" },
  { href: "/agents/", label: "Agents", page: "agents" },
  { href: "/pricing/", label: "Pricing", page: "pricing" },
  { href: "/guide/", label: "Guide", page: "guide" },
];

export function Nav({ current = "home" }: { current?: PageName }) {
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
        solid || open ? "k-glass shadow-[inset_0_-1px_0_rgb(255_255_255/0.07)]" : "bg-transparent"
      }`}
    >
      <nav aria-label="Primary" className="k-container flex h-16 items-center justify-between gap-4">
        <a href="/" className="-m-1.5 rounded-lg p-1.5" aria-label="Kestrel home">
          <Wordmark />
        </a>

        <ul className="hidden items-center gap-1 md:flex">
          {LINKS.map((l) => (
            <li key={l.href}>
              <a
                href={l.href}
                aria-current={current === l.page ? "page" : undefined}
                className={`rounded-lg px-3 py-2 text-[14px] transition-colors hover:text-ink ${current === l.page ? "text-ink" : "text-mute"}`}
              >
                {l.label}
              </a>
            </li>
          ))}
        </ul>

        <div className="flex items-center gap-2">
          <a href={APP.replace("?start", "")} className="hidden px-2 text-[14px] text-mute transition-colors hover:text-ink sm:inline">
            Sign in
          </a>
          <a href={APP} className="k-btn k-btn-accent k-btn-sm max-md:min-h-11">
            Start free
          </a>
          <button
            type="button"
            className="k-btn k-btn-sm w-11 min-h-11 px-0 md:hidden"
            aria-expanded={open}
            aria-controls="mobile-menu"
            aria-label={open ? "Close menu" : "Open menu"}
            onClick={() => setOpen((v) => !v)}
          >
            {open ? <X size={17} aria-hidden="true" /> : <Menu size={17} aria-hidden="true" />}
          </button>
        </div>
      </nav>

      <div id="mobile-menu" hidden={!open} className="border-t border-white/[0.06] bg-canvas md:hidden">
        <ul className="k-container flex flex-col py-3">
          {LINKS.map((l) => (
            <li key={l.href}>
              <a
                href={l.href}
                aria-current={current === l.page ? "page" : undefined}
                onClick={() => setOpen(false)}
                className="flex h-12 items-center border-b border-white/[0.04] text-[16px] text-ink last:border-0"
              >
                {l.label}
              </a>
            </li>
          ))}
          <li>
            <a href={APP.replace("?start", "")} className="flex h-12 items-center text-[16px] text-mute">
              Sign in
            </a>
          </li>
        </ul>
      </div>
    </header>
  );
}

import { Fragment, useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { Check, Copy } from "lucide-react";

export type Status = "shipped" | "building" | "next" | "planned" | "dev";

const STATUS_LABEL: Record<Status, string> = {
  shipped: "Shipped",
  building: "Building",
  next: "Next",
  planned: "Planned",
  dev: "In development",
};

/** Small honest status chip. Accent is reserved for what is live or actively being built. */
export function StatusPill({ status, children }: { status: Status; children?: ReactNode }) {
  const tone =
    status === "shipped"
      ? "text-ink bg-white/[0.06] ring-white/12"
      : status === "building"
        ? "text-accent bg-accent/[0.08] ring-accent/25"
        : "text-mute bg-white/[0.03] ring-white/8";
  return (
    <span
      className={`inline-flex h-6 shrink-0 items-center gap-1.5 rounded-full px-2.5 font-mono text-[11px] font-medium tracking-[0.02em] ring-1 ring-inset ${tone}`}
    >
      <StatusDot status={status} />
      {children ?? STATUS_LABEL[status]}
    </span>
  );
}

export function StatusDot({ status, className = "size-1.5" }: { status: Status; className?: string }) {
  if (status === "building") {
    return (
      <span className={`relative inline-flex ${className}`} aria-hidden="true">
        <span className="absolute inset-0 animate-k-ping rounded-full bg-accent" />
        <span className="relative size-full rounded-full bg-accent" />
      </span>
    );
  }
  const cls = status === "shipped" ? "bg-ok" : status === "next" ? "bg-transparent ring-1 ring-inset ring-mute" : "bg-ghost";
  return <span className={`inline-block rounded-full ${cls} ${className}`} aria-hidden="true" />;
}

export function SectionHeader({
  eyebrow,
  title,
  lede,
  align = "left",
  id,
}: {
  eyebrow: string;
  title: ReactNode;
  lede?: ReactNode;
  align?: "left" | "center";
  id?: string;
}) {
  const center = align === "center";
  return (
    <header className={`k-reveal max-w-[760px] ${center ? "mx-auto text-center" : ""}`}>
      <p className="k-eyebrow">{eyebrow}</p>
      <h2 id={id} className="k-h2 k-ink-fade mt-5 pb-1">
        {title}
      </h2>
      {lede && <p className={`k-lede mt-5 max-w-[620px] ${center ? "mx-auto" : ""}`}>{lede}</p>}
    </header>
  );
}

/** Copyable shell snippet. One or many lines; copies them joined with newlines. */
export function CodeBlock({ lines, label, prompt = "$" }: { lines: string[]; label?: string; prompt?: string }) {
  const [copied, setCopied] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  const copy = useCallback(async () => {
    const text = lines.join("\n");
    let ok = false;
    try {
      await navigator.clipboard.writeText(text);
      ok = true;
    } catch {
      // Fallback for non-secure contexts / older browsers.
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.setAttribute("readonly", "");
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      try {
        ok = document.execCommand("copy");
      } catch {
        ok = false;
      }
      ta.remove();
    }
    if (ok) {
      setCopied(true);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setCopied(false), 1800);
    }
  }, [lines]);

  return (
    <div className="overflow-hidden rounded-xl bg-black/40 ring-1 ring-white/[0.08]">
      <div className="flex h-10 items-center justify-between gap-3 border-b border-white/[0.06] pr-1.5 pl-4">
        <span className="font-mono text-[11px] tracking-[0.08em] text-mute uppercase">{label ?? "Shell"}</span>
        <button
          type="button"
          onClick={copy}
          className={`inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-[12.5px] font-medium transition-colors hover:bg-white/[0.06] ${
            copied ? "text-ok" : "text-mute hover:text-ink"
          }`}
          aria-label={copied ? "Copied to clipboard" : `Copy ${lines.length > 1 ? "commands" : "command"}`}
        >
          {copied ? <Check size={14} strokeWidth={2.2} aria-hidden="true" /> : <Copy size={14} strokeWidth={2} aria-hidden="true" />}
          <span aria-live="polite">{copied ? "Copied" : "Copy"}</span>
        </button>
      </div>
      <pre className="px-3.5 py-3.5 text-[12.5px] leading-[1.7] text-ink sm:px-4 sm:text-[13.5px]">
        <code className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3">
          {lines.map((l, i) => (
            <Fragment key={i}>
              <span className="text-faint select-none" aria-hidden="true">
                {prompt}
              </span>
              <span className="whitespace-pre-wrap [overflow-wrap:anywhere]">{l}</span>
            </Fragment>
          ))}
        </code>
      </pre>
    </div>
  );
}

/** Reveal-on-scroll for every `.k-reveal` element. One observer; disconnects after each element shows. */
export function useReveal() {
  useEffect(() => {
    const els = Array.from(document.querySelectorAll<HTMLElement>(".k-reveal"));
    if (!("IntersectionObserver" in window)) {
      els.forEach((el) => (el.dataset.shown = "true"));
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (e.isIntersecting) {
            (e.target as HTMLElement).dataset.shown = "true";
            io.unobserve(e.target);
          }
        }
      },
      { rootMargin: "0px 0px -8% 0px", threshold: 0.08 },
    );
    els.forEach((el) => io.observe(el));
    return () => io.disconnect();
  }, []);
}

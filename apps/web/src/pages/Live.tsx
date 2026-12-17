import { useEffect, useState, type FormEvent } from "react";
import { ArrowRight, Check, Mail, RefreshCw } from "lucide-react";
import { REPO, ISSUES } from "../lib/links";

type Check = { name: string; ok: boolean; ms: number | null; detail: string };
type Status = { checkedAt: string; version: string | null; signup: boolean | null; checks: Check[] };

/** Live status: real requests the site's server makes to Kestrel Cloud, refreshed every 30 s. */
export function StatusBoard() {
  const [s, setS] = useState<Status | null>(null);
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);

  async function load() {
    setBusy(true);
    try {
      const r = await fetch("/api/status", { cache: "no-store" });
      if (!r.ok) throw new Error(String(r.status));
      setS(await r.json());
      setFailed(false);
    } catch {
      setFailed(true);
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    load();
    const t = window.setInterval(load, 30_000);
    return () => window.clearInterval(t);
  }, []);

  const allOk = s?.checks.every((c) => c.ok);
  return (
    <section aria-labelledby="status-title" className="pb-24 sm:pb-32">
      <div className="k-container max-w-[900px]">
        <div
          className={`k-reveal flex flex-col gap-4 rounded-[22px] p-7 ring-1 ring-inset sm:flex-row sm:items-center sm:justify-between sm:p-9 ${
            !s ? "bg-white/[0.03] ring-white/[0.08]" : allOk ? "bg-ok/[0.06] ring-ok/25" : "bg-accent/[0.07] ring-accent/30"
          }`}
        >
          <div className="flex items-center gap-4">
            <span className="relative inline-flex size-3.5" aria-hidden="true">
              {s && <span className={`absolute inset-0 animate-k-ping rounded-full ${allOk ? "bg-ok" : "bg-accent"}`} />}
              <span className={`relative size-full rounded-full ${!s ? "bg-ghost" : allOk ? "bg-ok" : "bg-accent"}`} />
            </span>
            <div>
              <h2 id="status-title" className="text-[clamp(1.25rem,2.4vw,1.6rem)] font-semibold tracking-[-0.02em] text-ink" aria-live="polite">
                {failed && !s ? "Couldn't reach the status check" : !s ? "Checking…" : allOk ? "Everything is up" : "Something is down"}
              </h2>
              {s && (
                <p className="mt-1 text-[13.5px] text-mute">
                  Checked {new Date(s.checkedAt).toLocaleTimeString([], { hour: "numeric", minute: "2-digit", second: "2-digit" })}
                  {s.version ? ` · Kestrel Cloud ${s.version}` : ""}
                  {s.signup === false ? " · new sign-ups paused" : ""}
                </p>
              )}
            </div>
          </div>
          <button type="button" onClick={load} disabled={busy} className="k-btn k-btn-sm self-start sm:self-auto">
            <RefreshCw size={14} className={busy ? "animate-spin" : ""} aria-hidden="true" />
            Check again
          </button>
        </div>

        <ul className="mt-6 space-y-3">
          {(s?.checks ?? []).map((c, i) => (
            <li
              key={c.name}
              className={`k-step flex items-center justify-between gap-4 rounded-[16px] bg-white/[0.03] px-6 py-4 ring-1 ring-white/[0.07] ring-inset ${["", "[animation-delay:80ms]", "[animation-delay:160ms]", "[animation-delay:240ms]"][i] ?? ""}`}
            >
              <div className="flex items-center gap-3">
                <span className={`size-2 rounded-full ${c.ok ? "bg-ok" : "bg-accent"}`} aria-hidden="true" />
                <span className="text-[15px] text-ink">{c.name}</span>
              </div>
              <span className={`font-mono text-[12.5px] ${c.ok ? "text-mute" : "text-accent"}`}>
                <span className="sr-only">{c.ok ? "Up: " : "Down: "}</span>
                {c.detail}
              </span>
            </li>
          ))}
        </ul>
        <p className="mt-8 text-[14px] leading-[1.6] text-mute">
          These are live requests from this website's server to Kestrel Cloud, made when you open this page (at most every 30
          seconds). Free AI models are shared and can be busy at peak times; that shows in the app, not here. Something wrong?{" "}
          <a href={ISSUES} className="text-ink underline decoration-white/30 underline-offset-4 hover:decoration-accent">
            Open an issue
          </a>{" "}
          or <a href="/contact/" className="text-ink underline decoration-white/30 underline-offset-4 hover:decoration-accent">write to us</a>.
        </p>
      </div>
    </section>
  );
}

const TOPICS = [
  ["question", "A question about Kestrel"],
  ["business", "Using it for my business"],
  ["bug", "Something isn't working"],
  ["security", "A security issue"],
  ["press", "Press"],
  ["other", "Something else"],
] as const;

export function ContactForm() {
  const [state, setState] = useState<"idle" | "sending" | "sent">("idle");
  const [error, setError] = useState<{ text: string; field?: string } | null>(null);

  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const data = Object.fromEntries(new FormData(e.currentTarget));
    setState("sending");
    setError(null);
    try {
      const r = await fetch("/api/contact", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(data),
      });
      const j = await r.json().catch(() => ({}));
      if (!r.ok) throw Object.assign(new Error(j.error ?? "That didn't send. Try again in a minute."), { field: j.field });
      setState("sent");
    } catch (err) {
      setError({ text: (err as Error).message || "That didn't send.", field: (err as { field?: string }).field });
      setState("idle");
    }
  }

  if (state === "sent") {
    return (
      <div className="k-swap rounded-[22px] bg-ok/[0.06] p-9 ring-1 ring-ok/25 ring-inset" role="status">
        <span className="inline-flex size-10 items-center justify-center rounded-full bg-ok/15 text-ok">
          <Check size={20} strokeWidth={2.4} aria-hidden="true" />
        </span>
        <h2 className="mt-5 text-[22px] font-semibold tracking-[-0.02em] text-ink">Sent. Thank you.</h2>
        <p className="mt-2 text-[15px] leading-[1.6] text-mute">A person reads every message and replies to the address you gave.</p>
      </div>
    );
  }

  const field = "k-field mt-2 w-full rounded-xl bg-white/[0.04] px-4 py-3 text-[15px] text-ink ring-1 ring-white/[0.1] ring-inset placeholder:text-faint";
  const bad = (f: string) => (error?.field === f ? { "aria-invalid": true, "aria-describedby": "form-error" } : {});
  return (
    <form onSubmit={submit} noValidate className="rounded-[22px] bg-white/[0.03] p-7 ring-1 ring-white/[0.08] ring-inset sm:p-9">
      <div className="grid gap-5 sm:grid-cols-2">
        <label className="block text-[13.5px] text-mute">
          Your name
          <input name="name" required autoComplete="name" maxLength={120} className={field} {...bad("name")} />
        </label>
        <label className="block text-[13.5px] text-mute">
          Email
          <input name="email" type="email" required autoComplete="email" maxLength={254} className={field} {...bad("email")} />
        </label>
      </div>
      <label className="mt-5 block text-[13.5px] text-mute">
        About
        <select name="topic" defaultValue="question" className={field}>
          {TOPICS.map(([v, l]) => (
            <option key={v} value={v}>
              {l}
            </option>
          ))}
        </select>
      </label>
      <label className="mt-5 block text-[13.5px] text-mute">
        Message
        <textarea name="message" required rows={6} maxLength={5000} className={`${field} resize-y`} {...bad("message")} />
      </label>
      {/* People never see this field; scripts fill it in. */}
      <div className="hidden" aria-hidden="true">
        <label>
          Website
          <input name="website" tabIndex={-1} autoComplete="off" />
        </label>
      </div>
      {error && (
        <p id="form-error" role="alert" className="mt-5 text-[14px] text-accent">
          {error.text}
        </p>
      )}
      <button type="submit" disabled={state === "sending"} className="k-btn k-btn-accent mt-6 h-12 px-6 text-[15px]">
        {state === "sending" ? "Sending…" : "Send message"}
        <ArrowRight size={16} strokeWidth={2.2} aria-hidden="true" />
      </button>
    </form>
  );
}

/** One field: an email address for release news. Stored on the site's server, nowhere else. */
export function UpdatesSignup({ compact = false }: { compact?: boolean }) {
  const [state, setState] = useState<"idle" | "sending" | "done">("idle");
  const [error, setError] = useState("");
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const data = Object.fromEntries(new FormData(e.currentTarget));
    setState("sending");
    setError("");
    try {
      const r = await fetch("/api/updates", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(data),
      });
      const j = await r.json().catch(() => ({}));
      if (!r.ok) throw new Error(j.error ?? "That didn't go through.");
      setState("done");
    } catch (err) {
      setError((err as Error).message);
      setState("idle");
    }
  }
  if (state === "done") {
    return (
      <p role="status" className="k-swap inline-flex items-center gap-2 text-[14.5px] text-ok">
        <Check size={16} strokeWidth={2.4} aria-hidden="true" /> You're on the list. One email per release, nothing else.
      </p>
    );
  }
  return (
    <form onSubmit={submit} noValidate className={compact ? "w-full max-w-[420px]" : "w-full max-w-[520px]"}>
      <div className="flex gap-2">
        <label className="sr-only" htmlFor={compact ? "updates-email-c" : "updates-email"}>
          Email for release news
        </label>
        <div className="relative flex-1">
          <Mail size={15} className="pointer-events-none absolute top-1/2 left-3.5 -translate-y-1/2 text-faint" aria-hidden="true" />
          <input
            id={compact ? "updates-email-c" : "updates-email"}
            name="email"
            type="email"
            required
            autoComplete="email"
            placeholder="you@example.com"
            className="k-field h-11 w-full rounded-xl bg-white/[0.04] pr-3 pl-10 text-[14.5px] text-ink ring-1 ring-white/[0.1] ring-inset placeholder:text-faint"
          />
        </div>
        <input name="website" tabIndex={-1} autoComplete="off" className="hidden" aria-hidden="true" />
        <button type="submit" disabled={state === "sending"} className="k-btn k-btn-accent h-11 shrink-0 px-4 text-[14px]">
          {state === "sending" ? "…" : "Get release news"}
        </button>
      </div>
      {error && (
        <p role="alert" className="mt-2 text-[13.5px] text-accent">
          {error}
        </p>
      )}
    </form>
  );
}

export function ContactSide() {
  return (
    <div className="flex flex-col gap-4">
      <div className="rounded-[18px] bg-white/[0.03] p-7 ring-1 ring-white/[0.08] ring-inset">
        <h3 className="text-[16px] font-semibold text-ink">Found a bug?</h3>
        <p className="mt-2 text-[14.5px] leading-[1.6] text-mute">
          Inside Kestrel, open Settings → About and use Send feedback. Or{" "}
          <a href={ISSUES} className="text-ink underline decoration-white/30 underline-offset-4 hover:decoration-accent">
            open an issue
          </a>
          .
        </p>
      </div>
      <div className="rounded-[18px] bg-white/[0.03] p-7 ring-1 ring-white/[0.08] ring-inset">
        <h3 className="text-[16px] font-semibold text-ink">Security</h3>
        <p className="mt-2 text-[14.5px] leading-[1.6] text-mute">
          Choose "A security issue" in the form, or follow{" "}
          <a href={`${REPO}/blob/main/SECURITY.md`} className="text-ink underline decoration-white/30 underline-offset-4 hover:decoration-accent">
            SECURITY.md
          </a>
          . Please don't post security issues publicly.
        </p>
      </div>
      <div className="rounded-[18px] bg-white/[0.03] p-7 ring-1 ring-white/[0.08] ring-inset">
        <h3 className="text-[16px] font-semibold text-ink">Release news</h3>
        <p className="mt-2 mb-4 text-[14.5px] leading-[1.6] text-mute">One email when a release ships. No other mail.</p>
        <UpdatesSignup compact />
      </div>
    </div>
  );
}

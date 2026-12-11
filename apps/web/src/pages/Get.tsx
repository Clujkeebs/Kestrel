import { useEffect, useState } from "react";
import { ArrowRight, Globe, Monitor, Smartphone, Tablet } from "lucide-react";
import { SectionHeader } from "../components/ui";
import { APP, RELEASES, REPO } from "../lib/links";

type Device = "iphone" | "ipad" | "android" | "mac" | "windows" | "linux" | "other";

function detect(): Device {
  const ua = navigator.userAgent;
  if (/iPhone|iPod/.test(ua)) return "iphone";
  if (/iPad/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)) return "ipad";
  if (/Android/.test(ua)) return "android";
  if (/Mac/.test(ua)) return "mac";
  if (/Win/.test(ua)) return "windows";
  if (/Linux/.test(ua)) return "linux";
  return "other";
}

const STEPS: Record<Device, { name: string; steps: string[] }> = {
  iphone: {
    name: "iPhone",
    steps: ["Open Kestrel in Safari and make your account.", "Tap Share, then Add to Home Screen.", "Open it from your Home Screen: it runs full screen and can send you notifications."],
  },
  ipad: {
    name: "iPad",
    steps: ["Open Kestrel in Safari and make your account.", "Tap Share, then Add to Home Screen.", "Open it from your Home Screen. Windows, the dock and a keyboard all work."],
  },
  android: {
    name: "Android",
    steps: ["Open Kestrel in Chrome and make your account.", "Tap the menu, then Install app.", "Open it from your apps like any other."],
  },
  mac: {
    name: "Mac",
    steps: ["Open Kestrel in Safari, Chrome or Edge and make your account.", "In Chrome or Edge, click Install in the address bar to give it its own window.", "The Mac app arrives with the first public release; your account carries over."],
  },
  windows: {
    name: "Windows",
    steps: ["Open Kestrel in Edge or Chrome and make your account.", "Click Install in the address bar to give it its own window.", "The Windows app arrives with the first public release; your account carries over."],
  },
  linux: {
    name: "Linux",
    steps: ["Open Kestrel in Chrome or Firefox and make your account.", "In Chrome, click Install in the address bar to give it its own window.", "The Linux app arrives with the first public release; your account carries over."],
  },
  other: {
    name: "this device",
    steps: ["Open Kestrel in your browser and make your account.", "Add it to your home screen or install it from the browser menu.", "Sign in on any other device and your setup is there."],
  },
};

export function GetKestrel() {
  const [device, setDevice] = useState<Device>("other");
  useEffect(() => setDevice(detect()), []);
  const s = STEPS[device];
  const Icon = device === "iphone" || device === "android" ? Smartphone : device === "ipad" ? Tablet : device === "other" ? Globe : Monitor;
  return (
    <section aria-labelledby="get-title" className="pb-20 sm:pb-28">
      <div className="k-container grid gap-6 lg:grid-cols-[1.2fr_1fr]">
        <div className="k-reveal rounded-[22px] bg-[linear-gradient(160deg,rgb(255_85_0/0.10),transparent_55%)] p-8 ring-1 ring-accent/20 ring-inset sm:p-10">
          <div className="flex items-center gap-3">
            <Icon size={22} className="text-accent" aria-hidden="true" />
            <h2 id="get-title" className="text-[20px] font-semibold tracking-[-0.015em] text-ink">
              On {s.name}
            </h2>
          </div>
          <ol className="mt-6 space-y-4">
            {s.steps.map((t, i) => (
              <li key={t} className="flex gap-4 text-[15.5px] leading-[1.55] text-ink/90">
                <span className="inline-flex size-7 shrink-0 items-center justify-center rounded-full bg-white/[0.06] font-mono text-[12.5px] text-mute">
                  {i + 1}
                </span>
                {t}
              </li>
            ))}
          </ol>
          <a href={APP} className="k-btn k-btn-accent mt-8 h-12 px-6 text-[15px]">
            Open Kestrel
            <ArrowRight size={16} strokeWidth={2.2} aria-hidden="true" />
          </a>
          <label className="mt-6 flex items-center gap-3 text-[13.5px] text-mute">
            Not on {s.name}?
            <select
              value={device}
              onChange={(e) => setDevice(e.target.value as Device)}
              className="rounded-lg bg-white/[0.05] px-2.5 py-1.5 text-ink ring-1 ring-white/[0.1] ring-inset"
            >
              {(Object.keys(STEPS) as Device[]).map((d) => (
                <option key={d} value={d}>
                  {STEPS[d].name === "this device" ? "Something else" : STEPS[d].name}
                </option>
              ))}
            </select>
          </label>
        </div>

        <div className="k-reveal flex flex-col gap-4 [--k-delay:80ms]">
          <div className="rounded-[18px] bg-white/[0.03] p-7 ring-1 ring-white/[0.08] ring-inset">
            <h3 className="text-[16px] font-semibold text-ink">Desktop apps</h3>
            <p className="mt-2 text-[14.5px] leading-[1.6] text-mute">
              Mac, Windows and Linux apps that run on your own computer, with installers checked against published SHA-256 sums. They
              aren't released yet. When they are, they'll be on the{" "}
              <a href={RELEASES} className="text-ink underline decoration-white/30 underline-offset-4 hover:decoration-accent">
                releases page
              </a>
              .
            </p>
          </div>
          <div className="rounded-[18px] bg-white/[0.03] p-7 ring-1 ring-white/[0.08] ring-inset">
            <h3 className="text-[16px] font-semibold text-ink">Run it yourself</h3>
            <p className="mt-2 text-[14.5px] leading-[1.6] text-mute">
              Kestrel is open source (Apache-2.0). Build it from{" "}
              <a href={REPO} className="text-ink underline decoration-white/30 underline-offset-4 hover:decoration-accent">
                the repository
              </a>{" "}
              or run the server on your own machine: one Rust binary that serves the same desktop to any browser.
            </p>
          </div>
        </div>
      </div>
    </section>
  );
}

export function Requirements() {
  const rows = [
    ["Browser", "A current Safari, Chrome, Edge or Firefox"],
    ["iPad and iPhone", "iPadOS / iOS 16.4 or later for notifications"],
    ["Account", "An email address. No card for the free plan"],
    ["AI models", "Free models included. Add a key for Claude, GPT, Gemini or Grok, or run Ollama locally"],
  ];
  return (
    <section className="border-t border-white/[0.06] bg-canvas py-20 sm:py-24">
      <div className="k-container">
        <SectionHeader eyebrow="What you need" title="A browser and an email address." />
        <dl className="k-reveal mt-10 divide-y divide-white/[0.06] rounded-[18px] ring-1 ring-white/[0.08] ring-inset">
          {rows.map(([k, v]) => (
            <div key={k} className="grid gap-1 px-6 py-4 sm:grid-cols-[220px_1fr] sm:gap-6">
              <dt className="font-mono text-[12.5px] tracking-[0.04em] text-mute uppercase">{k}</dt>
              <dd className="text-[15px] text-ink/90">{v}</dd>
            </div>
          ))}
        </dl>
      </div>
    </section>
  );
}

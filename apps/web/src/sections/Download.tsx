import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { ArrowUpRight, Download as DownloadIcon } from "lucide-react";
import { CodeBlock } from "../components/ui";
import { INSTALL_UNIX, INSTALL_WIN, RELEASES, REPO } from "../lib/links";

type OsKey = "macos" | "windows" | "linux" | "android";

const PLATFORMS: { key: OsKey; label: string }[] = [
  { key: "macos", label: "macOS" },
  { key: "windows", label: "Windows" },
  { key: "linux", label: "Linux" },
  { key: "android", label: "Android" },
];

function detectOs(): OsKey {
  const nav = navigator as Navigator & { userAgentData?: { platform?: string } };
  const p = `${nav.userAgentData?.platform ?? ""} ${navigator.userAgent}`.toLowerCase();
  if (p.includes("android")) return "android";
  if (p.includes("win")) return "windows";
  if (p.includes("mac") || p.includes("iphone") || p.includes("ipad")) return "macos";
  if (p.includes("linux") || p.includes("x11") || p.includes("cros")) return "linux";
  return "macos";
}

export function Download() {
  const [os, setOs] = useState<OsKey>("macos");
  const [detected, setDetected] = useState<OsKey | null>(null);
  const tabs = useRef<(HTMLButtonElement | null)[]>([]);

  useEffect(() => {
    const d = detectOs();
    setDetected(d);
    setOs(d);
  }, []);

  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const i = PLATFORMS.findIndex((p) => p.key === os);
    let n = i;
    if (e.key === "ArrowRight") n = (i + 1) % PLATFORMS.length;
    else if (e.key === "ArrowLeft") n = (i - 1 + PLATFORMS.length) % PLATFORMS.length;
    else if (e.key === "Home") n = 0;
    else if (e.key === "End") n = PLATFORMS.length - 1;
    else return;
    e.preventDefault();
    setOs(PLATFORMS[n]!.key);
    tabs.current[n]?.focus();
  };

  return (
    <section
      id="download"
      aria-labelledby="download-title"
      className="relative isolate overflow-hidden border-t border-white/[0.06] py-28 sm:py-36"
    >
      <div
        className="pointer-events-none absolute inset-x-0 top-[34%] -z-10 mx-auto h-[56%] max-w-[1100px] bg-[radial-gradient(closest-side,rgb(255_85_0/0.13),transparent)]"
        aria-hidden="true"
      />
      <div className="k-container">
        <header className="k-reveal mx-auto max-w-[720px] text-center">
          <p className="k-eyebrow">Download</p>
          <h2 id="download-title" className="k-h2 k-ink-fade mt-5 pb-1">
            Install the developer preview.
          </h2>
          <p className="k-lede mx-auto mt-5 max-w-[560px]">
            Builds for every desktop, plus kestrel-runner for Linux servers. Every download is checksum-verified. Expect rough edges and fast changes, and tell us what breaks.
          </p>
        </header>

        <div className="k-reveal mx-auto mt-14 max-w-[880px]">
          <div
            role="tablist"
            aria-label="Choose your platform"
            onKeyDown={onKey}
            className="mx-auto grid w-full max-w-[480px] grid-cols-4 rounded-xl bg-white/[0.04] p-1 ring-1 ring-white/[0.08] ring-inset"
          >
            {PLATFORMS.map((p, i) => (
              <button
                key={p.key}
                ref={(el) => {
                  tabs.current[i] = el;
                }}
                id={`dl-tab-${p.key}`}
                type="button"
                role="tab"
                aria-selected={os === p.key}
                aria-controls={`dl-panel-${p.key}`}
                tabIndex={os === p.key ? 0 : -1}
                onClick={() => setOs(p.key)}
                className={`h-10 rounded-[9px] text-[13.5px] font-medium transition-colors sm:text-[14px] ${
                  os === p.key ? "bg-white/[0.09] text-ink shadow-[inset_0_0_0_1px_rgb(255_255_255/0.09)]" : "text-mute hover:text-ink"
                }`}
              >
                {p.label}
              </button>
            ))}
          </div>

          {PLATFORMS.map((p) => (
            <div
              key={p.key}
              id={`dl-panel-${p.key}`}
              role="tabpanel"
              aria-labelledby={`dl-tab-${p.key}`}
              hidden={os !== p.key}
              tabIndex={0}
              className="k-card mt-6 rounded-2xl p-5 focus-visible:outline-offset-4 sm:p-9"
            >
              <Panel os={p.key} label={p.label} detected={detected === p.key} />
            </div>
          ))}

          <div className="k-card mt-5 rounded-2xl p-5 sm:p-9">
            <div className="flex flex-col gap-1.5 sm:flex-row sm:items-baseline sm:justify-between">
              <h3 className="text-[17px] font-semibold tracking-[-0.02em] text-ink">Build from source</h3>
              <p className="text-[13.5px] text-mute">Node, pnpm 10 and a stable Rust toolchain</p>
            </div>
            <div className="mt-5">
              <CodeBlock label="sh" lines={[`git clone ${REPO}.git`, "cd kestrel", "pnpm install && pnpm tauri dev"]} />
            </div>
            <p className="mt-4 text-[13.5px] leading-[1.6] text-mute">
              Linux also needs WebKitGTK:{" "}
              <code className="rounded bg-white/[0.05] px-1.5 py-0.5 text-[12.5px] break-words text-ink/90">
                libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev
              </code>
              . Prefer the browser? <code className="rounded bg-white/[0.05] px-1.5 py-0.5 text-[12.5px] text-ink/90">pnpm dev</code> runs a
              preview at localhost:1420.
            </p>
          </div>
        </div>
      </div>
    </section>
  );
}

function Panel({ os, label, detected }: { os: OsKey; label: string; detected: boolean }) {
  if (os === "android") {
    return (
      <div className="grid gap-6 md:grid-cols-[minmax(0,1fr)_auto] md:items-center">
        <div>
          <PanelTitle label="Android" detected={detected} />
          <p className="mt-2 max-w-[520px] text-[15px] leading-[1.6] text-mute">
            The Android launcher is in development. The APK will be published on GitHub Releases, coming with the Android preview.
          </p>
        </div>
        <a href={RELEASES} className="k-btn h-12 px-5" rel="noopener">
          Watch Releases
          <ArrowUpRight size={16} aria-hidden="true" />
        </a>
      </div>
    );
  }
  const cmd = os === "windows" ? INSTALL_WIN : INSTALL_UNIX;
  const shell = os === "windows" ? "PowerShell" : "the terminal";
  const lang = os === "windows" ? "PowerShell" : "sh";
  return (
    <div>
      <div className="grid gap-6 md:grid-cols-[minmax(0,1fr)_auto] md:items-center">
        <div>
          <PanelTitle label={label} detected={detected} />
          <p className="mt-2 text-[15px] leading-[1.6] text-mute">Prebuilt installers are attached to the latest GitHub release.</p>
        </div>
        <a href={RELEASES} className="k-btn k-btn-accent h-12 px-5" rel="noopener">
          <DownloadIcon size={17} strokeWidth={2.2} aria-hidden="true" />
          Download for {label}
        </a>
      </div>
      <div className="mt-8 flex items-center gap-4">
        <span className="h-px flex-1 bg-white/[0.07]" aria-hidden="true" />
        <span className="font-mono text-[11.5px] tracking-[0.1em] text-mute uppercase">or install from {shell}</span>
        <span className="h-px flex-1 bg-white/[0.07]" aria-hidden="true" />
      </div>
      <div className="mt-6">
        <CodeBlock label={lang} lines={[cmd]} prompt={os === "windows" ? ">" : "$"} />
      </div>
    </div>
  );
}

function PanelTitle({ label, detected }: { label: string; detected: boolean }) {
  return (
    <div className="flex flex-wrap items-center gap-3">
      <h3 className="text-[22px] font-semibold tracking-[-0.025em] text-ink">{label}</h3>
      {detected && (
        <span className="rounded-full bg-white/[0.05] px-2.5 py-0.5 font-mono text-[11px] tracking-[0.04em] text-mute ring-1 ring-white/[0.08] ring-inset">
          Detected
        </span>
      )}
    </div>
  );
}

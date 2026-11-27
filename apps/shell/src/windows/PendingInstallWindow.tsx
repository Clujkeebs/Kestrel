import type { AppId, AppProps } from "../apps/types";
import { APPS } from "../apps/registry";
import { useWindows } from "../stores/windowStore";

const DETAILS: Partial<Record<AppId, { pitch: string; points: string[] }>> = {
  "ghost-tab": {
    pitch:
      "Demonstrate a task once on any site. Kestrel compiles it into a background Virtual-MCP tool that heals itself when the page changes.",
    points: ["Record Mode → typed MCP tool", "Headless Playwright + CDP worker", "Peek & Take Over live viewport", "Per-realm cookie jars"],
  },
  "app-forge": {
    pitch:
      "Describe the tool you wish existed. App Forge renders a native, agent-connected mini-app in under sixty seconds — and you own the code.",
    points: ["AG-UI / A2UI renderer", "Sandboxed by default", "Exports into .seed files", "Replaces whole SaaS subscriptions"],
  },
  browser: {
    pitch:
      "Spin up your own browser: custom tab routing, tracker blocking, zero telemetry, and an agent docked side-by-side inspecting every page.",
    points: ["Per-tab sandbox", "Prompt-injection filtering", "Agent split view", "Encrypted DNS"],
  },
};

export function PendingInstallWindow({ windowId }: AppProps) {
  const appId = useWindows((s) => s.windows[windowId]?.appId);
  if (!appId) return null;
  const app = APPS[appId];
  const d = DETAILS[appId];
  const Icon = app.icon;
  return (
    <div className="flex h-full flex-col items-center justify-center bg-[#0c0c0f]/70 px-10 text-center">
      <div className="relative mb-5">
        <div className="absolute -inset-6 rounded-full bg-accent/10 blur-2xl" />
        <div className="relative grid size-16 place-items-center rounded-[18px] bg-gradient-to-b from-[#23232b] to-[#121216] shadow-[inset_0_0_0_1px_rgb(255_255_255/0.1),inset_0_1px_0_rgb(255_255_255/0.08),0_14px_40px_rgb(0_0_0/0.5)]">
          <Icon className="size-7 text-ink" strokeWidth={1.5} />
        </div>
      </div>
      <div className="mb-2 flex items-center gap-2">
        <h2 className="text-[17px] font-semibold tracking-[-0.015em] text-ink">{app.name}</h2>
        <span className="rounded-full bg-accent/12 px-2 py-0.5 font-mono text-[10px] tracking-wide text-accent uppercase">
          {app.arrivesIn}
        </span>
      </div>
      <p className="max-w-[400px] text-[12.5px] leading-relaxed text-mute">{d?.pitch ?? app.blurb}</p>
      {d && (
        <div className="mt-6 grid w-full max-w-[400px] grid-cols-2 gap-2 text-left">
          {d.points.map((p) => (
            <div
              key={p}
              className="flex items-center gap-2 rounded-[9px] bg-black/25 px-3 py-2 text-[11.5px] text-ink/80 shadow-[inset_0_0_0_1px_rgb(255_255_255/0.05)]"
            >
              <span className="size-1 shrink-0 rounded-full bg-accent" />
              {p}
            </div>
          ))}
        </div>
      )}
      <div className="mt-7 flex items-center gap-2 text-[11px] text-faint">
        <span className="relative flex size-1.5">
          <span className="absolute inline-flex size-full animate-k-ping rounded-full bg-accent" />
          <span className="relative inline-flex size-1.5 rounded-full bg-accent" />
        </span>
        Install pending — this slot is reserved in the OS
      </div>
    </div>
  );
}

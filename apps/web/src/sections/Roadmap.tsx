import { SectionHeader, StatusPill, type Status } from "../components/ui";

type Stop = { sprint: string; title: string; body: string; status: Status };

const STOPS: Stop[] = [
  {
    sprint: "Sprint 0",
    title: "The desktop",
    body: "Obsidian window manager, dock, Spotlight, AI drawer, Terminal, Docs, Vault & Settings, Kill Switch and accent theming.",
    status: "shipped",
  },
  {
    sprint: "Sprint 1",
    title: "Key vault + model gateway",
    body: "API keys in the OS keychain behind Rust. One streaming gateway for Claude, GPT, Gemini, Grok and local Ollama.",
    status: "shipped",
  },
  {
    sprint: "Sprint 2",
    title: "Context Realms + Context Engine",
    body: "Hard-walled Realms with their own windows, memory and keys, and a context engine that hands models exactly what matters.",
    status: "building",
  },
  {
    sprint: "Sprint 3",
    title: "Live Mutation Engine",
    body: "Prompt your OS to add widgets and panels. Every mutation is a git snapshot with 1-click rollback.",
    status: "planned",
  },
  {
    sprint: "Sprint 4",
    title: "Ghost-Tabs",
    body: "Record a web workflow once; Kestrel replays it in a background tab and exposes it to models as an MCP tool.",
    status: "planned",
  },
  {
    sprint: "Then",
    title: "24/7 Cloud VM + sync",
    body: "An optional always-on VM so agents keep working while your laptop sleeps, with your setup synced across devices.",
    status: "planned",
  },
  {
    sprint: "Then",
    title: "Android launcher + Car Mode",
    body: "Kestrel as your phone's home screen, and a driving layout for wireless CarPlay and Android Auto AI boxes.",
    status: "planned",
  },
  {
    sprint: "Then",
    title: "App Forge + .seed setups",
    body: "Forge small apps from a prompt, and share your whole setup (Realms, widgets, tools) as a single .seed file.",
    status: "planned",
  },
];

export function Roadmap() {
  return (
    <section id="roadmap" aria-labelledby="roadmap-title" className="relative border-y border-white/[0.06] bg-canvas py-28 sm:py-36">
      <div className="k-container grid gap-14 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)] lg:gap-20">
        <div className="lg:sticky lg:top-28 lg:self-start">
          <SectionHeader
            id="roadmap-title"
            eyebrow="Roadmap"
            title="Built in the open, one sprint at a time."
            lede="Strictly sequential. A sprint starts only when the previous one passes its verification gate, and each one lands as a single commit you can read."
          />
          <ul aria-label="Status legend" className="k-reveal mt-10 flex flex-wrap gap-x-6 gap-y-3 font-mono text-[12px] text-mute">
            {(["shipped", "building", "next", "planned"] as const).map((s) => (
              <li key={s} className="inline-flex items-center gap-2 capitalize">
                <span className="grid size-[15px] place-items-center" aria-hidden="true">
                  <Node status={s} />
                </span>
                {s}
              </li>
            ))}
          </ul>
        </div>

        <ol className="relative">
          {/* Rail: accent through what's shipped and in progress, hairline after. */}
          <span className="absolute top-3 bottom-3 left-[7px] w-px bg-white/[0.08]" aria-hidden="true" />
          <span className="absolute top-3 left-[7px] h-[150px] w-px bg-gradient-to-b from-accent to-accent/0" aria-hidden="true" />
          {STOPS.map((s) => (
            <li key={s.title} className={`k-reveal relative pb-10 pl-10 last:pb-0 sm:pl-12`}>
              <span className="absolute top-[5px] left-0 grid size-[15px] place-items-center rounded-full bg-canvas" aria-hidden="true">
                <Node status={s.status} />
              </span>
              <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                <span className="font-mono text-[12px] tracking-[0.06em] text-mute uppercase">{s.sprint}</span>
                <StatusPill status={s.status} />
              </div>
              <h3
                className={`mt-2.5 text-[19px] font-semibold tracking-[-0.022em] sm:text-[21px] ${s.status === "planned" ? "text-ink/85" : "text-ink"}`}
              >
                {s.title}
              </h3>
              <p className="mt-1.5 max-w-[560px] text-[15px] leading-[1.6] text-mute">{s.body}</p>
            </li>
          ))}
        </ol>
      </div>
    </section>
  );
}

function Node({ status }: { status: Status }) {
  if (status === "shipped")
    return (
      <span className="grid size-[15px] place-items-center rounded-full bg-ok">
        <svg
          viewBox="0 0 12 12"
          className="size-[9px]"
          fill="none"
          stroke="#0a0a0c"
          strokeWidth="2.2"
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <path d="M2.5 6.2 5 8.5 9.5 3.5" />
        </svg>
      </span>
    );
  if (status === "building")
    return (
      <span className="relative grid size-[15px] place-items-center rounded-full ring-[1.5px] ring-accent ring-inset">
        <span className="absolute inset-0 animate-k-halo rounded-full ring-1 ring-accent" />
        <span className="size-[5px] rounded-full bg-accent" />
      </span>
    );
  if (status === "next") return <span className="size-[11px] rounded-full ring-[1.5px] ring-mute ring-inset" />;
  return <span className="size-[7px] rounded-full bg-ghost" />;
}

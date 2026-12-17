import { SectionHeader, StatusPill, type Status } from "../components/ui";

type Stop = { sprint: string; title: string; body: string; status: Status };

const STOPS: Stop[] = [
  {
    sprint: "Sprint 0",
    title: "The desktop",
    body: "Windows, a dock, search across everything, a side chat, a real terminal, Files, Docs, Settings and a button that stops every agent at once.",
    status: "shipped",
  },
  {
    sprint: "Sprint 1",
    title: "Key vault + model gateway",
    body: "Your keys encrypted in a vault. One place for Claude, GPT, Gemini, Grok and local models, with a free model to start.",
    status: "shipped",
  },
  {
    sprint: "Sprint 2",
    title: "Spaces, agents and memory",
    body: "Separate spaces with their own history, memory and logins. Agents use your files, the web and the services you connect, behind a safety setting in each space.",
    status: "shipped",
  },
  {
    sprint: "Sprint 3",
    title: "Widgets and changes on request",
    body: "Ask for a widget or a change to how it looks. It runs in a locked sandbox, every change is saved, and any change is one tap from undone.",
    status: "shipped",
  },
  {
    sprint: "Sprint 4",
    title: "A browser it can drive",
    body: "Record a web task once; Kestrel replays it in a background tab with that space's own logins, and your agents can use it.",
    status: "shipped",
  },
  {
    sprint: "Sprint 5",
    title: "Encrypted sync + always on",
    body: "End-to-end encrypted sync through any folder you already sync, and a server that keeps your routines going 24/7 while your laptop sleeps.",
    status: "shipped",
  },
  {
    sprint: "Sprint 7",
    title: "My Apps + shareable setups",
    body: "Describe a tool and get a real windowed app with saved data. Share your whole setup (spaces, agents, apps and routines) as one file, with secrets taken out.",
    status: "shipped",
  },
  {
    sprint: "Sprint 15",
    title: "Agent teams + Auto",
    body: "A team of specialists (a manager, a seller, a writer, a bookkeeper) on schedules, each with only the tools its job needs. Auto picks the best model you've connected for every step.",
    status: "shipped",
  },
  {
    sprint: "Next",
    title: "Android launcher + Car Mode",
    body: "Kestrel as your phone's home screen, and a driving layout for wireless CarPlay and Android Auto AI boxes.",
    status: "building",
  },
  {
    sprint: "Next",
    title: "Signed in-place updates",
    body: "Today every update is checksum-verified; next, signed releases that update themselves in place.",
    status: "next",
  },
  {
    sprint: "Then",
    title: "Voice everywhere + device-to-device sync",
    body: "Push-to-talk on every surface with local speech models, and device-to-device sync without a shared folder.",
    status: "planned",
  },
];

export function Roadmap() {
  return (
    <section id="roadmap" aria-labelledby="roadmap-title" className="relative border-y border-white/[0.06] bg-canvas py-16 sm:py-28 lg:py-36">
      <div className="k-container grid gap-14 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)] lg:gap-20">
        <div className="lg:sticky lg:top-28 lg:self-start">
          <SectionHeader
            id="roadmap-title"
            eyebrow="Roadmap"
            title="Built one step at a time."
            lede="Nothing ships unless every check passes, and every release is tried by people acting as new customers before it goes out. Each line says whether it is live, being built or planned."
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

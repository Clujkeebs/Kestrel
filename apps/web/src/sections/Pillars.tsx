import type { LucideIcon } from "lucide-react";
import { Ghost, Layers, MonitorSmartphone, Network, RotateCcw, ShieldCheck } from "lucide-react";
import { SectionHeader, StatusPill, type Status } from "../components/ui";

type Pillar = { icon: LucideIcon; title: string; body: string; status: Status; tag: string };

const PILLARS: Pillar[] = [
  {
    icon: Network,
    title: "Any model, one OS",
    body: "Claude, GPT, Gemini, Grok or a local Ollama model, streamed token by token through one Rust gateway. Pick the right model per task, not per subscription.",
    status: "shipped",
    tag: "Sprint 1",
  },
  {
    icon: Layers,
    title: "Hard-walled Realms",
    body: "Work, side projects and life each get their own history, memory and browser logins. Models see only the Realm they're in, and nothing leaks across the wall.",
    status: "shipped",
    tag: "Sprint 2",
  },
  {
    icon: RotateCcw,
    title: "Self-modifying, with 1-click rollback",
    body: "Ask your OS for a widget, or a whole app, and watch it appear in a locked sandbox. Every change is snapshotted, so any change is one click from undone.",
    status: "shipped",
    tag: "Sprint 3 + 7",
  },
  {
    icon: Ghost,
    title: "Ghost-Tabs",
    body: "Record a web workflow once. Kestrel replays it in a background tab, on a schedule if you like, and your agents can call it as a tool.",
    status: "shipped",
    tag: "Sprint 4",
  },
  {
    icon: ShieldCheck,
    title: "Bulletproof by design",
    body: "Keys never leave the OS keychain. A deterministic Rust risk engine, not a prompt, decides what agents may do, backed by a prompt-injection firewall, budgets and a hash-chained audit log. Hold the Kill Switch and everything stops.",
    status: "shipped",
    tag: "Enforced in Rust",
  },
  {
    icon: MonitorSmartphone,
    title: "Everywhere",
    body: "One shell on your desktop today, then your Android phone and the AI box on your car's dashboard. Same Realms, same models, same you.",
    status: "dev",
    tag: "Desktop first",
  },
];

export function Pillars() {
  return (
    <section id="features" aria-labelledby="features-title" className="relative pt-12 pb-28 sm:pt-16 sm:pb-36">
      <div className="k-container">
        <SectionHeader
          id="features-title"
          eyebrow="Features"
          title={
            <>
              An OS that bends to you,
              <br className="hidden sm:block" /> not the other way round.
            </>
          }
          lede="Six ideas carry Kestrel. One is live today; the rest ship sprint by sprint, in the open, with every chip below kept honest."
        />

        <ul className="k-reveal mt-16 grid grid-cols-1 gap-px overflow-hidden rounded-2xl bg-white/[0.07] ring-1 ring-white/[0.07] sm:grid-cols-2 lg:grid-cols-3">
          {PILLARS.map((p) => (
            <li
              key={p.title}
              className="group relative flex flex-col bg-canvas p-7 transition-colors duration-300 hover:bg-[#0d0d10] sm:p-8"
            >
              <div className="flex items-start justify-between gap-4">
                <span className="grid size-10 place-items-center rounded-[10px] bg-white/[0.04] text-ink ring-1 ring-white/[0.09] ring-inset transition-colors duration-300 group-hover:text-accent">
                  <p.icon size={19} strokeWidth={1.75} aria-hidden="true" />
                </span>
                <StatusPill status={p.status}>{p.tag}</StatusPill>
              </div>
              <h3 className="mt-7 text-[18px] font-semibold tracking-[-0.02em] text-ink">{p.title}</h3>
              <p className="mt-2.5 text-[15px] leading-[1.6] text-mute">{p.body}</p>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

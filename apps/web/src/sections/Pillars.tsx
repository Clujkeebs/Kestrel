import type { LucideIcon } from "lucide-react";
import { Ghost, MessagesSquare, Network, RotateCcw, ShieldCheck, Sunrise } from "lucide-react";
import { SectionHeader, StatusPill, type Status } from "../components/ui";

type Pillar = { icon: LucideIcon; title: string; body: string; status: Status; tag: string };

const PILLARS: Pillar[] = [
  {
    icon: Sunrise,
    title: "Works while you're away",
    body: "Every few hours Kestrel reads your goals, your list and what its routines found, then does the next useful things by itself: research, drafts, apps, follow-ups. You come back to “Done for you” and a short “Needs you” list.",
    status: "shipped",
    tag: "Sprint 13",
  },
  {
    icon: MessagesSquare,
    title: "Bring your Claude",
    body: "Import your Claude export and every chat becomes searchable memory. Add Kestrel as a connector in claude.ai and the Claude you already use can read your list, build apps and set up routines here.",
    status: "shipped",
    tag: "Sprint 12",
  },
  {
    icon: RotateCcw,
    title: "Apps on request, undo in one tap",
    body: "Ask for an inventory, a price log or a desktop total and it appears in a locked sandbox, with data its agents can read and update. Every change is snapshotted.",
    status: "shipped",
    tag: "Sprint 3 + 7",
  },
  {
    icon: Ghost,
    title: "A real browser it can drive",
    body: "Kestrel opens real pages, records a web workflow once and replays it on a schedule, and fills your saved logins only on their own site.",
    status: "shipped",
    tag: "Sprint 4",
  },
  {
    icon: Network,
    title: "Any model, one OS",
    body: "Free to start with no key. Bring Claude, GPT, Gemini, Grok or a local model when you want more, all through one Rust gateway.",
    status: "shipped",
    tag: "Sprint 1",
  },
  {
    icon: ShieldCheck,
    title: "Asks before it matters",
    body: "A deterministic Rust risk engine, not a prompt, decides what agents may do. It never pays, sends as you, deletes or signs in without you. Keys stay in the keychain; every action is in a hash-chained log.",
    status: "shipped",
    tag: "Enforced in Rust",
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

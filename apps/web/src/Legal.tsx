import { ArrowLeft } from "lucide-react";
import { Wordmark } from "./components/marks";

const UPDATED = "November 30, 2026";

type Section = { h: string; p: string[] };

const PRIVACY: Section[] = [
  {
    h: "What Kestrel keeps",
    p: [
      "Your account (username and a hashed password), and what you make in it: spaces, chats, memory, tasks, routines, apps and their data, widgets, rules, specialists and the files in your home folder.",
      "Each account is kept apart from every other account on the server. Keys, passwords and payment cards you save are encrypted in your vault; agents and the screen only ever see a masked preview.",
    ],
  },
  {
    h: "Who else sees what",
    p: [
      "The AI model you use receives the messages it needs to answer. Free models run through Kilo Gateway; with your own key, messages go to that provider (Anthropic, OpenAI, Google, xAI or OpenRouter) under their terms. For sensitive work, use a provider whose terms you trust.",
      "Web searches go to DuckDuckGo or Bing. Pages opened by the Browser or Ghost-Tabs are fetched from those sites. Services you connect (Notion, Stripe, Zapier and others) receive the requests an agent makes to them, and only the ones you connected.",
      "Push notifications travel through your browser's push service. Email you connect is read, never sent or changed.",
    ],
  },
  {
    h: "What Kestrel never does",
    p: [
      "No ads, no selling or renting your data, no tracking scripts on this site or in the app, and nothing you make is public unless you publish it to the Gallery yourself.",
    ],
  },
  {
    h: "Your controls",
    p: [
      "Download all of your data any time from Settings → Account (one zip: JSON plus your own files).",
      "Delete your account from Settings → Account: the account and everything in it is removed from the server right away.",
      "Kestrel never deletes your data unless you ask. If the hosted service ever has to close, you get at least 90 days' notice to download it.",
    ],
  },
  {
    h: "Questions",
    p: ["Use Send feedback in Settings → About. It reaches the people who run this Kestrel."],
  },
];

const TERMS: Section[] = [
  {
    h: "The service",
    p: [
      "Kestrel is an operating system in your browser with AI agents that work for you. It's new and still changing: features may be added, changed or removed, and things can break. Unbuilt features say so.",
    ],
  },
  {
    h: "Your account",
    p: [
      "Keep your password to yourself; you're responsible for what happens in your account. You must be old enough to agree to these terms where you live.",
    ],
  },
  {
    h: "What agents do for you",
    p: [
      "Agents act on your requests and your settings. Anything that spends money, sends as you, deletes or can't be undone waits for your OK, and your rules and the safety setting in each space limit the rest. Check important work before you rely on it: AI can be wrong.",
    ],
  },
  {
    h: "Fair use",
    p: [
      "Don't use Kestrel to break the law, harm or harass people, send spam, attack or overload other systems, get around other services' limits, or try to reach other people's accounts. Free models have shared limits; heavy automated use may be slowed so everyone keeps working.",
    ],
  },
  {
    h: "Your content",
    p: [
      "What you make stays yours. Kestrel only uses it to run the service for you. If you publish something to the Gallery, others can install a copy of it.",
    ],
  },
  {
    h: "Plans and payment",
    p: [
      "Kestrel can be used for free. Paid plans, where offered, are month to month: cancel any time and you keep access to the end of the paid month. Model usage on your own keys is billed by those providers, not by Kestrel.",
    ],
  },
  {
    h: "Ending",
    p: [
      "You can leave any time: download your data, then delete your account. We may suspend accounts that break the fair-use rules. If the hosted service closes, you get at least 90 days' notice.",
    ],
  },
  {
    h: "No warranty",
    p: [
      "Kestrel is provided as it is, without warranties. To the extent the law allows, we aren't liable for indirect losses, or for more than what you paid in the last 12 months.",
    ],
  },
  {
    h: "Changes",
    p: ["If these terms change in a way that matters, we'll say so in the app before the change applies."],
  },
];

export function Legal({ page }: { page: "terms" | "privacy" }) {
  const title = page === "terms" ? "Terms of use" : "Privacy";
  const sections = page === "terms" ? TERMS : PRIVACY;
  return (
    <main className="relative min-h-dvh px-5 py-14 sm:py-20">
      <div className="mx-auto max-w-[720px]">
        <a href="/" className="inline-flex items-center gap-2 text-[14px] text-mute hover:text-ink">
          <ArrowLeft size={15} aria-hidden="true" />
          <Wordmark />
        </a>
        <h1 className="k-display mt-10 text-[clamp(2rem,6vw,3rem)]">{title}</h1>
        <p className="mt-3 text-[14px] text-faint">Updated {UPDATED}. Plain words on purpose.</p>
        {sections.map((s) => (
          <section key={s.h} className="mt-10">
            <h2 className="text-[18px] font-semibold tracking-[-0.015em] text-ink">{s.h}</h2>
            {s.p.map((t) => (
              <p key={t.slice(0, 40)} className="mt-3 text-[15.5px] leading-[1.7] text-mute">
                {t}
              </p>
            ))}
          </section>
        ))}
        <p className="mt-14 text-[14px] text-faint">
          {page === "terms" ? (
            <a href="/privacy.html" className="hover:text-ink">
              Privacy →
            </a>
          ) : (
            <a href="/terms.html" className="hover:text-ink">
              Terms of use →
            </a>
          )}
        </p>
      </div>
      <div className="k-grain" aria-hidden="true" />
    </main>
  );
}

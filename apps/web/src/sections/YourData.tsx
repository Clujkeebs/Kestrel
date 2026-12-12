import { SectionHeader } from "../components/ui";

const PROMISES = [
  {
    title: "Download all of it, any time",
    body: "One button in Settings → Account gives you a zip: chats, memory, tasks, routines, apps and their data, widgets, rules and your files, as JSON and your own files.",
  },
  {
    title: "Never deleted without you",
    body: "Kestrel doesn't delete your data unless you ask. If the hosted service ever has to close, you get at least 90 days' notice to download everything.",
  },
  {
    title: "Private by default",
    body: "Nothing you make is public. Keys, passwords and cards stay encrypted in your vault, never in a prompt, and aren't in the download.",
  },
];

export function YourData() {
  return (
    <section id="data" aria-labelledby="data-title" className="relative py-16 sm:py-24 lg:py-32">
      <div className="k-container">
        <SectionHeader
          id="data-title"
          eyebrow="Your data"
          title="Your data is yours. In writing."
          lede="Assistants have wiped memories and closed with 30 days' notice. Kestrel makes leaving easy, so staying is a choice."
        />
        <ul className="k-reveal mt-14 grid gap-4 md:grid-cols-3">
          {PROMISES.map((p) => (
            <li key={p.title} className="k-card p-7">
              <h3 className="text-[16px] font-semibold tracking-[-0.015em] text-ink">{p.title}</h3>
              <p className="mt-2 text-[15px] leading-[1.6] text-mute">{p.body}</p>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

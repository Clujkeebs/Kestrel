import { SectionHeader } from "../components/ui";

const PRINCIPLES = [
  {
    title: "Honest labels",
    body: "If something isn't built, it says so and says when. Agents leave a [blank] instead of inventing a price, and a failed step stays failed.",
  },
  {
    title: "You stay in charge",
    body: "Agents do the safe work on their own and ask before money, messages as you, deletes and anything that can't be undone. That line is enforced in code.",
  },
  {
    title: "Your data is yours",
    body: "Download everything any time, delete your account in one step, and never lose your work because a company changed its mind.",
  },
  {
    title: "Plain words",
    body: "No hype, no jargon. Things are called what they are: Home, Files, My Apps, Routines.",
  },
];

export function About() {
  return (
    <>
      <section aria-labelledby="why-title" className="relative py-20 sm:py-28">
        <div className="k-container grid gap-12 lg:grid-cols-[1fr_1.1fr] lg:gap-20">
          <SectionHeader id="why-title" eyebrow="Why" title="Software should work for you, not the other way round." />
          <div className="k-reveal space-y-5 text-[16.5px] leading-[1.75] text-mute">
            <p>
              Small businesses and busy people pay for a dozen apps and still do the work between them by hand: copy the order, check
              the price, remind the client, write the post. Assistants answer questions, then forget them.
            </p>
            <p>
              Kestrel is one place that holds your work and keeps doing it. Tell it what you run, and it builds the apps you need, puts a
              team of agents on a schedule and brings you only what needs your decision.
            </p>
            <p>
              It starts free on a free model, works on an iPad or any browser, and gets better with every model and service you
              connect.
            </p>
          </div>
        </div>
      </section>

      <section aria-labelledby="principles-title" className="relative border-y border-white/[0.06] bg-canvas py-16 sm:py-24 lg:py-32">
        <div className="k-container">
          <SectionHeader id="principles-title" eyebrow="How we build" title="Four rules we don't bend." />
          <ul className="k-reveal mt-12 grid gap-4 sm:grid-cols-2">
            {PRINCIPLES.map((p) => (
              <li key={p.title} className="k-card p-7">
                <h3 className="text-[17px] font-semibold tracking-[-0.015em] text-ink">{p.title}</h3>
                <p className="mt-2 text-[15px] leading-[1.65] text-mute">{p.body}</p>
              </li>
            ))}
          </ul>
        </div>
      </section>

      <section aria-labelledby="contact-title" className="relative py-16 sm:py-24 lg:py-32">
        <div className="k-container">
          <SectionHeader
            id="contact-title"
            eyebrow="Talk to us"
            title="We read everything."
            lede="In Kestrel, open Settings → About → Send feedback. It goes straight to the people who build it, and we answer within a day."
          />
        </div>
      </section>
    </>
  );
}

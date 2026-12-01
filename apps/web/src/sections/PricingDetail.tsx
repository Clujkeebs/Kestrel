import { Check, Minus } from "lucide-react";
import { SectionHeader } from "../components/ui";

type Cell = boolean | string;
const ROWS: { what: string; free: Cell; pro: Cell; max: Cell }[] = [
  { what: "Your whole Kestrel in any browser", free: true, pro: true, max: true },
  { what: "Agents, apps, routines and rules", free: true, pro: true, max: true },
  { what: "The free model, no key needed", free: true, pro: true, max: true },
  { what: "Your own Claude, GPT or Gemini keys", free: true, pro: true, max: true },
  { what: "Routine runs", free: "10 a day", pro: "No daily cap", max: "No daily cap" },
  { what: "Storage for your files", free: "1 GB", pro: "50 GB", max: "250 GB" },
  { what: "Download all your data", free: true, pro: true, max: true },
  { what: "New agents and devices first", free: false, pro: false, max: true },
];

const FAQ = [
  {
    q: "Is it really free?",
    a: "Yes. Free has everything in Kestrel, on a free model that needs no key. Plans pay for the server that keeps your routines running all day and for more storage.",
  },
  {
    q: "Can I pay today?",
    a: "Not yet. Paid plans open soon; until then nobody is limited and nobody is charged. When they open, you'll see it in the app first.",
  },
  {
    q: "What does the AI cost?",
    a: "Nothing on the free model. If you connect your own Claude, GPT or Gemini key, those providers bill you directly, Kestrel adds nothing, and it shows what a run costs before it starts.",
  },
  {
    q: "Can I cancel?",
    a: "Any time, from Settings. You keep your plan to the end of the month you paid for, and your data stays yours either way.",
  },
  {
    q: "What happens to my data if I leave?",
    a: "Download all of it in one zip from Settings → Account, then delete your account. Kestrel never deletes your data unless you ask.",
  },
];

function Mark({ v }: { v: Cell }) {
  if (v === true) return <Check size={17} strokeWidth={2.25} className="mx-auto text-accent" aria-label="Included" />;
  if (v === false) return <Minus size={17} className="mx-auto text-ghost" aria-label="Not included" />;
  return <span className="text-ink">{v}</span>;
}

export function PricingDetail() {
  return (
    <section aria-labelledby="compare-title" className="relative border-t border-white/[0.06] bg-canvas py-24 sm:py-32">
      <div className="k-container">
        <SectionHeader id="compare-title" eyebrow="Compare" title="What each plan includes." />
        <div className="k-reveal mt-12 overflow-x-auto rounded-[16px] ring-1 ring-white/[0.08] ring-inset">
          <table className="w-full min-w-[560px] text-[14.5px]">
            <thead className="bg-white/[0.03] text-[13px] text-mute">
              <tr>
                <th className="px-5 py-3 text-left font-medium" />
                <th className="w-[22%] px-5 py-3 text-center font-semibold text-ink">Free</th>
                <th className="w-[22%] px-5 py-3 text-center font-semibold text-ink">Pro · $20</th>
                <th className="w-[22%] px-5 py-3 text-center font-semibold text-ink">Max · $60</th>
              </tr>
            </thead>
            <tbody>
              {ROWS.map((r) => (
                <tr key={r.what} className="border-t border-white/[0.06]">
                  <td className="px-5 py-3.5 text-mute">{r.what}</td>
                  <td className="px-5 py-3.5 text-center">
                    <Mark v={r.free} />
                  </td>
                  <td className="px-5 py-3.5 text-center">
                    <Mark v={r.pro} />
                  </td>
                  <td className="px-5 py-3.5 text-center">
                    <Mark v={r.max} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>

        <div className="mt-24">
          <SectionHeader id="faq-title" eyebrow="Questions" title="Straight answers." />
          <dl className="k-reveal mt-10 grid gap-x-10 gap-y-8 md:grid-cols-2">
            {FAQ.map((f) => (
              <div key={f.q}>
                <dt className="text-[16px] font-semibold tracking-[-0.015em] text-ink">{f.q}</dt>
                <dd className="mt-2 text-[15px] leading-[1.65] text-mute">{f.a}</dd>
              </div>
            ))}
          </dl>
        </div>
      </div>
    </section>
  );
}

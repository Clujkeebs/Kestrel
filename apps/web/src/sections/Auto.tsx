import { SectionHeader } from "../components/ui";

const JOBS = [
  { job: "Chores", example: "File this, add a task, tidy a list", model: "The free model", note: "No key, no cost" },
  { job: "Writing", example: "A buyer reply, an invoice reminder", model: "Claude Haiku", note: "Fast and good with words" },
  { job: "Code and planning", example: "Build an app, plan a launch", model: "Claude Opus", note: "The strongest for hard work" },
  { job: "Research", example: "Sold prices, a competitor, a market", model: "Gemini", note: "Long reading with sources" },
];

export function Auto() {
  return (
    <section id="auto" aria-labelledby="auto-title" className="relative py-16 sm:py-28 lg:py-36">
      <div className="k-container">
        <SectionHeader
          id="auto-title"
          eyebrow="Auto"
          title="The right model for each step."
          lede="One reply can take several steps. Auto picks the best model you've connected for each one, and switches mid-reply when the job changes. The more you connect, the better it gets; with nothing connected, everything runs free."
        />
        <div className="k-reveal mt-14 overflow-hidden rounded-[16px] ring-1 ring-white/[0.08] ring-inset">
          <table className="w-full text-left text-[14.5px]">
            <thead className="bg-white/[0.03] font-mono text-[11.5px] tracking-[0.08em] text-faint uppercase">
              <tr>
                <th className="px-5 py-3 font-medium">Step</th>
                <th className="hidden px-5 py-3 font-medium sm:table-cell">For example</th>
                <th className="px-5 py-3 font-medium">Uses</th>
              </tr>
            </thead>
            <tbody>
              {JOBS.map((j) => (
                <tr key={j.job} className="border-t border-white/[0.06]">
                  <td className="px-5 py-4 font-medium text-ink">{j.job}</td>
                  <td className="hidden px-5 py-4 text-mute sm:table-cell">{j.example}</td>
                  <td className="px-5 py-4">
                    <span className="text-ink">{j.model}</span>
                    <span className="block text-[13px] text-faint">{j.note}</span>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <p className="k-reveal mt-5 text-[13.5px] text-faint">
          Connect Claude, GPT, Gemini or OpenRouter (one sign-in for all of them) in Settings → AI models. Usage on your own keys is
          billed by those providers, and Kestrel shows the cost before a run.
        </p>
      </div>
    </section>
  );
}

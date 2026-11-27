import { ArrowUpRight } from "lucide-react";
import { Contours } from "../components/Contours";
import { GitHubMark } from "../components/marks";
import { SectionHeader } from "../components/ui";
import { LICENSE, REPO } from "../lib/links";

const TERMS = [
  {
    figure: "Apache-2.0",
    title: "Free and open source at the core",
    body: "The shell and the deterministic Rust core, plus the vault and gateway as they land. Read every line, fork it, ship it.",
  },
  {
    figure: "0%",
    title: "Revenue tax",
    body: "Build and sell on Kestrel and keep what you earn. There is no platform cut on what you make.",
  },
  {
    figure: "Optional",
    title: "Cloud VM, later",
    body: "A paid, always-on VM for 24/7 agents and sync is planned for those who want it. Everything else runs on your own hardware.",
  },
];

export function OpenSource() {
  return (
    <section id="open-source" aria-labelledby="oss-title" className="relative py-28 sm:py-36">
      <div className="k-container">
        <SectionHeader
          id="oss-title"
          eyebrow="Open source"
          title="Own your OS. Pay only for what runs in the cloud."
          lede="Your desktop should not be a subscription. The core of Kestrel is free forever, and the only thing we plan to charge for is compute we run for you."
        />

        <div className="k-reveal k-card relative mt-16 overflow-hidden">
          <Contours
            width={1200}
            height={500}
            fields={[{ cx: 1080, cy: 40, rings: 16, step: 34, seed: 1.4 }]}
            focus={{ x: "90%", y: "10%" }}
            strength={0.8}
          />
          <ul className="relative grid divide-y divide-white/[0.07] md:grid-cols-3 md:divide-x md:divide-y-0">
            {TERMS.map((t) => (
              <li key={t.figure} className="p-7 sm:p-9">
                <p className="k-ink-fade text-[clamp(2.25rem,4vw,3rem)] leading-none font-semibold tracking-[-0.045em]">{t.figure}</p>
                <h3 className="mt-6 text-[16px] font-semibold tracking-[-0.015em] text-ink">{t.title}</h3>
                <p className="mt-2 text-[15px] leading-[1.6] text-mute">{t.body}</p>
              </li>
            ))}
          </ul>
          <div className="relative flex flex-col items-start gap-4 border-t border-white/[0.07] p-7 sm:flex-row sm:items-center sm:justify-between sm:p-9">
            <p className="max-w-[520px] text-[15px] text-mute">
              Issues, ideas and pull requests are welcome. The agent rules and sprint gates live in the repo too.
            </p>
            <div className="flex flex-wrap gap-3">
              <a href={REPO} className="k-btn" rel="noopener">
                <GitHubMark size={16} />
                Read the source
              </a>
              <a href={LICENSE} className="k-btn" rel="noopener">
                License
                <ArrowUpRight size={15} aria-hidden="true" />
              </a>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}

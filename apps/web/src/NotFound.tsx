import { ArrowLeft } from "lucide-react";
import { Contours } from "./components/Contours";
import { KestrelGlyph } from "./components/marks";

export function NotFound() {
  return (
    <main className="relative isolate grid min-h-dvh place-items-center overflow-hidden px-5 py-20 text-center">
      <div className="absolute inset-0 -z-10" aria-hidden="true">
        <Contours fields={[{ cx: 800, cy: 500, rings: 22, step: 40, seed: 0.7 }]} focus={{ x: "50%", y: "50%" }} />
      </div>
      <div className="flex max-w-[520px] flex-col items-center">
        <KestrelGlyph size={36} className="text-accent" />
        <p className="mt-8 font-mono text-[12px] tracking-[0.14em] text-mute uppercase">Error 404 · Off the map</p>
        <h1 className="k-display k-ink-fade mt-4 pb-1 text-[clamp(2.5rem,8vw,4.5rem)]">Nothing at this altitude.</h1>
        <p className="k-lede mt-5">The page you were looking for does not exist, or it has not been built yet.</p>
        <a href="/" className="k-btn k-btn-accent mt-9 h-12 px-6">
          <ArrowLeft size={16} strokeWidth={2.2} aria-hidden="true" />
          Back to kestrel.sh
        </a>
      </div>
      <div className="k-grain" aria-hidden="true" />
    </main>
  );
}

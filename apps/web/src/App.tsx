import { useReveal } from "./components/ui";
import { Download } from "./sections/Download";
import { Everywhere } from "./sections/Everywhere";
import { Footer } from "./sections/Footer";
import { Hero } from "./sections/Hero";
import { Nav } from "./sections/Nav";
import { OpenSource } from "./sections/OpenSource";
import { Pillars } from "./sections/Pillars";
import { Roadmap } from "./sections/Roadmap";
import { Today } from "./sections/Today";
import { YourData } from "./sections/YourData";
import { Pricing } from "./sections/Pricing";
import { ForYou } from "./sections/ForYou";
import { Team } from "./sections/Team";

export function App() {
  useReveal();
  return (
    <>
      <a
        href="#main"
        className="sr-only z-[70] rounded-lg bg-accent px-4 py-2 font-medium text-accent-ink focus:not-sr-only focus:fixed focus:top-3 focus:left-3"
      >
        Skip to content
      </a>
      <Nav />
      <main id="main">
        <Hero />
        <ForYou />
        <Team />
        <Today />
        <Pillars />
        <Everywhere />
        <Pricing />
        <YourData />
        <Roadmap />
        <OpenSource />
        <Download />
      </main>
      <Footer />
      <div className="k-grain" aria-hidden="true" />
    </>
  );
}

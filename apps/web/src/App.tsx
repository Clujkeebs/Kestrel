import { PageIntro, Site, type PageName } from "./site";
import { About } from "./sections/About";
import { Auto } from "./sections/Auto";
import { Download } from "./sections/Download";
import { Everywhere } from "./sections/Everywhere";
import { ForYou } from "./sections/ForYou";
import { Hero } from "./sections/Hero";
import { OpenSource } from "./sections/OpenSource";
import { Pillars } from "./sections/Pillars";
import { Pricing } from "./sections/Pricing";
import { PricingDetail } from "./sections/PricingDetail";
import { Roadmap } from "./sections/Roadmap";
import { Safety } from "./sections/Safety";
import { Team } from "./sections/Team";
import { Today } from "./sections/Today";
import { YourData } from "./sections/YourData";

export function Page({ page }: { page: PageName }) {
  return <Site page={page}>{body(page)}</Site>;
}

/** Home keeps its old name for the entry and tests. */
export function App() {
  return <Page page="home" />;
}

function body(page: PageName) {
  switch (page) {
    case "features":
      return (
        <>
          <PageIntro
            eyebrow="What it does"
            title="Everything Kestrel does today."
            lede="A desktop in your browser with your list, your files, apps it builds on request and agents that keep working. Every label below is kept honest: if something isn't built, it says so."
          />
          <Today />
          <Pillars />
          <Everywhere />
          <Roadmap />
          <Download />
        </>
      );
    case "agents":
      return (
        <>
          <PageIntro
            eyebrow="Agents"
            title="Hire a team in one conversation."
            lede="Kestrel builds specialists for the work you actually do, gives each one a job, its own tools and a schedule, and keeps every one of them inside the limits you set."
          />
          <Team header={false} />
          <Safety />
          <Auto />
          <Download />
        </>
      );
    case "pricing":
      return (
        <>
          <PageIntro
            eyebrow="Pricing"
            title="Free to start. Pay for the always-on part."
            lede="Plans pay for the server that keeps your agents and routines running while your iPad sleeps. Paid plans aren't open yet: until they are, everything is free."
          />
          <Pricing header={false} />
          <PricingDetail />
          <YourData />
        </>
      );
    case "about":
      return (
        <>
          <PageIntro
            eyebrow="About"
            title="One place that holds your work and keeps doing it."
            lede="Kestrel is a new kind of computer for people who run things: shops, clients, channels, classes. It's early, it's built in the open, and it says plainly what works today."
          />
          <About />
          <OpenSource />
          <Download />
        </>
      );
    default:
      return (
        <>
          <Hero />
          <ForYou />
          <Team />
          <Today />
          <Pricing more />
          <YourData />
          <Download />
        </>
      );
  }
}

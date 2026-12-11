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
import { GetKestrel, Requirements } from "./pages/Get";
import { Changelog, Guide, SecurityPage } from "./pages/Info";
import { ContactForm, ContactSide, StatusBoard } from "./pages/Live";
import { NotThis, UseCases } from "./pages/UseCases";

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
            lede="A desktop in your browser with your list, your files, apps it builds on request and agents that keep working, on an iPad, a phone or any computer."
          />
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
    case "use-cases":
      return (
        <>
          <PageIntro
            eyebrow="Use cases"
            title="Say what you do. See what it sets up."
            lede="Pick the kind of work closest to yours. Each one is a setup we run Kestrel through every week, with the same sentences a real customer would type."
          />
          <UseCases />
          <NotThis />
          <Download />
        </>
      );
    case "download":
      return (
        <>
          <PageIntro
            eyebrow="Get Kestrel"
            title="Open it anywhere. Nothing to install."
            lede="Kestrel runs in your browser and installs to your home screen in two taps. Your setup follows you to every device."
          />
          <GetKestrel />
          <Requirements />
        </>
      );
    case "guide":
      return (
        <>
          <PageIntro
            eyebrow="Guide"
            title="Your first week with Kestrel."
            lede="Six short parts: from making your account to routines that run while you sleep."
          />
          <Guide />
        </>
      );
    case "changelog":
      return (
        <>
          <PageIntro
            eyebrow="Changelog"
            title="What changed, day by day."
            lede="Every change that shipped, in the words it was written in. Search it, or filter by part of Kestrel."
          />
          <Changelog />
        </>
      );
    case "security":
      return (
        <>
          <PageIntro
            eyebrow="Security"
            title="Rules in code, not promises in a prompt."
            lede="Kestrel's agents use your files, accounts and money. Here is what stops them doing anything you didn't agree to, and how to check it yourself."
          />
          <SecurityPage />
        </>
      );
    case "status":
      return (
        <>
          <PageIntro eyebrow="Status" title="Is Kestrel up?" lede="Live checks of Kestrel Cloud, run from this website's server." />
          <StatusBoard />
        </>
      );
    case "contact":
      return (
        <>
          <PageIntro
            eyebrow="Contact"
            title="Write to the people who build it."
            lede="Questions, ideas, something broken, a business that might fit: a person reads every message."
          />
          <section className="pb-24 sm:pb-32">
            <div className="k-container grid gap-6 lg:grid-cols-[1.4fr_1fr]">
              <div className="k-reveal">
                <ContactForm />
              </div>
              <div className="k-reveal [--k-delay:80ms]">
                <ContactSide />
              </div>
            </div>
          </section>
        </>
      );
    default:
      return (
        <>
          <Hero />
          <ForYou />
          <Team teaser />
          <Today />
          <Pricing more />
          <YourData />
          <Download />
        </>
      );
  }
}

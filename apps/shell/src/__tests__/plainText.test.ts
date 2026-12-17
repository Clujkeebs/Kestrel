import { describe, expect, it } from "vitest";
import { plainText } from "../lib/plainText";

describe("plainText", () => {
  it("turns a markdown table report into a readable line", () => {
    const md = "**Overdue clients: 1**\n\n| Client | Phone |\n|---|---|\n| Bella | 555-0142 |\n\n- Draft saved";
    expect(plainText(md)).toBe("Overdue clients: 1 Client · Phone Bella · 555-0142 Draft saved");
  });
});

import { withoutDoneNote } from "../lib/plainText";
describe("withoutDoneNote", () => {
  it("drops a copied history note, keeps the answer", () => {
    expect(withoutDoneNote("Total outstanding: $5,200.\n\n[Done in this reply: Read app Invoices]")).toBe("Total outstanding: $5,200.");
    expect(withoutDoneNote("Plain answer.")).toBe("Plain answer.");
  });
  it("asks a repeated question once", () => {
    const out = withoutDoneNote(
      "What do you sell, and where?\n\nI made your Inventory app.\n\nWhat do you sell, and where? Tell me and I'll add it.",
    );
    expect(out.match(/What do you sell/g)?.length).toBe(1);
    expect(out).toContain("Tell me and I'll add it.");
    expect(withoutDoneNote("- one\n- two")).toBe("- one\n- two");
  });
});

import { plainStep } from "../components/AiDrawer";
describe("plainStep", () => {
  it("reads like words, not code", () => {
    expect(plainStep("Open https://www.pricecharting.com/search/products?q=x")).toBe("Open pricecharting.com");
    expect(plainStep("Change the look: Card Shipper: dark look, green accent")).toBe("Change the look: dark look, green accent");
    expect(plainStep("Build desktop widget ReadyToShip")).toBe("Build desktop widget Ready To Ship");
    expect(plainStep("Build desktop widget TodaysBookings")).toBe("Build desktop widget Today's Bookings");
    expect(plainStep("Build desktop widget To Ship Widget")).toBe("Build desktop widget To Ship");
    expect(plainStep("Change the look: Initial setup: dark look with green accent")).toBe("Change the look: dark look with green accent");
    expect(plainStep("Change the look: Dark forest palette with green accent")).toBe("Change the look: Dark forest look with green accent");
    expect(plainStep("Build desktop widget ToShipWidget")).toBe("Build desktop widget To Ship");
    expect(plainStep("Change the look: Warm cream background per operator request")).toBe("Change the look: Warm cream background");
    expect(plainStep("Change the look: Operator wants a cream-colored screen")).toBe("Change the look: you want a cream-colored screen");
    expect(plainStep("Change the look: Setup: dark look with green accent for card seller")).toBe(
      "Change the look: dark look with green accent",
    );
    expect(plainStep("Change the look: Dark look with green accent for Pokemon card seller")).toBe(
      "Change the look: Dark look with green accent",
    );
    expect(plainStep("Change the look: Set dark look with green accent for TCG Shipper")).toBe(
      "Change the look: Set dark look with green accent",
    );
    expect(plainStep("Connect zapier")).toBe("Connect Zapier");
  });
});

import { shipTarget } from "../lib/shipped";
describe("shipTarget", () => {
  it("reads the item a ship to-do is about", () => {
    expect(shipTarget("Ship Mew ex")).toBe("Mew ex");
    expect(shipTarget("Ship Charizard ex SIR to buyer")).toBe("Charizard ex SIR");
    expect(shipTarget("Reply to Card Throne")).toBeNull();
  });
});

import { renderToStaticMarkup } from "react-dom/server";
import { createElement } from "react";
import { Markdown } from "../lib/markdown";
describe("Markdown tables", () => {
  it("draws a table, also when it was squeezed onto one line", () => {
    const html = renderToStaticMarkup(createElement(Markdown, { source: "| Grade | Price |\n|---|---|\n| PSA 10 | $3,390 |" }));
    expect(html).toContain("<table");
    expect(html).toContain("PSA 10");
    const one = renderToStaticMarkup(
      createElement(Markdown, { source: "| Condition | Price | |---|---| | Ungraded | $1,466 | | PSA 10 | $3,390 |" }),
    );
    expect(one).toContain("<table");
    expect(one).not.toContain("|---");
  });
});

import { plainChat } from "../components/SpotlightPalette";
describe("plainChat", () => {
  it("shows a chat snippet without markdown", () => {
    expect(plainChat("**Okafor** — invoice #12\n- due *Friday*\n[draft](Kestrel/Drafts/x.md)")).toBe(
      "Okafor — invoice #12 · due Friday · draft",
    );
    expect(plainChat("Done.\n---\nIt's saved at Kestrel/Drafts/bean.txt")).toBe("Done. · It's saved at bean.txt");
  });
});

describe("isMetaNote", () => {
  it("drops notes about its own bookkeeping, keeps real sentences", async () => {
    const { isMetaNote, withoutDoneNote } = await import("../lib/plainText");
    expect(isMetaNote("Save that as the lasting fact before I ask anything else.")).toBe(true);
    expect(isMetaNote("It's saved.")).toBe(true);
    expect(isMetaNote("I'm waiting on your answer to the question above.")).toBe(true);
    expect(isMetaNote("Saved the Orders app with your three orders.")).toBe(false);
    expect(withoutDoneNote("Got it. It's saved. What look do you want?")).toBe("Got it. What look do you want?");
  });
});

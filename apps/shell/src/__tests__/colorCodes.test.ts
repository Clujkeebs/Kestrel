import { describe, expect, it } from "vitest";
import { planForDisplay, withoutColorCodes } from "../lib/plainText";

describe('setup plan leaves out color codes (live check: "green accent (#008000)")', () => {
  it("drops a bracketed code and keeps the words", () => {
    expect(withoutColorCodes("1. Look — dark palette with a green accent (#008000).")).toBe("1. Look — dark palette with a green accent.");
    expect(withoutColorCodes("soft teal (#3AB)")).toBe("soft teal");
  });
  it("leaves other brackets alone", () => {
    expect(withoutColorCodes("Status (In stock, Sold) and #1 seller")).toBe("Status (In stock, Sold) and #1 seller");
  });
});

describe("setup plan never says a step is already done before Build it", () => {
  it("drops the claim and keeps the step", () => {
    expect(planForDisplay("1. **Appearance** — Dark palette with green accent, already set")).toBe(
      "1. **Appearance** — Dark palette with green accent",
    );
    expect(planForDisplay("Look: dark (#111111) (already applied).")).toBe("Look: dark.");
    expect(planForDisplay("**Look**: Dark palette with green accent — already set.")).toBe("**Look**: Dark palette with green accent.");
  });
  it("leaves other words alone", () => {
    expect(planForDisplay("Ship-day routine — runs on Mon, Wed, Fri")).toBe("Ship-day routine — runs on Mon, Wed, Fri");
  });
});

describe('a plan written twice shows once (live check: two lists, two "Build it?")', () => {
  it("keeps the intro, the last plan and one Build it?", async () => {
    const { planForDisplay } = await import("../lib/plainText");
    const twice =
      "Here's your setup:\n\n1. App – Card Inventory\n2. Widget – To ship\n\nBuild it?\n\n1. App – Card Inventory (eBay)\n2. Widget – To ship\n\nBuild it?";
    const out = planForDisplay(twice);
    expect(out.match(/Build it\?/g)).toHaveLength(1);
    expect(out.startsWith("Here's your setup:")).toBe(true);
    expect(out).toContain("(eBay)");
    expect(out.match(/Card Inventory/g)).toHaveLength(1);
  });
  it("leaves a single plan alone", async () => {
    const { planForDisplay } = await import("../lib/plainText");
    const once = "Here's your setup:\n\n1. App – Shoots\n\nBuild it?";
    expect(planForDisplay(once)).toBe(once);
  });
});

describe("the plan speaks their words (live check: Realm, #008000, (compute))", () => {
  it("drops a bare color code and Kestrel's own words", async () => {
    const { planForDisplay } = await import("../lib/plainText");
    const out = planForDisplay(
      '1. Realm — "Card Seller" (dark look, green accent #008000)\n2. Apps — Cost, profit (compute)\n3. Routines — Mon at 9:00 AM (desktop)',
    );
    expect(out).toContain('Space — "Card Seller" (dark look, green accent)');
    expect(out).toContain("Cost, profit\n");
    expect(out).toContain("9:00 AM");
    expect(out).not.toMatch(/#008000|Realm|\(compute\)|\(desktop\)/);
  });
  it('drops "(applied)": nothing is built yet (live check)', async () => {
    const { planForDisplay } = await import("../lib/plainText");
    expect(planForDisplay("Appearance — Dark palette, green accent (applied)")).toBe("Appearance — Dark palette, green accent");
  });
  it("drops one in code marks", async () => {
    const { planForDisplay } = await import("../lib/plainText");
    expect(planForDisplay("green accent (palette dark, accent `#008000` )")).toBe("green accent (palette dark, accent)");
  });
  it("leaves a word with # alone", async () => {
    const { planForDisplay } = await import("../lib/plainText");
    expect(planForDisplay("Order #1234 ships")).toBe("Order #1234 ships");
  });
});

import { describe, expect, it } from "vitest";
import { planForDisplay } from "../lib/plainText";

const twice = `Here's your setup proposal:

1. **Appearance**: Dark look with green accent
2. **Card Inventory app**: Tracks each card
3. **To Ship widget**: Cards sold and not shipped
4. **Zapier connector**: Links eBay

After I build these, I'll end with **Build it?** — just confirm and I'll set everything up.

1. **Card Inventory app**: Tracks each card, with fields
2. **To Ship widget**: Cards sold and not shipped, by ship-by date
3. **Zapier connector**: Links eBay

Build it?`;

describe("the same plan written twice", () => {
  it("keeps the heading and the last list only", () => {
    const out = planForDisplay(twice);
    expect(out).toContain("Here's your setup proposal:");
    expect(out.match(/Card Inventory app/g)?.length).toBe(1);
    expect(out).not.toContain("After I build these");
    expect(out).toContain("with fields");
    expect(out.trim().endsWith("Build it?")).toBe(true);
  });
  it("leaves one list alone", () => {
    const one = "Here's your plan:\n\n1. **Notes app**: one\n2. **Widget**: two\n\nBuild it?";
    expect(planForDisplay(one)).toContain("1. **Notes app**");
  });
});

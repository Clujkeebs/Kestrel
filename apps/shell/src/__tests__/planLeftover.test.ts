import { describe, expect, it } from "vitest";
import { planForDisplay } from "../lib/plainText";

describe("finished setup summary", () => {
  it("drops a leftover next-step line and talks to the person", () => {
    const text =
      "**Now create the ship-day widget:**\n\n**All built. Here's what's now on their Home:**\n\n- App\n\nThey can ask next: \"List my cards\"";
    const out = planForDisplay(text);
    expect(out).not.toContain("Now create");
    expect(out).toContain("now on your Home");
    expect(out).toContain("You can ask next");
  });

  it("drops stacked 'Now creating' lines above plain sentences", () => {
    const text =
      '**Now creating the Card Inventory app:**\n\n**Now creating the "To ship" widget:**\n\nChanged the look.\nBuilt Card Inventory.';
    const out = planForDisplay(text);
    expect(out).not.toContain("Now creating");
    expect(out).toContain("Changed the look.");
  });

  it("leaves out setting names in the look line", () => {
    const out = planForDisplay("- **Appearance** — forest palette (dark look) with green accent, kestrel font, chat drawer.");
    expect(out).toContain("with green accent.");
    expect(out).not.toMatch(/kestrel font|chat drawer/);
  });

  it("keeps a sum but not the word compute", () => {
    expect(planForDisplay("buyer, profit (compute: price minus cost).")).toContain("profit (price minus cost).");
  });

  it("keeps a next-step line that has a list under it", () => {
    const text = "Now create these:\n\n- A widget\n- A routine";
    expect(planForDisplay(text)).toContain("Now create these:");
  });
});

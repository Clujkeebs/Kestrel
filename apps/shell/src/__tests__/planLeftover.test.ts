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

  it("keeps a next-step line that has a list under it", () => {
    const text = "Now create these:\n\n- A widget\n- A routine";
    expect(planForDisplay(text)).toContain("Now create these:");
  });
});

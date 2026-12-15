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

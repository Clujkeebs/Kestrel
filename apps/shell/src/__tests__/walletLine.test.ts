import { describe, expect, it } from "vitest";
import { cardLine } from "../lib/walletLine";

describe("cardLine", () => {
  it("doesn't repeat what the name already says", () => {
    expect(cardLine({ label: "Visa 4242", brand: "Visa", last4: "4242", exp: "08/29" })).toBe("Expires 08/29");
  });
  it("shows brand and last 4 under a custom name", () => {
    expect(cardLine({ label: "Work card", brand: "Visa", last4: "4242", exp: "08/29" })).toBe("Visa •••• 4242 · Expires 08/29");
  });
  it("leaves out missing parts instead of a dangling dot", () => {
    expect(cardLine({ label: "Work card", brand: "Visa", last4: "4242" })).toBe("Visa •••• 4242");
    expect(cardLine({ label: "Card" })).toBe("Card");
  });
});

import { describe, expect, it } from "vitest";
import { shortLabel } from "../lib/dockLabel";

describe("shortLabel", () => {
  it("keeps the whole name, never a first word that names something else", () => {
    expect(shortLabel("Orders", ["Orders"])).toBe("Orders");
    // "Card" alone read as a different app; the Dock ends the long name with an ellipsis instead.
    expect(shortLabel("Card Inventory", ["Card Inventory", "Orders"])).toBe("Card Inventory");
  });
  it("tells apart apps that start with the same word (review 119)", () => {
    const all = ["Bakery Orders", "Bakery Costs"];
    expect(shortLabel("Bakery Orders", all)).toBe("Orders");
    expect(shortLabel("Bakery Costs", all)).toBe("Costs");
  });
});

describe("shortLabel capitals", () => {
  it("starts with a capital even when the app's words don't (review 121)", () => {
    expect(shortLabel("Candle orders", ["Candle orders", "Candle costs"])).toBe("Orders");
  });
});

describe("shortLabel filler words", () => {
  it("skips words that say nothing on their own (review 139)", () => {
    expect(shortLabel("What I Owe Kai", ["What I Owe Kai", "Dog Walks"])).toBe("Owe Kai");
    expect(shortLabel("My Client Payments", ["My Client Payments"])).toBe("Client Payments");
  });
});

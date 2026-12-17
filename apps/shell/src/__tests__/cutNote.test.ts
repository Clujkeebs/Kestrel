import { describe, expect, it } from "vitest";
import { withoutCutNote } from "../lib/plainText";

describe("withoutCutNote", () => {
  it("drops the italic cut-off note the setup card already covers", () => {
    const text =
      "Built Card Inventory.\n\n_The model's reply was cut off. Kilo's free models are busy right now. Only the steps listed above happened: anything else this reply mentions was not saved, so send that part again._";
    expect(withoutCutNote(text)).toBe("Built Card Inventory.");
  });

  it("leaves a reply without the note alone", () => {
    expect(withoutCutNote("Built Walks. Want a reminder too?")).toBe("Built Walks. Want a reminder too?");
  });
});

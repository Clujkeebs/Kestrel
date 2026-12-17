import { describe, expect, it } from "vitest";
import { plainHyphens } from "../widget-host/kit";

describe("plainHyphens", () => {
  it("turns non-breaking hyphens and spaces into plain ones", () => {
    expect(plainHyphens("Tune‑up")).toBe("Tune-up");
    expect(plainHyphens("Wheel true")).toBe("Wheel true");
    expect(plainHyphens("Overhaul")).toBe("Overhaul");
  });
});

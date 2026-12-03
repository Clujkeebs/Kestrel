import { describe, expect, it } from "vitest";
import { sameValue } from "../widget-host/kit";

describe("sameValue: totals and filter tabs match how an agent or the form wrote it", () => {
  it("treats case, booleans and blanks alike", () => {
    expect(sameValue("No", "no")).toBe(true);
    expect(sameValue(false, "No")).toBe(true);
    expect(sameValue(undefined, "No")).toBe(true);
    expect(sameValue(true, "Yes")).toBe(true);
    expect(sameValue(" Paid ", "paid")).toBe(true);
    expect(sameValue("Paid", "Unpaid")).toBe(false);
  });
});

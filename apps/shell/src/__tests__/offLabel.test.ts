import { describe, expect, it } from "vitest";
import { offLabel } from "../widget-host/kit";

describe("offLabel", () => {
  it("says an unticked box in plain words", () => {
    expect(offLabel("Final paid")).toBe("Final not paid");
    expect(offLabel("Paid")).toBe("Not paid");
    expect(offLabel("Deposit non-refundable")).toBe("Deposit refundable");
    expect(offLabel("Waiver signed")).toBe("Waiver signed: no");
  });
});

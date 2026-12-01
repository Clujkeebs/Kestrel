import { describe, expect, it } from "vitest";
import { plainText } from "../lib/plainText";

describe("plainText", () => {
  it("turns a markdown table report into a readable line", () => {
    const md = "**Overdue clients: 1**\n\n| Client | Phone |\n|---|---|\n| Bella | 555-0142 |\n\n- Draft saved";
    expect(plainText(md)).toBe("Overdue clients: 1 Client · Phone Bella · 555-0142 Draft saved");
  });
});

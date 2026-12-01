import { describe, expect, it } from "vitest";
import { plainText } from "../lib/plainText";

describe("plainText", () => {
  it("turns a markdown table report into a readable line", () => {
    const md = "**Overdue clients: 1**\n\n| Client | Phone |\n|---|---|\n| Bella | 555-0142 |\n\n- Draft saved";
    expect(plainText(md)).toBe("Overdue clients: 1 Client · Phone Bella · 555-0142 Draft saved");
  });
});

import { withoutDoneNote } from "../lib/plainText";
describe("withoutDoneNote", () => {
  it("drops a copied history note, keeps the answer", () => {
    expect(withoutDoneNote("Total outstanding: $5,200.\n\n[Done in this reply: Read app Invoices]")).toBe("Total outstanding: $5,200.");
    expect(withoutDoneNote("Plain answer.")).toBe("Plain answer.");
  });
});

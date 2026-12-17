import { describe, expect, it } from "vitest";
import { planForDisplay } from "../lib/plainText";

describe("planForDisplay headings", () => {
  it("shows one heading when the plan has two in a row", () => {
    const text = "**Here's your setup plan:**\n\n**Your setup:**\n\n1. **Appearance** — Dark palette\n\nBuild it?";
    const out = planForDisplay(text);
    expect(out).toContain("Here's your setup plan:");
    expect(out).not.toContain("Your setup:**");
    expect(out).toContain("1. **Appearance**");
  });
  it("keeps a single heading", () => {
    const text = "Here's your setup:\n\n1. Appearance — green\n\nBuild it?";
    expect(planForDisplay(text)).toBe(text);
  });
});

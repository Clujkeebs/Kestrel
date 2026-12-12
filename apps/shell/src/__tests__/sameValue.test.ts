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

describe("periodOfTotal: a total's period is a day test, never a value to match", () => {
  it("reads this week / today / this month from the label or a where value", async () => {
    const { periodOfTotal, isPeriodWord } = await import("../widget-host/kit");
    const iso = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    const now = new Date();
    const today = iso(now);
    const longAgo = iso(new Date(now.getFullYear() - 1, now.getMonth(), 1));
    // Review 116: "This week's taken" and "This week's earned" stayed $0.00 while rows held money.
    const week = periodOfTotal({ label: "This week's taken" })!;
    expect(week(today)).toBe(true);
    expect(week(longAgo)).toBe(false);
    expect(periodOfTotal({ label: "Earned", where: { date: "this week" } })!(today)).toBe(true);
    expect(periodOfTotal({ label: "Taken in today" })!(today)).toBe(true);
    expect(periodOfTotal({ label: "Taken in today" })!(longAgo)).toBe(false);
    expect(periodOfTotal({ label: "Owed" })).toBeUndefined();
    expect(isPeriodWord("this week")).toBe(true);
    expect(isPeriodWord("Paid")).toBe(false);
  });
});

describe("noDoubleDollar: money() writes the $ itself", () => {
  it("drops a $ written in front of money() in JSX text or a template", async () => {
    const { noDoubleDollar } = await import("../widget-host/fixups");
    expect(noDoubleDollar('children: ["Earned: $", money(earned)]')).toBe('children: ["Earned: ", money(earned)]');
    expect(noDoubleDollar("`at $${money(rate)} = $${money(pay)}`")).toBe("`at ${money(rate)} = ${money(pay)}`");
    expect(noDoubleDollar("`${money(pay)}`")).toBe("`${money(pay)}`");
    expect(noDoubleDollar('"Price $", price')).toBe('"Price $", price');
  });
});

describe("choices written as numbers or objects", () => {
  it('never crash the app (review 118: "e.trim is not a function")', async () => {
    const { startChoice, openOption, optionText } = await import("../widget-host/kit");
    expect(optionText(18)).toBe("18");
    expect(optionText({ value: "Books", label: "Books" })).toBe("Books");
    expect(startChoice([18, 45])).toBe("");
    expect(openOption([{ value: "Paid" }, { value: "Unpaid" }])).toBe("Unpaid");
  });
});

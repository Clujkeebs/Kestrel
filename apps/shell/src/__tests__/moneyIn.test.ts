import { describe, expect, it } from "vitest";
import { moneyIn } from "../widget-host/kit";

describe("moneyIn", () => {
  const today = new Date();
  const iso = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;
  const rows = [{ client: "Parks", date: iso, amount_paid: 120 }];
  it("takes a period word or nothing instead of a day test (review 134: the widget crashed)", () => {
    expect(moneyIn(rows, (() => true) as (d: unknown) => boolean)).toBe(120);
    expect(moneyIn(rows, "this week")).toBe(120);
    expect(moneyIn(rows, "month")).toBe(120);
    expect(moneyIn(rows)).toBe(120);
    expect(moneyIn(rows, () => false)).toBe(0);
  });
});

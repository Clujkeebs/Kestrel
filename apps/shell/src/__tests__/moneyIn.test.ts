import { describe, expect, it } from "vitest";
import { moneyIn, moneyOut, shortDate } from "../widget-host/kit";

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

describe("a paid tick and costs (review 151)", () => {
  const d = new Date();
  const iso = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  it("counts a row ticked paid at its price, never an unpaid one", () => {
    const rows = [
      { client: "Patel", price: 60, paid: true, date: iso },
      { client: "Okafor", price: 85, paid: true, date: iso },
      { client: "Reyes", price: 170, paid: false, date: iso },
    ];
    expect(moneyIn(rows, "week")).toBe(145);
  });
  it("adds up costs with moneyOut", () => {
    expect(
      moneyOut(
        [
          { what: "shampoo", amount: 38.5, date: iso },
          { what: "old", amount: 9, date: "2020-01-01" },
        ],
        "week",
      ),
    ).toBe(38.5);
  });
  it("shortDate() with nothing is today", () => {
    expect(shortDate()).not.toBe("—");
    expect(shortDate(undefined)).toBe("—");
  });
});

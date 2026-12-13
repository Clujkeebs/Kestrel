import { describe, expect, it } from "vitest";
import { money, moneyIn, moneyOut, shortDate, inThisMonth, isPeriodWord, periodOfTotal, isOwedKey } from "../widget-host/kit";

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

describe("deposits and balances on their own days (review 154)", () => {
  const d = new Date();
  const iso = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  it("counts each payment on its own date, never the deposit's", () => {
    const rows = [
      { client: "Nguyens", price: 3800, depositPaid: 1000, depositPaidOn: iso, balancePaid: 0 },
      { client: "Priya & Leo", price: 2400, depositPaid: 600, depositPaidOn: "2020-10-02", balancePaid: 1800, balancePaidOn: iso },
    ];
    expect(moneyIn(rows, inThisMonth)).toBe(2800);
  });
  it("reads { inThisMonth: true } in a where as this month", () => {
    expect(isPeriodWord({ inThisMonth: true })).toBe(true);
    expect(isPeriodWord({ $inThisMonth: true })).toBe(true);
    expect(periodOfTotal({ label: "Spent", where: { date: { inThisMonth: true } } })).toBe(inThisMonth);
    expect(isPeriodWord({ status: "Paid" })).toBe(false);
  });
});

describe("a balance paid is not owed (review 156)", () => {
  it("isOwedKey skips paid fields", () => {
    expect(isOwedKey("balancePaid Balance paid")).toBe(false);
    expect(isOwedKey("balanceDue Balance due")).toBe(true);
    expect(isOwedKey("unpaid Unpaid")).toBe(true);
  });
});

describe("a balance paid beside its due date (review 161)", () => {
  const d = new Date();
  const iso = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  it("counts the payment on the day it came in, never its due date", () => {
    const row = { client: "Priya & Leo", balanceDueDate: "2020-11-05", balancePaid: 1800, balancePaidOn: iso };
    expect(moneyIn([row], "month")).toBe(1800);
  });
  it("reads an app total that's already written out", () => {
    expect(money("$4,950.00")).not.toBe("—");
    expect(money("$4,950.00")).toBe(money(4950));
    expect(money("soon")).toBe("—");
  });
});

describe("a month name as the period (review 165)", () => {
  it("counts only that month, not every month", () => {
    const d = new Date();
    const iso = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-05`;
    const name = d.toLocaleString("en-US", { month: "long" });
    const rows = [
      { deposit: 1000, depositOn: iso },
      { deposit: 600, depositOn: "2001-01-02" },
    ];
    expect(moneyIn(rows, name)).toBe(1000);
  });
});

describe("a deposit that hasn't come in (review 168)", () => {
  it("skips a deposit ticked not paid, and money on an inquiry", () => {
    const d = new Date();
    const iso = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-05`;
    const rows = [
      { client: "Halls", status: "Inquiry", deposit: 1000, depositOn: iso, depositPaid: false },
      { client: "Kim", status: "Booked", deposit: 500, depositOn: iso, depositPaid: false },
      { client: "Nguyen", status: "Booked", deposit: 1000, depositOn: iso, depositPaid: true },
    ];
    expect(moneyIn(rows, "month")).toBe(1000);
  });
});

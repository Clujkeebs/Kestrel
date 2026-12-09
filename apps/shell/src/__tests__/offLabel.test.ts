import { describe, expect, it } from "vitest";
import {
  billedField,
  moneyIn,
  shortDate,
  countLike,
  offLabel,
  owesNothingShown,
  moneyTotal,
  paidDay,
  paidFields,
  unbilled,
  weekRange,
} from "../widget-host/kit";

describe("offLabel", () => {
  it("says an unticked box in plain words", () => {
    expect(offLabel("Final paid")).toBe("Final not paid");
    expect(offLabel("Paid")).toBe("Not paid");
    expect(offLabel("Deposit non-refundable")).toBe("Deposit refundable");
    expect(offLabel("Waiver signed")).toBe("Waiver signed: no");
  });
});

describe("owesNothingShown", () => {
  const fee = [
    { key: "fee", label: "Fee", type: "money" },
    { key: "paidAmt", label: "Amount paid", type: "money" },
    { key: "owed", label: "Owed", compute: "fee - paidAmt" },
  ];
  it("a fee paid in full owes nothing (review 95)", () => {
    expect(owesNothingShown({ fee: 25, paidAmt: 25, owed: 0 }, fee)).toBe(true);
    expect(owesNothingShown({ fee: 25, paidAmt: 0, owed: 25 }, fee)).toBe(false);
    expect(owesNothingShown({ fee: 25, owed: "" }, fee)).toBe(false);
  });
  it("a $0 lesson a monthly plan covers owes nothing", () => {
    const lesson = [{ key: "price", label: "Price", type: "money" }];
    expect(owesNothingShown({ price: 0 }, lesson)).toBe(true);
    expect(owesNothingShown({ price: 55 }, lesson)).toBe(false);
  });
});

describe("countLike", () => {
  it("a count typed as money reads as a number (review 95)", () => {
    expect(countLike({ key: "sessionsLeft", label: "Sessions left" })).toBe(true);
    expect(countLike({ key: "lessonPrice", label: "Price per lesson" })).toBe(false);
    expect(countLike({ key: "amount", label: "Amount" })).toBe(false);
  });
});

describe("paidFields", () => {
  const money = [
    { key: "totalPrice", label: "Total price" },
    { key: "deposit", label: "Deposit" },
    { key: "amountPaid", label: "Amount paid" },
  ];
  it("counts an amount paid that already holds the deposit once (review 99)", () => {
    const all = [
      ...money,
      {
        key: "balanceOwed",
        label: "Balance owed",
        compute: (r: { totalPrice: number; amountPaid: number }) => r.totalPrice - r.amountPaid,
      },
    ];
    expect(paidFields(money, [], all).map((f) => f.key)).toEqual(["amountPaid"]);
  });
  it("keeps both when the balance takes both off", () => {
    const all = [
      ...money,
      {
        key: "balanceOwed",
        label: "Balance owed",
        compute: (r: { totalPrice: number; deposit: number; amountPaid: number }) => r.totalPrice - r.deposit - r.amountPaid,
      },
    ];
    expect(paidFields(money, [], all).map((f) => f.key)).toEqual(["deposit", "amountPaid"]);
  });
});

describe("billed at month end (review 100)", () => {
  const fields = [
    { key: "client", label: "Client", type: "text" },
    { key: "price", label: "Price", type: "money" },
    { key: "billed", label: "Billed", type: "checkbox" },
  ];
  it("finds the Billed tick, never an Unbilled one", () => {
    expect(billedField(fields)?.key).toBe("billed");
    expect(billedField([{ key: "unbilled", label: "Unbilled", type: "checkbox" }])).toBeUndefined();
  });
  it("a visit owes nothing until it's on an invoice", () => {
    expect(unbilled({ billed: false }, "billed")).toBe(true);
    expect(unbilled({}, "billed")).toBe(true);
    expect(unbilled({ billed: true }, "billed")).toBe(false);
    expect(unbilled({ billed: "2026-11-30" }, "billed")).toBe(false);
  });
});

describe("what you paid for stock", () => {
  it("is a cost, not money in", () => {
    const f = [
      { key: "pricePaid", label: "What you paid" },
      { key: "amountPaid", label: "Amount paid" },
    ];
    expect(paidFields(f, [], f).map((x) => x.key)).toEqual(["amountPaid"]);
  });
});

describe("money in by the day it came in (review 102)", () => {
  it("reads the paid-on date, else the row's date", () => {
    expect(paidDay({ date: "2026-12-12", deposit: 100, paidOn: "2026-12-05" })).toBe("2026-12-05");
    expect(paidDay({ date: "2026-12-01", paid: 140 })).toBe("2026-12-01");
    expect(paidDay({ date: "2026-12-12", paidOn: "" })).toBe("2026-12-12");
  });
  it("writes this week's dates instead of fixed text", () => {
    expect(weekRange()).toMatch(/^[A-Z][a-z]{2} \d{1,2}(–\d{1,2}| – [A-Z][a-z]{2} \d{1,2})$/);
  });
});

describe("money totals look like money (review 103)", () => {
  it("formats a worked-out balance as money, not hours", () => {
    expect(moneyTotal({ label: "Owed" }, { key: "balance", label: "Balance", type: "number", compute: () => 0 })).toBe(true);
    expect(moneyTotal({ label: "Hours" }, { key: "hours", label: "Hours", type: "number" })).toBe(false);
    expect(moneyTotal({ label: "Loaves" }, { key: "loaves", label: "Loaves", type: "number" })).toBe(false);
  });
});

describe("money in counts deposits on their own day (review 104)", () => {
  it("adds a deposit paid this month beside payments", () => {
    const rows = [
      { owner: "Jen Ortiz", date: "2026-12-06", paid: 66, datePaid: "2026-12-06" },
      { owner: "Ada Kim", date: "2026-12-18", deposit: 75, depositPaidOn: "2026-12-06", paid: 0, datePaid: "" },
      { owner: "Sam Patel", date: "2026-11-30", paid: 380, datePaid: "2026-11-30" },
    ];
    const dec = (d: unknown) => String(d ?? "").startsWith("2026-12");
    expect(moneyIn(rows, dec)).toBe(141);
  });
  it("counts a day's card and cash sales as money in, a total beside them once", () => {
    const dec = (d: unknown) => String(d ?? "").startsWith("2026-12");
    const days = [
      { date: "2026-12-07", card_sales: 410, cash_sales: 95, brewery_fee: 0, notes: "" },
      { date: "2026-12-08", total_sales: 300, card_sales: 200, cash_sales: 100 },
      { date: "2026-12-09", total_sales: 560 },
      { date: "2026-11-30", card_sales: 999 },
    ];
    expect(moneyIn(days, dec)).toBe(505 + 300 + 560);
  });
  it("shows no date as a dash, never Jan 1, 1970", () => {
    expect(shortDate(0)).toBe("—");
  });
});

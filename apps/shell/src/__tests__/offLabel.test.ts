import { describe, expect, it } from "vitest";
import { countLike, offLabel, owesNothingShown } from "../widget-host/kit";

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

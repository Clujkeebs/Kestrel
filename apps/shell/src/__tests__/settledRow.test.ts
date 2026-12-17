import { describe, expect, it } from "vitest";
import { settledRow } from "../widget-host/kit";

describe("settledRow", () => {
  it("a booked row owing nothing is paid in full; an inquiry or a row still owing isn't", () => {
    expect(settledRow({ names: "Priya & Leo", status: "Booked", price: 2400 }, 0)).toBe(true);
    expect(settledRow({ names: "The Halls", status: "Inquiry", price: 3000 }, 0)).toBe(false);
    expect(settledRow({ names: "Sam", status: "Booked", price: 950 }, 350)).toBe(false);
  });
});

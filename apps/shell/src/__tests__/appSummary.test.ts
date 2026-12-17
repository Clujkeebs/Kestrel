import { describe, expect, it } from "vitest";
import { summarize } from "../lib/appSummary";

const source =
  'export default () => <Tracker storageKey="cards" itemName="card" fields={[]} totals={[{ label: "Owed", sum: "owed" }, { label: "Inventory value", sum: "price" }, { label: "Sold", count: true }]} />;';

describe("summarize (Home's app cards)", () => {
  it("counts the main list and keeps the app's own totals in the app's order", () => {
    const rows = [
      { id: "a", createdAt: 1_000 },
      { id: "b", createdAt: 5_000 },
    ];
    const s = summarize(
      { source, updatedAt: 2_000 },
      { cards: JSON.stringify(rows), draft: '"x"', __totals: JSON.stringify({ "Inventory value": "$295.00", Owed: "$40.00", Sold: "1" }) },
    );
    expect(s.rows).toBe(2);
    expect(s.noun).toBe("cards");
    expect(s.totals.map((t) => t.label)).toEqual(["Owed", "Inventory value", "Sold"]);
    expect(s.updatedAt).toBe(5_000);
  });
  it("says a money-in total over several months is all time (review 176)", () => {
    const src = '<Tracker storageKey="bookings" totals={[{label:"Taken in",sum:"takenIn"},{label:"Owed",sum:"owed"}]} />';
    const rows = [
      { id: "a", createdAt: 1, depositOn: "2026-10-02" },
      { id: "b", createdAt: 2, depositOn: "2026-12-13" },
    ];
    const s = summarize(
      { source: src, updatedAt: 0 },
      { bookings: JSON.stringify(rows), __totals: JSON.stringify({ "Taken in": "$3,400.00", Owed: "$3,150.00" }) },
    );
    expect(s.totals.map((t) => t.label)).toEqual(["Taken in · all time", "Owed"]);
  });
  it("shows no numbers for an app with nothing saved, and falls back to its first list", () => {
    const s = summarize({ source: "<Tracker />", updatedAt: 9 }, { visits: "[]", __totals: JSON.stringify({ Owed: "$0.00" }) });
    expect(s).toEqual({ rows: 0, noun: "entries", totals: [], updatedAt: 9 });
    expect(summarize({ source: "", updatedAt: 0 }, { visits: JSON.stringify([{}]) }).noun).toBe("entry");
  });
});

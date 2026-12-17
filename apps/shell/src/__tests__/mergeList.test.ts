import { describe, expect, it } from "vitest";
import { mergeSave } from "../lib/mergeList";

const a = { id: "a", client: "Maple", status: "Sent" };
const b = { id: "b", client: "Greenleaf", status: "Sent" };

describe("mergeSave", () => {
  it("keeps a row changed elsewhere when the window saves another row", () => {
    const base = [a, b];
    const theirs = [a, { ...b, status: "Paid" }]; // an agent marked Greenleaf paid
    const mine = [{ ...a, status: "Paid" }, b]; // a stale window marks Maple paid
    expect(mergeSave(base, mine, theirs)).toEqual([
      { ...a, status: "Paid" },
      { ...b, status: "Paid" },
    ]);
  });
  it("never puts an old row back over a newer one", () => {
    const base = [a];
    const theirs = [{ ...a, status: "Paid" }];
    const mine = [a, { id: "c", client: "Bluebird", status: "Sent" }];
    expect(mergeSave(base, mine, theirs)).toEqual([
      { ...a, status: "Paid" },
      { id: "c", client: "Bluebird", status: "Sent" },
    ]);
  });
  it("keeps rows added elsewhere and honours rows removed here", () => {
    const base = [a, b];
    const theirs = [{ id: "d", client: "New" }, a, b];
    const mine = [a];
    expect(mergeSave(base, mine, theirs)).toEqual([{ id: "d", client: "New" }, a]);
  });
  it("plain values: the window's save wins", () => {
    expect(mergeSave(1, 3, 2)).toBe(3);
  });
});

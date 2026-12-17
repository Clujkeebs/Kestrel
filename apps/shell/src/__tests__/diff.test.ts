import { describe, expect, it } from "vitest";
import { diffLines } from "../lib/diff";

describe("diffLines", () => {
  it("marks added, removed and unchanged lines in order", () => {
    expect(diffLines("a\nb\nc", "a\nx\nc")).toEqual([
      { kind: "same", text: "a" },
      { kind: "del", text: "b" },
      { kind: "add", text: "x" },
      { kind: "same", text: "c" },
    ]);
  });
  it("handles creation and removal", () => {
    expect(diffLines("", "a\nb").map((l) => l.kind)).toEqual(["add", "add"]);
    expect(diffLines("a", "").map((l) => l.kind)).toEqual(["del"]);
  });
});

import { describe, expect, it } from "vitest";
import { noteRepeatsTitle } from "../widget-host/kit";

describe("noteRepeatsTitle", () => {
  it("drops a note that only repeats the title with the space's name in front", () => {
    expect(noteRepeatsTitle("Home's Cards to Ship", "Cards to Ship", "Home")).toBe(true);
    expect(noteRepeatsTitle("cards to ship", "Cards to Ship", "Home")).toBe(true);
  });
  it("keeps a note that adds something", () => {
    expect(noteRepeatsTitle("Dec 7–13", "Cards to Ship", "Home")).toBe(false);
    expect(noteRepeatsTitle("Home's Profit This Month", "Cards to Ship", "Home")).toBe(false);
    expect(noteRepeatsTitle(undefined, "Cards to Ship", "Home")).toBe(false);
  });
});

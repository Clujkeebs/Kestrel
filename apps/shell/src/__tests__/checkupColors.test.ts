import { describe, expect, it } from "vitest";
import src from "../windows/AccountPane.tsx?raw";

// The accent is user-tunable and can be green, the same as "done". A to-do row in the
// Security checkup must never borrow the accent, or it reads as already done.
describe("security checkup colors", () => {
  it("marks a to-do row in a neutral color, not the accent", () => {
    const todo = src.match(/<CircleAlert[^>]*data-testid="checkup-todo"[^>]*>/)?.[0] ?? "";
    expect(todo).toContain("text-mute");
    expect(todo).not.toContain("text-accent");
  });
});

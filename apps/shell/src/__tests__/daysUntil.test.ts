import { describe, expect, it, vi, afterEach } from "vitest";
import { daysUntil, dueWithin } from "../widget-host/kit";

describe("widget date helpers", () => {
  afterEach(() => vi.useRealTimers());
  it("counts whole days from today, whatever the format", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2026, 11, 3, 15, 30));
    expect(daysUntil("2026-12-03")).toBe(0);
    expect(daysUntil("2026-12-07")).toBe(4);
    expect(daysUntil("Dec 8")).toBe(5);
    expect(daysUntil("2026-12-01")).toBe(-2);
    expect(daysUntil("someday")).toBeNull();
    expect(dueWithin("2026-12-07", 7)).toBe(true);
    expect(dueWithin("2026-12-01", 7)).toBe(false);
    expect(dueWithin("", 7)).toBe(false);
  });
});

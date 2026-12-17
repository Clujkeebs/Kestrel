import { afterEach, describe, expect, it, vi } from "vitest";
import { inThisWeek } from "../widget-host/kit";

afterEach(() => vi.useRealTimers());

describe("inThisWeek", () => {
  it("on a Sunday includes the coming week", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2026, 11, 6, 10)); // Sun Dec 6
    expect(inThisWeek("2026-12-07")).toBe(true);
    expect(inThisWeek("2026-12-13")).toBe(true);
    expect(inThisWeek("2026-11-30")).toBe(true);
    expect(inThisWeek("2026-12-14")).toBe(false);
  });
  it("on a weekday stays Monday to Sunday", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2026, 11, 9, 10)); // Wed Dec 9
    expect(inThisWeek("2026-12-07")).toBe(true);
    expect(inThisWeek("2026-12-13")).toBe(true);
    expect(inThisWeek("2026-12-14")).toBe(false);
  });
});

import { describe, expect, it } from "vitest";
import { waitsOnAccount } from "../lib/planGap";

describe("waitsOnAccount", () => {
  it("is true when every step left is a connection to their own account", () => {
    expect(waitsOnAccount(["eBay/Whatnot connectors (via Zapier) — For order imports and status updates"])).toBe(true);
    expect(waitsOnAccount(["Connect Gmail"])).toBe(true);
  });
  it("is false when Kestrel can still build something itself", () => {
    expect(waitsOnAccount(["Build widget Profit", "Connect Gmail"])).toBe(false);
    expect(waitsOnAccount(["Routine Weekly recap (Mon 9:00)"])).toBe(false);
    expect(waitsOnAccount([])).toBe(false);
  });
});

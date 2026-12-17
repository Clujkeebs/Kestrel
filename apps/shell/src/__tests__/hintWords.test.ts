import { describe, expect, it } from "vitest";
import { words } from "../widget-host/kit";

describe("words", () => {
  it("hides a colour code passed as a hint (review 122)", () => {
    expect(words("#FF5500")).toBe(false);
    expect(words(" rgb(255, 85, 0) ")).toBe(false);
    expect(words("var(--k-accent)")).toBe(false);
    expect(words("")).toBe(false);
    expect(words(undefined)).toBe(false);
  });
  it("keeps a real note", () => {
    expect(words("Dec 7–13")).toBe(true);
    expect(words("#3 this week")).toBe(true);
  });
});

import { notRealmOwned } from "../widget-host/kit";

describe("notRealmOwned", () => {
  it("drops the space's name from a widget title (review 122)", () => {
    expect(notRealmOwned("Home's Money This Week", "Home")).toBe("Money This Week");
    expect(notRealmOwned("Home: bookings", "Home")).toBe("Bookings");
    expect(notRealmOwned("Homework due", "Home")).toBe("Homework due");
    expect(notRealmOwned("Money This Week", undefined)).toBe("Money This Week");
  });
});

import { plainName } from "../widget-host/kit";

describe("plainName", () => {
  it("reads a code name as words (review 125)", () => {
    expect(plainName("payEntry")).toBe("pay entry");
    expect(plainName("cost_entry")).toBe("cost entry");
    expect(plainName("lesson")).toBe("lesson");
    expect(plainName("")).toBe("item");
  });
});

import { moneyTotal } from "../widget-host/kit";

describe("moneyTotal without a listed field", () => {
  it("shows Owed and Profit as dollars (review 126)", () => {
    expect(moneyTotal({ label: "Owed" })).toBe(true);
    expect(moneyTotal({ label: "Profit" })).toBe(true);
    expect(moneyTotal({ label: "Hours" })).toBe(false);
    expect(moneyTotal({ label: "Dogs groomed" })).toBe(false);
  });
});

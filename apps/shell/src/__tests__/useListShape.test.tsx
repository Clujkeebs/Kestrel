// @vitest-environment happy-dom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { describe, expect, it } from "vitest";
import { useList } from "../widget-host/kit";

describe("useList", () => {
  it("also reads as [items, setItems] (review 128: an app written that way crashed)", async () => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    let seen: unknown[] = [];
    let objectItems: unknown[] = [];
    function App() {
      const [items, setItems] = useList("walks") as unknown as [unknown[], (v: unknown[]) => void];
      const list = useList("walks");
      seen = items;
      objectItems = list.items;
      if (!items.length) setTimeout(() => setItems([{ id: "a", createdAt: 1, dog: "Bella" }]));
      return null;
    }
    const el = document.createElement("div");
    await act(async () => createRoot(el).render(<App />));
    await act(async () => new Promise((r) => setTimeout(r, 10)));
    expect(seen).toEqual([{ id: "a", createdAt: 1, dog: "Bella" }]);
    expect(objectItems).toEqual(seen);
  });
});

describe("totalsText", () => {
  it("gives every app total as text (review 132: a number crashed .replace)", async () => {
    const { totalsText } = await import("../widget-host/sdk");
    expect(totalsText({ "Taken in": 130, Owed: "$175.00", x: null })).toEqual({ "Taken in": "130.00", Owed: "$175.00" });
    expect(totalsText(undefined)).toEqual({});
  });
});

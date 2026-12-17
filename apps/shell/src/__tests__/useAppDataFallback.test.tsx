// @vitest-environment happy-dom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it } from "vitest";
import { useAppData } from "../widget-host/sdk";

it("useAppData with no fallback gives an empty list, not undefined (review 136)", async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  let got: unknown = "unset";
  function W() {
    got = (useAppData as (a: string, k: string) => unknown)("Lawn Jobs", "jobs");
    return null;
  }
  const el = document.createElement("div");
  await act(async () => createRoot(el).render(<W />));
  expect(got).toEqual([]);
});

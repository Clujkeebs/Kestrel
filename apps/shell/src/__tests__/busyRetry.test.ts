// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { SetupProgressCard } from "../components/Onboarding";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
const progress = { total: 3, done: 1, left: ["Inventory app", "Ship-day routine"], signIn: null };

describe("setup tries again by itself when the free models are busy", () => {
  afterEach(() => vi.useRealTimers());

  it("counts down, then continues the build without a click", () => {
    vi.useFakeTimers();
    const sent: string[] = [];
    const el = document.createElement("div");
    const root = createRoot(el);
    act(() => root.render(createElement(SetupProgressCard, { progress, onContinue: (t: string) => sent.push(t), retryIn: 60 })));
    act(() => void vi.advanceTimersByTime(1000));
    expect(el.textContent).toContain("Trying again in 59s");
    act(() => void vi.advanceTimersByTime(60_000));
    expect(sent).toEqual(["Continue building the rest of the plan."]);
    act(() => root.unmount());
  });

  it("waits for a click when it isn't a busy cut-off", () => {
    vi.useFakeTimers();
    const sent: string[] = [];
    const el = document.createElement("div");
    const root = createRoot(el);
    act(() => root.render(createElement(SetupProgressCard, { progress, onContinue: (t: string) => sent.push(t), retryIn: null })));
    act(() => void vi.advanceTimersByTime(300_000));
    expect(sent).toEqual([]);
    expect(el.textContent).toContain("Kestrel can build the rest now.");
    act(() => root.unmount());
  });
});

import { beforeEach, describe, expect, it, vi } from "vitest";
import { useWindows, selectFocusedId } from "../stores/windowStore";
import { useChat } from "../stores/chatStore";
import { useRoi } from "../stores/roiStore";

const size = { w: 600, h: 400 };

describe("windowStore", () => {
  beforeEach(() => {
    // A desktop-sized screen: free windows (under 1280px apps open full screen).
    Object.defineProperty(window, "innerWidth", { value: 1600, configurable: true });
    useWindows.setState({ windows: {}, zTop: 10 });
  });

  it("on an iPad-sized screen apps open full screen", () => {
    Object.defineProperty(window, "innerWidth", { value: 1024, configurable: true });
    const id = useWindows.getState().open("files", { title: "Files", size, singleton: false });
    expect(useWindows.getState().windows[id]!.mode).toBe("maximized");
  });

  it("singleton apps focus the existing window instead of opening a second", () => {
    const a = useWindows.getState().open("docs", { title: "Docs", size, singleton: true });
    const b = useWindows.getState().open("docs", { title: "Docs", size, singleton: true });
    expect(a).toBe(b);
    expect(Object.keys(useWindows.getState().windows)).toHaveLength(1);
  });

  it("focus raises z-order and restores minimized windows", () => {
    const s = useWindows.getState();
    const a = s.open("terminal", { title: "T1", size, singleton: false });
    const b = s.open("terminal", { title: "T2", size, singleton: false });
    expect(selectFocusedId(useWindows.getState())).toBe(b);
    s.minimize(b);
    expect(selectFocusedId(useWindows.getState())).toBe(a);
    s.focus(b);
    expect(useWindows.getState().windows[b]!.minimized).toBe(false);
    expect(selectFocusedId(useWindows.getState())).toBe(b);
  });

  it("maximize then restore returns to the original rect", () => {
    const s = useWindows.getState();
    const id = s.open("terminal", { title: "T", size, singleton: false });
    const before = { ...useWindows.getState().windows[id]! };
    s.toggleMaximize(id);
    expect(useWindows.getState().windows[id]!.mode).toBe("maximized");
    s.toggleMaximize(id);
    const after = useWindows.getState().windows[id]!;
    expect([after.x, after.y, after.w, after.h]).toEqual([before.x, before.y, before.w, before.h]);
  });

  it("close animates then removes", () => {
    vi.useFakeTimers();
    const id = useWindows.getState().open("terminal", { title: "T", size, singleton: false });
    useWindows.getState().close(id);
    expect(useWindows.getState().windows[id]!.closing).toBe(true);
    vi.advanceTimersByTime(500);
    expect(useWindows.getState().windows[id]).toBeUndefined();
    vi.useRealTimers();
  });
});

describe("chatStore token routing", () => {
  beforeEach(() => {
    useChat.setState({ byRealm: {}, streams: {}, activeStreams: 0 });
    useRoi.setState({ savedUsdMonth: 0, inputTokens: 0, cachedTokens: 0, outputTokens: 0, live: false });
  });

  it("streams deltas into the right bubble and records usage", () => {
    const chat = useChat.getState();
    const mid = chat.push("r1", { role: "assistant", content: "", status: "streaming", model: "claude-opus-5-5" });
    useChat.setState({ streams: { req1: { realm: "r1", messageId: mid } }, activeStreams: 1 });
    chat.handleToken({ requestId: "req1", delta: "Hel", done: false });
    chat.handleToken({ requestId: "req1", delta: "lo", done: true, usage: { inputTokens: 10, cachedTokens: 1000, outputTokens: 5 } });
    const msg = useChat.getState().byRealm.r1![0]!;
    expect(msg.content).toBe("Hello");
    expect(msg.status).toBe("done");
    expect(useChat.getState().activeStreams).toBe(0);
    expect(useRoi.getState().cachedTokens).toBe(1000);
    expect(useRoi.getState().savedUsdMonth).toBeGreaterThan(0);
  });

  it("ignores tokens for unknown requests and marks stops distinctly from errors", () => {
    const chat = useChat.getState();
    chat.handleToken({ requestId: "ghost", delta: "x", done: true });
    expect(useChat.getState().byRealm).toEqual({});
    const mid = chat.push("r1", { role: "assistant", content: "", status: "streaming" });
    useChat.setState({ streams: { req2: { realm: "r1", messageId: mid } } });
    chat.handleToken({ requestId: "req2", delta: "", done: true, error: "Stopped." });
    expect(useChat.getState().byRealm.r1![0]!.status).toBe("stopped");
    expect(useChat.getState().byRealm.r1![0]!.error).toBeUndefined();
  });

  it("realms never see each other's messages", () => {
    const chat = useChat.getState();
    chat.push("work", { role: "user", content: "secret plan" });
    chat.push("home", { role: "user", content: "groceries" });
    expect(useChat.getState().byRealm.home!.map((m) => m.content)).toEqual(["groceries"]);
  });
});

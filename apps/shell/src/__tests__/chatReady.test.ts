import { describe, expect, it, vi } from "vitest";

let release: (rows: unknown[]) => void = () => {};
vi.mock("../lib/host", () => ({
  approvalRespond: vi.fn(),
  chatCancel: vi.fn(),
  chatLive: vi.fn(async () => []),
  chatStart: vi.fn(),
  hasHost: () => true,
  inServer: () => false,
  killSwitch: vi.fn(),
  realmClear: vi.fn(),
  realmMessages: vi.fn(() => new Promise((r) => (release = r))),
}));

const { useChat } = await import("../stores/chatStore");

describe("chat history", () => {
  it("is ready even when a message was sent while it loaded", async () => {
    const loading = useChat.getState().loadHistory("home", "r1");
    // The live check types its first message before the saved chat arrives.
    useChat.getState().push("home", { role: "user", content: "Reply with exactly: kestrel-ok" });
    release([]);
    await loading;
    expect(useChat.getState().ready.home).toBe(true);
  });
});

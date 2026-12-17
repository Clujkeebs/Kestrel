import { describe, expect, it, vi } from "vitest";

let ends: (id?: string) => Promise<number> = async () => 0;
const calls: (string | undefined)[] = [];
vi.mock("../lib/server", async (orig) => ({
  ...(await orig<typeof import("../lib/server")>()),
  endSessions: (id?: string) => {
    calls.push(id);
    return ends(id);
  },
}));

const initiativeSet: boolean[] = [];
vi.mock("../lib/host", async (orig) => {
  const real = await orig<typeof import("../lib/host")>();
  return {
    ...real,
    hasHost: () => true,
    initiative: { ...real.initiative, set: async (on: boolean) => void initiativeSet.push(on) },
  };
});

const { lockDown } = await import("../lib/actions");
const { useShell } = await import("../stores/shellStore");

describe("Lock down", () => {
  it("stops everything and signs out every other device, keeping this one", async () => {
    ends = async () => 2;
    const toast = vi.spyOn(useShell.getState(), "toast");
    const r = await lockDown();
    expect(calls.at(-1)).toBeUndefined();
    expect(r.signedOut).toBe(2);
    expect(toast.mock.calls.at(-1)?.[0].body).toContain("2 other devices signed out");
    expect(initiativeSet.at(-1)).toBe(false);
    expect(toast.mock.calls.at(-1)?.[0].body).toContain("work on its own paused");
  });

  it("says plainly when other devices couldn't be signed out", async () => {
    ends = async () => {
      throw new Error("offline");
    };
    const toast = vi.spyOn(useShell.getState(), "toast");
    const r = await lockDown();
    expect(r.signedOut).toBeNull();
    expect(toast.mock.calls.at(-1)?.[0].body).toContain("couldn't be signed out");
  });
});

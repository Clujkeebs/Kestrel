import { describe, expect, it } from "vitest";
import type { ToolEvent } from "@kestrel/protocols";
import { foldRetried } from "../components/AiDrawer";

const ev = (name: string, status: ToolEvent["status"], output: string | null = null): ToolEvent => ({
  requestId: "r",
  callId: Math.random().toString(),
  name,
  summary: `${name} step`,
  risk: "read",
  status,
  output,
});

describe("foldRetried", () => {
  it("drops steps Kestrel turned down on purpose", () => {
    const out = foldRetried([
      ev("add_task", "error", "Not added: their list is for their own work, not for setting up Kestrel."),
      ev("create_app", "done"),
    ]);
    expect(out.map((t) => t.name)).toEqual(["create_app"]);
  });
  it("keeps real failures", () => {
    expect(foldRetried([ev("create_app", "error", "disk full")])).toHaveLength(1);
  });
});

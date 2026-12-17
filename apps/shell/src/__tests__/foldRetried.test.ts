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
  it("shows a step done again with new details only as it ended up", () => {
    const step = (summary: string): ToolEvent => ({ ...ev("schedule_routine", "done"), summary });
    const out = foldRetried([
      step("Schedule routine Ship day check (Mon, Fri at 9:00 AM)"),
      step("Schedule routine Ship day check (Mon, Wed, Fri at 9:00 AM)"),
      step("Schedule routine Restock (Sun at 6:00 PM)"),
    ]);
    expect(out.map((t) => t.summary)).toEqual([
      "Schedule routine Ship day check (Mon, Wed, Fri at 9:00 AM)",
      "Schedule routine Restock (Sun at 6:00 PM)",
    ]);
  });
  it("drops a space Kestrel turned down on purpose", () => {
    const out = foldRetried([
      ev("create_realm", "error", 'Not made: they never mentioned "TCG Seller". Build in the space they\'re in.'),
      ev("schedule_routine", "error", "Not scheduled: their routine already runs then."),
      ev("create_app", "done"),
    ]);
    expect(out.map((t) => t.name)).toEqual(["create_app"]);
  });
  it("drops an empty failed call after the same step already worked", () => {
    const step = (summary: string, status: ToolEvent["status"]): ToolEvent => ({ ...ev("schedule_routine", status), summary });
    const out = foldRetried([
      step("Schedule routine Ship day review (Mon, Wed, Fri at 9:00 AM)", "done"),
      step("Schedule routine ()", "error"),
    ]);
    expect(out.map((t) => t.summary)).toEqual(["Schedule routine Ship day review (Mon, Wed, Fri at 9:00 AM)"]);
  });
  it("keeps a failed step that differs from the one that worked", () => {
    const step = (summary: string, status: ToolEvent["status"]): ToolEvent => ({ ...ev("schedule_routine", status), summary });
    expect(
      foldRetried([step("Schedule routine Ship day review (Mon)", "done"), step("Schedule routine Restock (Tue)", "error")]),
    ).toHaveLength(2);
  });
});

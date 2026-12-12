import { describe, expect, it } from "vitest";
import { planGap } from "../lib/planGap";

const plan = {
  role: "assistant",
  content:
    "1. Bookings app with price, deposit, paid\n2. Expenses app\n3. Taken in widget\n4. Owed widget\n5. Weekly routine Friday 9 AM\n\n**Build it?**",
};
const did = (names: string[]) => ({ role: "assistant", content: "Built.", tools: names.map((name) => ({ name, status: "done" })) });

describe("planGap (review 164: 'ready' with 1 of 4 widgets)", () => {
  it("counts the widgets and routines still to build", () => {
    expect(planGap([plan, did(["create_app", "create_app", "create_widget"])])).toEqual({ widgets: 1, routines: 1 });
  });
  it("is empty once everything in the plan is built", () => {
    expect(planGap([plan, did(["create_app", "create_widget", "create_widget", "schedule_routine"])])).toEqual({ widgets: 0, routines: 0 });
  });
  it("is empty with no plan", () => {
    expect(planGap([did(["create_widget"])])).toEqual({ widgets: 0, routines: 0 });
  });
});

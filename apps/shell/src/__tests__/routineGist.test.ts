import { describe, expect, it } from "vitest";
import { describeSchedule, routineGist } from "../windows/RoutinesWindow";

describe("routineGist", () => {
  it("reads as what the routine does, not the agent's instructions", () => {
    expect(
      routineGist(
        "Every Friday at 5pm, look in the Clients app and list every client who still owes money (amount and since when). Add a task for each.",
      ),
    ).toBe("Look in the Clients app and list every client who still owes money");
    expect(routineGist("Act as my Bookkeeper. Review my week.")).toBe("Review my week");
    expect(routineGist("Remind the operator every Sunday at 7:00 PM to plan next week's tutoring lessons.")).toBe(
      "Reminder to plan next week's tutoring lessons",
    );
    expect(routineGist("Read the Lessons app and find all lessons where Paid is unchecked. Then draft.")).toBe(
      "Find in the Lessons app: lessons where Paid is unchecked",
    );
  });
});

import { openOption } from "../widget-host/kit";
describe("openOption", () => {
  it("starts a new entry in an open state", () => {
    expect(openOption(["Paid", "Unpaid", "Partial"])).toBe("Unpaid");
    expect(openOption(["In stock", "Sold"])).toBe("In stock");
    expect(openOption(["Done"])).toBe("Done");
  });
});

describe("describeSchedule", () => {
  it("reads day names however they were written", () => {
    expect(describeSchedule("days:Sun:18:00")).toBe("Sun at 6:00 PM");
    expect(describeSchedule("days:sunday:18:00")).toBe("Sun at 6:00 PM");
    expect(describeSchedule("monthly:1:09:00")).toBe("monthly on the 1st at 9:00 AM");
  });
});

import { describe, expect, it } from "vitest";
import { routineGist } from "../windows/RoutinesWindow";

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

import { describe, expect, it } from "vitest";
import { withoutFailedTry } from "../stores/chatStore";

describe("withoutFailedTry", () => {
  const busy = { role: "assistant", content: "", status: "error" };
  it("drops the failed try of the same message (review 139)", () => {
    const list = [
      { role: "user", content: "hi" },
      { role: "assistant", content: "Hello", status: "done" },
      { role: "user", content: "Hana paid $105" },
      busy,
    ];
    expect(withoutFailedTry(list, "Hana paid $105")).toHaveLength(2);
  });
  it("keeps a failure when the next message is a different one", () => {
    const list = [{ role: "user", content: "Hana paid $105" }, busy];
    expect(withoutFailedTry(list, "Who owes me?")).toHaveLength(2);
  });
});

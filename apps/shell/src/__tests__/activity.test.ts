import { describe, expect, it } from "vitest";
import type { AuditEntry } from "@kestrel/protocols";
import { foldRetries } from "../windows/ActivityPane";

const e = (id: number, at: number, outcome: AuditEntry["outcome"], tool = "web_search"): AuditEntry => ({
  id,
  at,
  realmId: "r",
  tool,
  summary: "s",
  risk: "read",
  outcome,
  detail: "",
  hash: "",
});

describe("foldRetries", () => {
  it("folds a failure that worked on retry, keeps real failures", () => {
    const items = [e(3, 50_000, "done"), e(2, 10_000, "error"), e(1, 0, "error", "write_file")];
    const { shown, retried } = foldRetries(items);
    expect(shown.map((x) => x.id)).toEqual([3, 1]);
    expect(retried.has(3)).toBe(true);
  });
  it("leaves a failure alone when the next success is much later", () => {
    const { shown } = foldRetries([e(2, 600_000, "done"), e(1, 0, "error")]);
    expect(shown).toHaveLength(2);
  });
});
